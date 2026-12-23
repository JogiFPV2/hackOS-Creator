//! Removable disk enumeration and flashing. See `platform::flash`.
//!
//! Windows: Get-Disk inventory; one diskpart run (identity re-checked first)
//! that wipes the disk and assigns a GPT partition capped at 32 000 MB. Format-Volume formats
//! it FAT32; copy and read-back verification
//! in-process. The app runs elevated through its manifest.

use std::path::{Path, PathBuf};
use std::time::Duration;

use tracing::{info, warn};

use crate::contracts::{DiskInfo, InstallTarget};
use crate::error::AppError;
use crate::platform::{FlashJob, FlashProgressFn};
use crate::safety::device_path::validate_windows_disk;
use crate::safety::disk_identity::ensure_confirmed;
use crate::safety::disks::windows::{parse_internal, parse_inventory, WindowsHost, INVENTORY_SCRIPT};
use crate::safety::disks::{self, drive_letter};
use crate::safety::flash_plan::{
    check_capacity, diskpart_error_is_size, diskpart_error_is_transient, diskpart_flash_script, diskpart_make_esp_script, diskpart_rescan_script,
    format_error_is_transient, format_volume_ps, internal_minimum_disk_bytes, is_esp, minimum_disk_bytes, offline_boot_volume_mb, offline_minimum_disk_bytes, parse_diskpart_result, parse_format_volume_result,
    parse_partition_number, parse_volume_root, partition_capacity, windows_diskpart_ps, windows_partition_query_ps,
    windows_gpt_type_ps, windows_partition_sizes, windows_volume_query_ps, DiskpartResult, FlashPhase, FormatVolumeResult,
    VolumeFormat, WindowsIdentity, INSTALLER_LABEL, INTERNAL_EFI_MB, INTERNAL_INSTALLER_MB, INTERNAL_RECOVERY_MB,
    RECOVERY_LABEL, VOLUME_LABEL,
};
use crate::safety::payload::{
    copy_installer, copy_payload_to, inspect_installer, installer_capacity, load_payload, read_target_from, required_capacity, verify_installer, verify_target, CopyStage, EfiPayload, InstallerPayload, RecoveryPayload,
};
use crate::services::process;
use crate::tasks::cancellation::CancellationToken;

const PS_TIMEOUT: Duration = Duration::from_secs(90);
const DISKPART_TIMEOUT: Duration = Duration::from_secs(600);
const DISKPART_ATTEMPTS: usize = 3;
const FORMAT_TIMEOUT: Duration = Duration::from_secs(180);
const FORMAT_ATTEMPTS: usize = 3;

/// Drive letters of the running app, its data and the temp folder.
fn app_drives() -> Vec<char> {
    let candidates: Vec<Option<PathBuf>> = vec![
        std::env::current_exe().ok(),
        Some(std::env::temp_dir()),
        dirs::data_dir(),
        dirs::data_local_dir(),
        dirs::cache_dir(),
    ];
    let mut letters: Vec<char> = candidates.into_iter().flatten().filter_map(|p| drive_letter(&p)).collect();
    letters.sort_unstable();
    letters.dedup();
    letters
}

pub async fn list_disks() -> Result<Vec<DiskInfo>, AppError> {
    if !process::is_elevated() {
        return Err(process::admin_required());
    }
    let output = process::powershell(INVENTORY_SCRIPT, PS_TIMEOUT).await?.ensure_success("Reading the disk list")?;
    let mut disks = parse_inventory(&output.stdout, &WindowsHost { app_drives: app_drives() })?;
    disks::sort_disks(&mut disks);
    info!(count = disks.len(), "External disks enumerated");
    Ok(disks)
}

pub async fn list_internal_disks() -> Result<Vec<DiskInfo>, AppError> {
    if !process::is_elevated() {
        return Err(process::admin_required());
    }
    let output = process::powershell(INVENTORY_SCRIPT, PS_TIMEOUT).await?.ensure_success("Reading the disk list")?;
    let mut disks = parse_internal(&output.stdout, &WindowsHost { app_drives: app_drives() })?;
    for disk in disks.iter_mut().filter(|d| d.partition_table.is_none() && !disks::is_blocked(d)) {
        let device = disk.device_path.clone();
        let blank = tokio::task::spawn_blocking(move || starts_blank(&device))
            .await
            .map_err(|e| AppError::new("INTERNAL_ERROR", e.to_string()))?;
        disk.blocked_reason = blank_verdict(blank);
    }
    disks::sort_disks(&mut disks);
    info!(count = disks.len(), "Internal disks enumerated");
    Ok(disks)
}

/// A disk without a partition table can still hold a whole file system
/// (Linux, LUKS, ZFS). All of them write to the first MiB.
fn starts_blank(device: &str) -> std::io::Result<bool> {
    use std::io::Read;
    let mut start = vec![0u8; 1024 * 1024];
    std::fs::File::open(device)?.read_exact(&mut start)?;
    Ok(start.iter().all(|byte| *byte == 0))
}

fn blank_verdict(blank: std::io::Result<bool>) -> Option<String> {
    match blank {
        Ok(true) => None,
        Ok(false) => Some("The disk has data but no partition table Windows knows; it may belong to another system".into()),
        Err(error) => {
            warn!("The start of the disk could not be read: {error}");
            Some("Some partitions of this disk could not be read".into())
        }
    }
}

async fn run_diskpart(disk: u32, script: &str, identity: Option<&WindowsIdentity<'_>>) -> Result<DiskpartResult, AppError> {
    let ps = windows_diskpart_ps(disk, script, identity);
    let output = process::powershell(&ps, DISKPART_TIMEOUT).await?;
    if !output.success() {
        return Err(AppError::new("DISKPART_FAILED", format!("diskpart could not be started: {}", output.summary())));
    }
    Ok(parse_diskpart_result(&output.stdout))
}

/// Run a destructive diskpart script, retrying transient Virtual Disk
/// Service failures after a rescan.
async fn diskpart_with_retries(
    disk: u32,
    script: &str,
    identity: Option<&WindowsIdentity<'_>>,
    what: &str,
) -> Result<(), AppError> {
    let mut last = String::new();
    for attempt in 1..=DISKPART_ATTEMPTS {
        match run_diskpart(disk, script, identity).await? {
            DiskpartResult::IdentityChanged => {
                return Err(AppError::new("DISK_IDENTITY_CHANGED", "The disk no longer matches the one you confirmed")
                    .with_suggestion("Select the drive again."));
            }
            DiskpartResult::Finished { exit_code: 0, .. } => return Ok(()),
            DiskpartResult::Finished { exit_code, output } => {
                warn!(attempt, exit_code, "{what} failed: {output}");
                if diskpart_error_is_size(&output) {
                    return Err(AppError::new("FAT32_TOO_LARGE", "Windows refused to format a FAT32 volume this large"));
                }
                last = output.clone();
                if !diskpart_error_is_transient(&output, exit_code) || attempt == DISKPART_ATTEMPTS {
                    break;
                }
                let _ = run_diskpart(disk, &diskpart_rescan_script(), None).await;
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        }
    }
    Err(AppError::new("DISKPART_FAILED", format!("{what} failed: {}", tail(&last)))
        .with_suggestion("Close Explorer and other programs that use the drive and try again. Reconnect it first if it is a USB drive."))
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(4)..].join(" ")
}

async fn find_partition(disk: u32, index: usize) -> Result<u32, AppError> {
    for _ in 0..8 {
        let output = process::powershell(&windows_partition_query_ps(disk, index), PS_TIMEOUT).await?;
        if let Some(number) = parse_partition_number(&output.stdout) {
            return Ok(number);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err(AppError::new("PARTITION_FAILED", "The new partition did not appear"))
}

async fn find_volume_root(disk: u32, partition: u32) -> Result<PathBuf, AppError> {
    for _ in 0..15 {
        let output = process::powershell(&windows_volume_query_ps(disk, partition), PS_TIMEOUT).await?;
        if let Some(root) = parse_volume_root(&output.stdout) {
            let root = PathBuf::from(root);
            if root.is_dir() {
                return Ok(root);
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err(AppError::new("MOUNT_FAILED", "Windows did not mount the new volume")
        .with_suggestion("Check that automatic mounting is enabled (mountvol /E) and try again."))
}

/// Format the new partition with the Storage cmdlet. DiskPart's `format`
/// needs volume focus, which a freshly created partition does not have.
async fn format_volume(
    disk: u32,
    partition: u32,
    format: VolumeFormat,
    label: &str,
    identity: &WindowsIdentity<'_>,
) -> Result<(), AppError> {
    let ps = format_volume_ps(disk, partition, format, label, identity)?;
    let mut last = String::new();
    for attempt in 1..=FORMAT_ATTEMPTS {
        let output = process::powershell(&ps, FORMAT_TIMEOUT).await
            .map_err(|e| AppError::new("FORMAT_FAILED", e.message))?;
        if !output.success() {
            return Err(AppError::new("FORMAT_FAILED", output.summary()));
        }
        match parse_format_volume_result(&output.stdout) {
            FormatVolumeResult::Ok => return Ok(()),
            FormatVolumeResult::IdentityChanged => {
                return Err(AppError::new("DISK_IDENTITY_CHANGED", "The disk or partition changed before formatting")
                    .with_suggestion("Select the drive again."));
            }
            FormatVolumeResult::Failed(message) if diskpart_error_is_size(&message) => {
                return Err(AppError::new("FAT32_TOO_LARGE", message));
            }
            FormatVolumeResult::Failed(message) => {
                warn!(attempt, "{} format failed: {message}", format.name());
                last = message;
                if !format_error_is_transient(&last) || attempt == FORMAT_ATTEMPTS {
                    break;
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
    Err(
        AppError::new("FORMAT_FAILED", format!("Formatting the drive as {} failed: {last}", format.name()))
            .with_suggestion("Close Explorer and other programs that use the drive and try again. Reconnect it first if it is a USB drive."),
    )
}

/// A volume to create on the erased drive.
struct NewVolume {
    /// MiB; `None` takes the rest of the drive.
    size_mb: Option<u64>,
    format: VolumeFormat,
    label: &'static str,
}

/// Erase and partition with diskpart, format with Format-Volume, then locate
/// the new volumes through Get-Partition; returns their roots in order.
async fn prepare_volumes(
    disk: u32,
    identity: &WindowsIdentity<'_>,
    volumes: &[NewVolume],
    report: &(dyn Fn(FlashPhase, f64, &str) + Send + Sync),
) -> Result<Vec<PathBuf>, AppError> {
    report(FlashPhase::Partition, 0.0, "Erasing the drive and creating a GPT partition table");
    let sizes: Vec<Option<u64>> = volumes.iter().map(|v| v.size_mb).collect();
    let script = diskpart_flash_script(disk, &sizes);
    diskpart_with_retries(disk, &script, Some(identity), "Erasing and partitioning the drive").await?;
    report(FlashPhase::Partition, 1.0, "GPT partition created");
    let mut roots = Vec::new();
    for (index, volume) in volumes.iter().enumerate() {
        let done = index as f64 / volumes.len() as f64;
        report(FlashPhase::Format, done, &format!("Formatting the {} volume", volume.format.name()));
        let partition = find_partition(disk, index).await?;
        format_volume(disk, partition, volume.format, volume.label, identity).await?;
        roots.push(find_volume_root(disk, partition).await?);
    }
    report(FlashPhase::Format, 1.0, "The drive is formatted");
    Ok(roots)
}

/// Give the first partition the EFI system type, so that the firmware offers
/// the disk as a boot device.
async fn make_esp(disk: u32, identity: &WindowsIdentity<'_>) -> Result<(), AppError> {
    let partition = find_partition(disk, 0).await?;
    diskpart_with_retries(disk, &diskpart_make_esp_script(disk, partition), Some(identity), "Creating the EFI system partition").await?;
    let output = process::powershell(&windows_gpt_type_ps(disk, partition), PS_TIMEOUT).await?;
    if !is_esp(&output.stdout) {
        return Err(AppError::new("PARTITION_FAILED", "Windows did not turn the first partition into an EFI system partition"));
    }
    Ok(())
}

async fn flush_volume(root: &Path) {
    if let Some(letter) = drive_letter(root) {
        let script = format!("Write-VolumeCache -DriveLetter {letter} -ErrorAction SilentlyContinue");
        if let Err(error) = process::powershell(&script, PS_TIMEOUT).await {
            warn!("Write-VolumeCache failed: {error}");
        }
    }
}

pub async fn flash(job: &FlashJob, progress: FlashProgressFn<'_>, cancel: &CancellationToken) -> Result<(), AppError> {
    if !process::is_elevated() {
        return Err(process::admin_required());
    }
    let number = validate_windows_disk(&job.device)?;
    let with_recovery = job.recovery_source.is_some();
    let offline = job.installer_source.is_some();
    let report = |phase: FlashPhase, fraction: f64, message: &str| {
        let overall = if offline { phase.overall_offline(fraction) } else { phase.overall(fraction, with_recovery) };
        progress(phase.as_str(), overall, message);
    };

    report(FlashPhase::Prepare, 0.0, "Checking the drive");
    let disk = crate::platform::disk_info(&job.device, job.target).await?;
    if disks::is_blocked(&disk) {
        return Err(AppError::new("DISK_BLOCKED", disk.blocked_reason.clone().unwrap_or_else(|| "This disk cannot be erased".into())));
    }
    // diskpart re-checks size and serial of this listing, so it must be the confirmed disk.
    ensure_confirmed(&disk)?;
    let (efi, recovery) = load_payload(&job.efi_source, job.recovery_source.as_deref()).await?;
    let installer = match job.installer_source.clone() {
        Some(dir) => Some(
            tokio::task::spawn_blocking(move || inspect_installer(&dir))
                .await
                .map_err(|e| AppError::new("INTERNAL_ERROR", e.to_string()))??,
        ),
        None => None,
    };
    write_disk(number, &disk, job.target, &efi, recovery.as_ref(), installer.as_ref(), &report, cancel).await
}

/// Erase disk `number`, which the caller has checked and confirmed, and write
/// and verify the payload.
#[allow(clippy::too_many_arguments)]
async fn write_disk(
    number: u32,
    disk: &DiskInfo,
    target: InstallTarget,
    efi: &EfiPayload,
    recovery: Option<&RecoveryPayload>,
    installer: Option<&InstallerPayload>,
    report: &(dyn Fn(FlashPhase, f64, &str) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<(), AppError> {
    let needed = required_capacity(efi, recovery);
    let fat32 = |size_mb, label| NewVolume { size_mb: Some(size_mb), format: VolumeFormat::Fat32, label };
    let boot = |size_mb| fat32(size_mb, VOLUME_LABEL);
    let internal = target == InstallTarget::InternalDisk;
    let exfat = |size_mb| NewVolume { size_mb, format: VolumeFormat::ExFat, label: INSTALLER_LABEL };
    // Layouts to try: smaller FAT32 volumes follow when Windows refuses a large one.
    let layouts: Vec<Vec<NewVolume>> = match installer {
        _ if internal => {
            let recovery = recovery.ok_or_else(|| {
                AppError::new("RECOVERY_NOT_READY", "An internal disk needs the macOS recovery image to start the installation")
            })?;
            let minimum = internal_minimum_disk_bytes(
                required_capacity(efi, None),
                recovery.total_bytes(),
                installer.map(installer_capacity),
            )?;
            check_capacity(disk.size_bytes, minimum)?;
            // The rest of the disk stays unallocated for macOS.
            let mut layout = vec![boot(INTERNAL_EFI_MB), fat32(INTERNAL_RECOVERY_MB, RECOVERY_LABEL)];
            layout.extend(installer.map(|_| exfat(Some(INTERNAL_INSTALLER_MB))));
            vec![layout]
        }
        Some(installer) => {
            check_capacity(disk.size_bytes, offline_minimum_disk_bytes(needed, installer_capacity(installer))?)?;
            vec![vec![boot(offline_boot_volume_mb(needed)), exfat(None)]]
        }
        None => {
            check_capacity(disk.size_bytes, minimum_disk_bytes(needed)?)?;
            windows_partition_sizes(disk.size_bytes)
                .into_iter()
                .filter(|size| partition_capacity(*size) >= needed)
                .map(|size| vec![boot(size)])
                .collect()
        }
    };
    let identity = WindowsIdentity {
        size_bytes: disk.size_bytes,
        serial: disk.serial_number.as_deref(),
        model: disk.model.as_deref(),
        transport: disk.transport.as_deref(),
    };
    // Last point where cancelling leaves the drive untouched.
    cancel.check()?;
    report(FlashPhase::Prepare, 1.0, "Ready to erase");

    let mut roots = Vec::new();
    let mut last_error = None;
    for layout in &layouts {
        match prepare_volumes(number, &identity, layout, report).await {
            Ok(found) => {
                roots = found;
                break;
            }
            Err(error) if error.code == "FAT32_TOO_LARGE" => {
                warn!(size_mb = ?layout[0].size_mb, "Retrying with a smaller partition: {}", error.message);
                last_error = Some(error);
            }
            Err(error) => return Err(error),
        }
    }
    let Some(root) = roots.first() else {
        return Err(last_error.unwrap_or_else(|| AppError::new("FORMAT_FAILED", "Formatting the drive failed")));
    };
    info!(root = %root.display(), "FAT32 volume ready");

    let recovery_root = if internal { roots.get(1).unwrap_or(root) } else { root };
    copy_payload_to(root, recovery_root, efi, recovery, &|stage, fraction, message| match stage {
        CopyStage::Efi => report(FlashPhase::CopyEfi, fraction, message),
        CopyStage::Recovery => report(FlashPhase::CopyRecovery, fraction, message),
    })
    .await?;
    // The full installer is on the last volume of both layouts.
    let full = installer.zip(roots.last());
    if let Some((installer, root)) = full {
        copy_installer(root, installer, &|fraction, message| report(FlashPhase::CopyInstaller, fraction, message)).await?;
    }

    report(FlashPhase::Verify, 0.0, "Verifying the drive");
    flush_volume(root).await;
    if recovery_root != root {
        flush_volume(recovery_root).await;
    }
    let found = read_target_from(root, recovery_root, efi, recovery).await?;
    verify_target(efi, recovery, &found)?;
    if let Some((installer, root)) = full {
        flush_volume(root).await;
        verify_installer(root, installer, &|fraction, message| report(FlashPhase::Verify, fraction, message)).await?;
    }
    if internal {
        make_esp(number, &identity).await?;
    }
    report(FlashPhase::Verify, 1.0, "Verified");
    report(FlashPhase::Complete, 1.0, "The drive is ready");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safety::payload::tests::{make_efi, make_installer, make_recovery, TempDir};
    use crate::safety::payload::{INSTALLER_PACKAGE, INSTALLER_SCRIPT_NAME};

    /// A virtual disk that is detached when the test ends.
    struct VirtualDisk {
        file: PathBuf,
    }

    fn diskpart(dir: &Path, script: &str) -> (bool, String) {
        let file = dir.join("script.txt");
        std::fs::write(&file, script).unwrap();
        let output = std::process::Command::new("diskpart.exe").arg("/s").arg(&file).output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        (output.status.success(), text)
    }

    impl VirtualDisk {
        /// Create and attach the disk; returns its number.
        async fn attach(&self, dir: &Path, size_mb: u64) -> u32 {
            let path = self.file.display();
            let (attached, text) = diskpart(
                dir,
                &format!("create vdisk file=\"{path}\" maximum={size_mb} type=expandable\r\nattach vdisk\r\n"),
            );
            assert!(attached, "{text}");
            let query = format!("(Get-DiskImage -ImagePath {} | Get-Disk).Number", process::ps_quote(&path.to_string()));
            powershell(&query).await.trim().parse().unwrap()
        }
    }

    impl Drop for VirtualDisk {
        fn drop(&mut self) {
            let script = format!("select vdisk file=\"{}\"\r\ndetach vdisk\r\n", self.file.display());
            // Clean-up only: Windows may have detached the disk already.
            let (ok, text) = diskpart(self.file.parent().unwrap(), &script);
            if !ok {
                println!("{text}");
            }
        }
    }

    async fn powershell(script: &str) -> String {
        process::powershell(script, PS_TIMEOUT).await.unwrap().ensure_success("test").unwrap().stdout
    }

    /// Write both layouts to a real (virtual) disk. The app itself never lists
    /// virtual disks, so this starts after the disk was chosen.
    #[tokio::test]
    #[ignore = "creates and erases a virtual disk; needs administrator rights"]
    async fn layouts_on_a_virtual_disk() {
        let dir = TempDir::new();
        let disk = VirtualDisk { file: dir.0.join("stick.vhdx") };
        let path = disk.file.display();
        disk.attach(&dir.0, 40_000).await;
        let query = format!("(Get-DiskImage -ImagePath {} | Get-Disk) | Select-Object Number, Size, FriendlyName | ConvertTo-Json -Compress",
            process::ps_quote(&path.to_string()));
        let found: serde_json::Value = serde_json::from_str(powershell(&query).await.trim()).unwrap();
        let number = found["Number"].as_u64().unwrap() as u32;
        let info = DiskInfo {
            device_path: format!(r"\\.\PhysicalDrive{number}"),
            model: found["FriendlyName"].as_str().map(str::to_string),
            vendor: None,
            serial_number: None,
            size_bytes: found["Size"].as_u64().unwrap(),
            size_display: String::new(),
            transport: None,
            removable: false,
            partition_table: None,
            partitions: Vec::new(),
            is_system_disk: false,
            blocked_reason: None,
        };

        make_efi(&dir.0);
        make_recovery(&dir.0.join("recovery"));
        make_installer(&dir.0.join("installer"), &vec![3u8; 100 << 20]);
        let (efi, recovery) = load_payload(&dir.0, Some(&dir.0.join("recovery"))).await.unwrap();
        let installer = inspect_installer(&dir.0.join("installer")).unwrap();
        let volumes = format!(
            "@(Get-Partition -DiskNumber {number} | Get-Volume | ForEach-Object {{ $_.FileSystemLabel + ' ' + $_.FileSystem + ' ' + $_.AllocationUnitSize }}) -join ';'"
        );
        let report = |phase: FlashPhase, _: f64, message: &str| println!("{}: {message}", phase.as_str());

        write_disk(number, &info, InstallTarget::Usb, &efi, recovery.as_ref(), Some(&installer), &report, &CancellationToken::new()).await.unwrap();
        let listed = powershell(&volumes).await;
        println!("{listed}");
        assert!(listed.contains("OPENCORE FAT32") && listed.contains("HACKOS exFAT 131072"), "{listed}");
        let partition = find_partition(number, 1).await.unwrap();
        let root = find_volume_root(number, partition).await.unwrap();
        assert!(root.join(INSTALLER_PACKAGE).is_file() && root.join(INSTALLER_SCRIPT_NAME).is_file());

        // The same disk again with the ordinary layout: one volume.
        write_disk(number, &info, InstallTarget::Usb, &efi, recovery.as_ref(), None, &report, &CancellationToken::new()).await.unwrap();
        let listed = powershell(&volumes).await;
        assert!(listed.contains("OPENCORE FAT32") && !listed.contains("HACKOS"), "{listed}");
    }

    /// The internal layout on a virtual disk, and what the real inventory of
    /// Windows says about that disk before and after.
    #[tokio::test]
    #[ignore = "creates and erases a virtual disk; needs administrator rights"]
    async fn internal_layout_on_a_virtual_disk() {
        let dir = TempDir::new();
        let disk = VirtualDisk { file: dir.0.join("internal.vhdx") };
        let number = disk.attach(&dir.0, 120_000).await;
        // The inventory never offers virtual disks: present this one as SATA.
        let inventory = || async {
            let mut value: serde_json::Value = serde_json::from_str(powershell(INVENTORY_SCRIPT).await.trim()).unwrap();
            let mine = value["Disks"].as_array_mut().unwrap().iter_mut().find(|d| d["Number"] == number).unwrap();
            println!("{mine}");
            mine["BusType"] = "SATA".into();
            let all = parse_internal(&value.to_string(), &WindowsHost { app_drives: app_drives() }).unwrap();
            all.into_iter().find(|d| d.device_path.ends_with(&format!("PhysicalDrive{number}"))).unwrap()
        };
        let info = inventory().await;
        assert!(!disks::is_blocked(&info) && info.partition_table.is_none(), "{info:?}");
        assert!(starts_blank(&info.device_path).unwrap());
        // The identity check compares the bus Windows reports.
        let info = DiskInfo { transport: None, ..info };

        make_efi(&dir.0);
        make_recovery(&dir.0.join("recovery"));
        let (efi, recovery) = load_payload(&dir.0, Some(&dir.0.join("recovery"))).await.unwrap();
        make_installer(&dir.0.join("installer"), &vec![3u8; 100 << 20]);
        let installer = inspect_installer(&dir.0.join("installer")).unwrap();
        let report = |phase: FlashPhase, _: f64, message: &str| println!("{}: {message}", phase.as_str());
        for full in [None, Some(&installer), None, Some(&installer)] {
            let cancel = CancellationToken::new();
            write_disk(number, &info, InstallTarget::InternalDisk, &efi, recovery.as_ref(), full, &report, &cancel).await.unwrap();
            let listed = powershell(&format!(
                "@(Get-Partition -DiskNumber {number} | Sort-Object Offset | ForEach-Object {{ [string]$_.Size + ' ' + $_.GptType }}) -join ';'; (Get-Disk -Number {number}).LargestFreeExtent"
            ))
            .await;
            println!("{listed}");
            assert!(listed.contains("536870912 {c12a7328-f81f-11d2-ba4b-00a0c93ec93b}"), "{listed}");
            assert!(listed.contains("10737418240 {ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}"), "{listed}");
            let free: u64 = listed.lines().last().unwrap().trim().parse().unwrap();
            assert_eq!(listed.contains("21474836480 {ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}"), full.is_some(), "{listed}");
            assert!(free > if full.is_some() { 90_000_000_000 } else { 110_000_000_000 }, "{listed}");
            if full.is_some() {
                let volume = powershell(&format!(
                    "Get-Partition -DiskNumber {number} | Where-Object Size -eq 21474836480 | Get-Volume | ForEach-Object {{ $_.FileSystemLabel + ' ' + $_.FileSystem }}"
                ))
                .await;
                assert_eq!(volume.trim(), "HACKOS exFAT");
                // The EFI partition has its own type by now: RECOVERY is 0, HACKOS 1.
                let partition = find_partition(number, 1).await.unwrap();
                let root = find_volume_root(number, partition).await.unwrap();
                assert!(root.join(INSTALLER_PACKAGE).is_file() && root.join(INSTALLER_SCRIPT_NAME).is_file());
            }
            // The app offers its own layout again.
            let again = inventory().await;
            assert!(!disks::is_blocked(&again), "{again:?}");
        }

        // One more partition, unknown to Windows, blocks the disk.
        let (ok, text) = diskpart(
            &dir.0,
            &format!("select disk {number}\r\ncreate partition primary size=1000 id=0fc63daf-8483-4772-8e79-3d69d8477de4\r\n"),
        );
        assert!(ok, "{text}");
        let linux = inventory().await;
        assert!(linux.blocked_reason.as_deref().unwrap().contains("another system"), "{linux:?}");
    }
}
