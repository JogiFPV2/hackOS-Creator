//! The OpenCore settings for a macOS volume that already has the NullMoth
//! NVIDIA Metal driver (https://github.com/nullmoth/nvidia-macos-driver,
//! README "Wiring into an existing OpenCore setup", checked for 3.4.1).
//!
//! The installer runs on the firmware framebuffer and must not have these
//! settings: blocking IONDRVSupport there leaves no display at all. The build
//! therefore writes them to a second file next to config.plist, which replaces
//! it once the driver is installed. BAR quirks stay as they are.

use super::gpu_db::ExternalDriver;
use super::model::{BuildPlan, KernelBlock, MacOsVersion, PlistScalar};
use super::planner::kexts::AMFIPASS_ID;

/// Written to EFI/OC next to config.plist; OpenCore ignores it.
pub const CONFIG_FILE: &str = "config-nvidia.plist";

const IONDRV_SUPPORT_ID: &str = "com.apple.iokit.IONDRVSupport";

/// NVRAM bytes `430A0000`.
const CSR_ACTIVE_CONFIG: u32 = 0x0000_0A43;

const BOOT_ARGS: &[&str] = &[
    "nvfb=1",
    "nvaccel=1",
    "nvfbheads=4",
    "-nvkmsnosmooth",
    "amfi_get_out_of_my_way=0x1",
    "amfi=0x80",
    "ipc_control_port_options=0",
];

/// Boot arguments that hide the card or patch it for another driver.
const CONFLICTING_ARGS: &[&str] = &["nv_disable", "-wegnoegpu", "nvda_drv", "nvda_drv_vrl", "agdpmod"];

/// The plan for the installed system, or `None` when this build has no use
/// for the driver.
pub fn installed_plan(installer: &BuildPlan) -> Option<BuildPlan> {
    if installer.external_graphics != Some(ExternalDriver::NvidiaMetal) {
        return None;
    }
    let mut plan = installer.clone();

    let key = |arg: &str| arg.split('=').next().unwrap_or(arg).to_ascii_lowercase();
    plan.boot_args.retain(|arg| {
        let k = key(arg);
        !CONFLICTING_ARGS.contains(&k.as_str()) && !BOOT_ARGS.iter().any(|ours| key(ours) == k)
    });
    plan.boot_args.extend(BOOT_ARGS.iter().map(|s| s.to_string()));
    // WhateverGreen's boot screen copy can read freed memory when the NVIDIA
    // display opens.
    if plan.kexts.iter().any(|k| k.enabled && k.bundle == "WhateverGreen.kext") {
        plan.boot_args.push("gfxrst=4".into());
    }
    // AMFIPass needs its beta flag on Darwin 25, as in the root patch plans.
    if plan.target >= MacOsVersion::Tahoe && !plan.boot_args.iter().any(|a| a == "-amfipassbeta") {
        plan.boot_args.push("-amfipassbeta".into());
    }

    plan.csr_active_config |= CSR_ACTIVE_CONFIG;
    plan.misc_security.insert("SecureBootModel".into(), PlistScalar::Str("Disabled".into()));
    plan.smbios.secure_boot_model = "Disabled".into();

    if !plan.kernel_blocks.iter().any(|b| b.enabled && b.identifier == IONDRV_SUPPORT_ID) {
        plan.kernel_blocks.push(KernelBlock {
            comment: "Leave display 0 to the NVIDIA framebuffer".into(),
            identifier: IONDRV_SUPPORT_ID.into(),
            strategy: "Exclude".into(),
            min_kernel: String::new(),
            max_kernel: String::new(),
            enabled: true,
        });
    }
    for kext in plan.kexts.iter_mut().filter(|k| k.catalog_id == AMFIPASS_ID) {
        kext.enabled = true;
    }
    Some(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::model::{BuildOptions, HardwareProfile};
    use crate::domain::planner;

    fn installer(target: MacOsVersion) -> BuildPlan {
        let mut profile: HardwareProfile = serde_json::from_str(include_str!(
            "../../tests/fixtures/profiles/alder_i512400f_n50640_rtx3060.json"
        ))
        .unwrap();
        profile.bluetooth = None;
        planner::plan(&profile, &BuildOptions { target, ..Default::default() }).unwrap()
    }

    #[test]
    fn the_installer_keeps_the_firmware_display() {
        for target in [MacOsVersion::Sequoia, MacOsVersion::Tahoe] {
            let plan = installer(target);
            assert!(!plan.kernel_blocks.iter().any(|b| b.identifier == IONDRV_SUPPORT_ID));
            assert!(!plan.boot_args.iter().any(|a| a.starts_with("nvfb") || a.starts_with("amfi")));
            let amfi: Vec<_> = plan.kexts.iter().filter(|k| k.catalog_id == AMFIPASS_ID).collect();
            assert_eq!(amfi.len(), 1);
            assert!(!amfi[0].enabled, "shipped for the second config, off in the installer");
        }
    }

    #[test]
    fn the_installed_system_gets_the_documented_settings() {
        for target in [MacOsVersion::Sequoia, MacOsVersion::Tahoe] {
            let before = installer(target);
            let plan = installed_plan(&before).unwrap();
            for arg in BOOT_ARGS {
                assert_eq!(plan.boot_args.iter().filter(|a| a == arg).count(), 1, "{arg}");
            }
            assert_eq!(plan.csr_active_config & CSR_ACTIVE_CONFIG, CSR_ACTIVE_CONFIG);
            assert_eq!(plan.misc_security.get("SecureBootModel"), Some(&PlistScalar::Str("Disabled".into())));
            let block = plan.kernel_blocks.iter().find(|b| b.identifier == IONDRV_SUPPORT_ID).unwrap();
            assert!(block.enabled && block.strategy == "Exclude");
            for bundle in ["Lilu.kext", "AMFIPass.kext"] {
                assert!(plan.kexts.iter().any(|k| k.bundle == bundle && k.enabled), "{bundle}");
            }
            assert_eq!(plan.booter_quirks, before.booter_quirks, "BAR settings stay");
            assert_eq!(plan.uefi_quirks, before.uefi_quirks);
        }
    }

    #[test]
    fn conflicting_arguments_are_replaced() {
        let mut plan = installer(MacOsVersion::Sequoia);
        plan.boot_args.extend(["nv_disable=1", "-wegnoegpu", "agdpmod=pikera", "amfi=0x3"].map(String::from));
        let args = installed_plan(&plan).unwrap().boot_args;
        assert!(!args.iter().any(|a| ["nv_disable=1", "-wegnoegpu", "agdpmod=pikera", "amfi=0x3"].contains(&a.as_str())));
        assert!(args.contains(&"amfi=0x80".to_string()));
    }

    #[test]
    fn other_machines_have_no_second_config() {
        let mut plan = installer(MacOsVersion::Sequoia);
        plan.external_graphics = None;
        assert!(installed_plan(&plan).is_none());
        plan.external_graphics = Some(ExternalDriver::WhateverXe);
        assert!(installed_plan(&plan).is_none());
    }
}
