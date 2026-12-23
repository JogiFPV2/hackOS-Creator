//! Windows: parse the JSON inventory printed by [`INVENTORY_SCRIPT`]
//! (Get-Disk + Get-Partition + Get-Volume, page files, BitLocker).

use serde::Deserialize;
use serde_json::Value;

use super::{size_display, Verdict};
use crate::contracts::{DiskInfo, InstallTarget, PartitionInfo};
use crate::error::AppError;
use crate::safety::device_path::windows_device_path;
use crate::safety::flash_plan::{
    INSTALLER_LABEL, INTERNAL_EFI_MB, INTERNAL_INSTALLER_MB, INTERNAL_RECOVERY_MB, RECOVERY_LABEL, VOLUME_LABEL,
};

/// One PowerShell run that returns every disk with nested partitions and
/// volumes plus the host facts needed to recognise the system disk.
pub const INVENTORY_SCRIPT: &str = r#"
try { Remove-TypeData -TypeName System.Array -ErrorAction Stop } catch {}
$sys = ([string]$env:SystemDrive).TrimEnd(':').ToUpper()
$pageDrives = @()
try { $pageDrives = @(Get-CimInstance -ClassName Win32_PageFileUsage -ErrorAction Stop | ForEach-Object { ([string]$_.Name).Substring(0,1).ToUpper() }) } catch {}
$protected = @()
try {
  $protected = @(Get-CimInstance -Namespace 'root/cimv2/Security/MicrosoftVolumeEncryption' -ClassName Win32_EncryptableVolume -ErrorAction Stop |
    Where-Object { $_.ProtectionStatus -ne 0 -or $_.ConversionStatus -ne 0 } |
    ForEach-Object { ([string]$_.DriveLetter).TrimEnd(':').ToUpper() } | Where-Object { $_ -ne '' })
} catch {}
$media = @{}
try { foreach ($dd in @(Get-CimInstance -ClassName Win32_DiskDrive -ErrorAction Stop)) { $media[[string]$dd.Index] = [string]$dd.MediaType } } catch {}
$result = @(foreach ($d in @(Get-Disk)) {
  $parts = @()
  $partsRead = $true
  try { $parts = @(Get-Partition -DiskNumber $d.Number -ErrorAction Stop) } catch { $partsRead = ([int]$d.NumberOfPartitions -eq 0) }
  [pscustomobject]@{
    Number = [int]$d.Number
    UniqueId = [string]$d.UniqueId
    FriendlyName = [string]$d.FriendlyName
    Manufacturer = [string]$d.Manufacturer
    Model = [string]$d.Model
    SerialNumber = [string]$d.SerialNumber
    Size = [uint64]$d.Size
    BusType = [string]$d.BusType
    PartitionStyle = [string]$d.PartitionStyle
    IsBoot = [bool]$d.IsBoot
    IsSystem = [bool]$d.IsSystem
    IsOffline = [bool]$d.IsOffline
    IsReadOnly = [bool]$d.IsReadOnly
    OperationalStatus = [string](@($d.OperationalStatus) -join ',')
    MediaType = [string]$media[[string]$d.Number]
    PartitionCount = [int]$d.NumberOfPartitions
    PartitionsRead = [bool]$partsRead
    Partitions = @(foreach ($p in $parts) {
      $vol = $null
      try { $vol = Get-Volume -Partition $p -ErrorAction Stop } catch {}
      $letter = [string]$p.DriveLetter
      if ($letter -notmatch '^[A-Za-z]$') { $letter = '' }
      $systemFiles = $false
      if ($letter) {
        foreach ($name in 'Windows\System32', 'EFI', 'bootmgr', 'boot', 'System\Library', 'etc') {
          if (Test-Path -LiteralPath ($letter + ':\' + $name)) { $systemFiles = $true }
        }
      }
      [pscustomobject]@{
        Number = [int]$p.PartitionNumber
        DriveLetter = $letter
        Size = [uint64]$p.Size
        GptType = [string]$p.GptType
        IsBoot = [bool]$p.IsBoot
        IsSystem = [bool]$p.IsSystem
        IsActive = [bool]$p.IsActive
        SystemFiles = $systemFiles
        FileSystem = $(if ($vol) { [string]$vol.FileSystem } else { '' })
        Label = $(if ($vol) { [string]$vol.FileSystemLabel } else { '' })
      }
    })
  }
})
[pscustomobject]@{ SystemDrive = $sys; PageFileDrives = @($pageDrives); ProtectedDrives = @($protected); Disks = $result } | ConvertTo-Json -Depth 6 -Compress
"#;

/// Facts about the running process that PowerShell cannot know.
#[derive(Debug, Default, Clone)]
pub struct WindowsHost {
    /// Drive letters the app itself runs from or keeps data on.
    pub app_drives: Vec<char>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Inventory {
    #[serde(default)]
    system_drive: Option<String>,
    #[serde(default)]
    page_file_drives: Value,
    #[serde(default)]
    protected_drives: Value,
    #[serde(default)]
    disks: Value,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct RawDisk {
    number: Option<i64>,
    friendly_name: Option<String>,
    manufacturer: Option<String>,
    model: Option<String>,
    serial_number: Option<String>,
    size: Option<u64>,
    bus_type: Value,
    partition_style: Value,
    is_boot: Option<bool>,
    is_system: Option<bool>,
    is_offline: Option<bool>,
    is_read_only: Option<bool>,
    operational_status: Option<String>,
    media_type: Option<String>,
    partition_count: Option<u32>,
    partitions_read: Option<bool>,
    partitions: Value,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct RawPartition {
    number: Option<u32>,
    drive_letter: Option<String>,
    size: Option<u64>,
    gpt_type: Option<String>,
    is_boot: Option<bool>,
    is_system: Option<bool>,
    is_active: Option<bool>,
    system_files: Option<bool>,
    file_system: Option<String>,
    label: Option<String>,
}

/// ConvertTo-Json writes a one-element array as a bare object, and Windows
/// PowerShell 5.1 sometimes wraps arrays as `{"value": [...], "Count": n}`;
/// accept all three.
fn items<T: for<'de> Deserialize<'de>>(value: &Value) -> Vec<T> {
    match value {
        Value::Array(list) => list.iter().filter(|v| !v.is_null()).filter_map(|v| serde_json::from_value(v.clone()).ok()).collect(),
        Value::Null => Vec::new(),
        Value::Object(map) if map.len() == 2 && map.contains_key("Count") => {
            map.get("value").map(items).unwrap_or_default()
        }
        other => serde_json::from_value(other.clone()).map(|v| vec![v]).unwrap_or_default(),
    }
}

/// Number of entries `items` would see, parsed or not.
fn item_count(value: &Value) -> usize {
    match value {
        Value::Array(list) => list.iter().filter(|v| !v.is_null()).count(),
        Value::Null => 0,
        Value::Object(map) if map.len() == 2 && map.contains_key("Count") => map.get("value").map(item_count).unwrap_or(0),
        _ => 1,
    }
}

fn letters(value: &Value) -> Vec<char> {
    items::<String>(value).iter().filter_map(|s| s.trim().chars().next()).map(|c| c.to_ascii_uppercase()).collect()
}

fn clean(value: &Option<String>) -> Option<String> {
    value.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// MSFT_Disk.BusType as a name, whether PowerShell printed the name or the code.
fn bus_name(value: &Value) -> String {
    let code = match value {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    };
    if let Some(code) = code {
        return match code {
            1 => "scsi",
            2 => "atapi",
            3 => "ata",
            4 => "1394",
            5 => "ssa",
            6 => "fibre channel",
            7 => "usb",
            8 => "raid",
            9 => "iscsi",
            10 => "sas",
            11 => "sata",
            12 => "sd",
            13 => "mmc",
            14 => "virtual",
            15 => "file backed virtual",
            16 => "storage spaces",
            17 => "nvme",
            _ => "unknown",
        }
        .to_string();
    }
    value.as_str().map(|s| s.trim().to_lowercase()).unwrap_or_else(|| "unknown".to_string())
}

fn partition_style(value: &Value) -> Option<String> {
    let text = match value {
        Value::Number(n) => match n.as_u64() {
            Some(1) => "mbr".to_string(),
            Some(2) => "gpt".to_string(),
            _ => return None,
        },
        Value::String(s) => s.trim().to_lowercase(),
        _ => return None,
    };
    match text.as_str() {
        "gpt" | "2" => Some("gpt".into()),
        "mbr" | "1" => Some("mbr".into()),
        _ => None,
    }
}

const EXTERNAL_MEDIA: [&str; 2] = ["removable media", "external hard disk media"];

/// Buses of disks built into a PC. Virtual disks, storage pools and network
/// disks are never offered.
const INTERNAL_BUSES: [&str; 6] = ["nvme", "sata", "ata", "sas", "scsi", "raid"];

/// GPT type of the reserved partition Windows adds to its disks; it is empty.
const MSR_GPT_TYPE: &str = "{e3c9e316-0b5c-4db8-817d-f92df00215ae}";
/// File systems Windows can read, so the drive letter shows what is on them.
const READABLE: [&str; 5] = ["ntfs", "refs", "exfat", "fat32", "fat"];

/// The two or three partitions this app writes to an internal disk, and nothing else:
/// writing again, also after a failed attempt, loses nothing.
fn is_own_layout(parts: &[&RawPartition]) -> bool {
    let own = |part: &RawPartition, size_mb: u64, label: &str| {
        let found = part.label.as_deref().unwrap_or("").trim();
        part.size == Some(size_mb * 1024 * 1024) && (found.is_empty() || found.eq_ignore_ascii_case(label))
    };
    let layout = [
        (INTERNAL_EFI_MB, VOLUME_LABEL),
        (INTERNAL_RECOVERY_MB, RECOVERY_LABEL),
        (INTERNAL_INSTALLER_MB, INSTALLER_LABEL),
    ];
    !parts.is_empty()
        && parts.len() <= layout.len()
        && parts.iter().zip(layout).all(|(part, (size_mb, label))| own(part, size_mb, label))
}

/// An internal disk is offered only when nothing on it can be another system
/// (Linux, macOS, a second Windows, boot files) and nothing is unknown.
fn check_internal(raw: &RawDisk, parts: &[RawPartition], bus: &str, verdict: &mut Verdict) {
    if bus == "raid" {
        verdict.block("The disk controller is in RAID/RST mode, which macOS does not support; switch it to AHCI in the BIOS");
    }
    if raw.is_offline.unwrap_or(true) {
        verdict.block("The disk is offline in Windows, so its contents cannot be checked");
    }
    if !raw.partitions_read.unwrap_or(false) || raw.partition_count.is_none_or(|count| count as usize != parts.len()) {
        verdict.block("Some partitions of this disk could not be read");
    }
    if !parts.is_empty() && partition_style(&raw.partition_style).is_none() {
        verdict.block("The partition table of this disk is not recognised");
    }
    let gpt_type = |part: &RawPartition| part.gpt_type.as_deref().unwrap_or("").trim().to_lowercase();
    let used: Vec<&RawPartition> = parts.iter().filter(|p| gpt_type(p) != MSR_GPT_TYPE).collect();
    let gpt = partition_style(&raw.partition_style).as_deref() == Some("gpt");
    if gpt && is_own_layout(&used) {
        return;
    }
    for part in used {
        let number = part.number.unwrap_or(0);
        if gpt && gpt_type(part) != BASIC_DATA_GPT_TYPE {
            verdict.block(format!("Partition {number} belongs to another system or starts one (Linux, macOS, recovery or EFI)"));
        } else if !READABLE.contains(&part.file_system.as_deref().unwrap_or("").trim().to_lowercase().as_str()) {
            verdict.block(format!("Windows cannot read partition {number}; it may belong to Linux or macOS"));
        } else if clean(&part.drive_letter).is_none() {
            verdict.block(format!("Partition {number} has no drive letter, so its contents cannot be checked"));
        } else if part.system_files.unwrap_or(true) || part.is_active.unwrap_or(false) {
            verdict.block(format!("Partition {number} holds files of an operating system"));
        }
    }
}

/// Parse the inventory JSON. Only disks on an external bus are returned;
/// system disks among them are flagged with the reason.
pub fn parse_inventory(json: &str, host: &WindowsHost) -> Result<Vec<DiskInfo>, AppError> {
    parse_disks(json, host, InstallTarget::Usb)
}

/// The disks built into this PC, for the layout with EFI and recovery
/// partitions; see [`check_internal`]. A disk without a partition table must
/// also be proven empty by the caller.
pub fn parse_internal(json: &str, host: &WindowsHost) -> Result<Vec<DiskInfo>, AppError> {
    parse_disks(json, host, InstallTarget::InternalDisk)
}

fn parse_disks(json: &str, host: &WindowsHost, target: InstallTarget) -> Result<Vec<DiskInfo>, AppError> {
    let inventory: Inventory = serde_json::from_str(json.trim())
        .map_err(|e| AppError::new("DISK_LIST_PARSE", format!("Unexpected Get-Disk output: {e}")))?;
    let system_drive = inventory
        .system_drive
        .as_deref()
        .and_then(|s| s.trim().chars().next())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('C');
    let page_drives = letters(&inventory.page_file_drives);
    let protected = letters(&inventory.protected_drives);

    let mut disks = Vec::new();
    for raw in items::<RawDisk>(&inventory.disks) {
        // A missing number must never fall back to disk 0.
        let Some(number) = raw.number.and_then(|n| u32::try_from(n).ok()) else { continue };
        let size = raw.size.unwrap_or(0);
        let status = raw.operational_status.clone().unwrap_or_default().to_lowercase();
        if size == 0 || status.contains("no media") {
            continue;
        }
        let bus = bus_name(&raw.bus_type);
        let media = raw.media_type.clone().unwrap_or_default().trim().to_lowercase();
        let external = matches!(bus.as_str(), "usb" | "sd" | "mmc")
            || (bus == "scsi" && EXTERNAL_MEDIA.contains(&media.as_str()));
        let wanted = match target {
            InstallTarget::Usb => external,
            InstallTarget::InternalDisk => !external && INTERNAL_BUSES.contains(&bus.as_str()),
        };
        if !wanted {
            continue;
        }

        let parts = items::<RawPartition>(&raw.partitions);
        let mut verdict = Verdict::default();
        // A partition we cannot read could be the system or a page-file drive.
        if parts.len() != item_count(&raw.partitions) {
            verdict.block("Some partitions of this disk could not be read");
        }
        if raw.is_boot.unwrap_or(false) {
            verdict.system("Windows is running from this disk");
        }
        if raw.is_system.unwrap_or(false) {
            verdict.system("Holds the EFI system partition this PC boots from");
        }
        for part in &parts {
            let letter = part.drive_letter.as_deref().and_then(|l| l.trim().chars().next()).map(|c| c.to_ascii_uppercase());
            if part.is_boot.unwrap_or(false) {
                verdict.system("Windows is running from this disk");
            }
            if part.is_system.unwrap_or(false) {
                verdict.system("Holds the EFI system partition this PC boots from");
            }
            let Some(letter) = letter else { continue };
            if letter == system_drive {
                verdict.system(format!("Holds the Windows system drive ({letter}:)"));
            }
            if page_drives.contains(&letter) {
                verdict.system(format!("Holds a page file ({letter}:)"));
            }
            if host.app_drives.contains(&letter) {
                verdict.system(format!("hackOS Creator runs from or stores its data on this disk ({letter}:)"));
            }
            if protected.contains(&letter) {
                verdict.block(format!("Contains a BitLocker-encrypted volume ({letter}:); decrypt or format it in Windows first"));
            }
        }
        if raw.is_read_only.unwrap_or(false) {
            verdict.block("The disk is write-protected");
        }

        if target == InstallTarget::InternalDisk {
            check_internal(&raw, &parts, &bus, &mut verdict);
        }

        let removable = media == "removable media" || matches!(bus.as_str(), "sd" | "mmc");
        let model = clean(&raw.friendly_name).or_else(|| clean(&raw.model));
        let mut disk = DiskInfo {
            device_path: windows_device_path(number),
            model,
            vendor: clean(&raw.manufacturer),
            serial_number: clean(&raw.serial_number),
            size_bytes: size,
            size_display: size_display(size),
            transport: Some(bus),
            removable,
            partition_table: partition_style(&raw.partition_style),
            partitions: parts
                .iter()
                .map(|p| PartitionInfo {
                    number: p.number.unwrap_or(0),
                    label: clean(&p.label),
                    filesystem: clean(&p.file_system).map(|f| f.to_lowercase()),
                    size_bytes: p.size.unwrap_or(0),
                    mount_point: p
                        .drive_letter
                        .as_deref()
                        .and_then(|l| l.trim().chars().next())
                        .filter(|c| c.is_ascii_alphabetic())
                        .map(|c| format!("{}:\\", c.to_ascii_uppercase())),
                })
                .collect(),
            is_system_disk: false,
            blocked_reason: None,
        };
        verdict.apply(&mut disk);
        disks.push(disk);
    }
    Ok(disks)
}

/// GPT type of a Basic Data partition (what `create partition primary` makes).
pub const BASIC_DATA_GPT_TYPE: &str = "{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}";

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{"SystemDrive":"C","PageFileDrives":"C","ProtectedDrives":["F"],"Disks":[
      {"Number":0,"UniqueId":"eui.0025","FriendlyName":"Samsung SSD 980 PRO 1TB","Manufacturer":"","Model":"Samsung SSD 980 PRO 1TB","SerialNumber":"S5GXNX0R","Size":1000204886016,"BusType":"NVMe","PartitionStyle":"GPT","IsBoot":true,"IsSystem":true,"IsOffline":false,"IsReadOnly":false,"OperationalStatus":"Online","MediaType":"Fixed hard disk media",
       "Partitions":[{"Number":1,"DriveLetter":"","Size":104857600,"GptType":"{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}","IsBoot":false,"IsSystem":true,"FileSystem":"FAT32","Label":""},
                     {"Number":3,"DriveLetter":"C","Size":999000000000,"GptType":"{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}","IsBoot":true,"IsSystem":false,"FileSystem":"NTFS","Label":"Windows"}]},
      {"Number":2,"UniqueId":"USBSTOR\\DISK&VEN_SANDISK","FriendlyName":"SanDisk Ultra USB 3.0","Manufacturer":"SanDisk","Model":"Ultra USB 3.0","SerialNumber":"4C530001231115117453  ","Size":30752000000,"BusType":"USB","PartitionStyle":"MBR","IsBoot":false,"IsSystem":false,"IsOffline":false,"IsReadOnly":false,"OperationalStatus":"Online","MediaType":"Removable Media",
       "Partitions":{"Number":1,"DriveLetter":"E","Size":30750000000,"GptType":"","IsBoot":false,"IsSystem":false,"FileSystem":"exFAT","Label":"STICK"}},
      {"Number":3,"FriendlyName":"WD Elements","Manufacturer":"WD","Model":"Elements 25A3","SerialNumber":"","Size":2000365289472,"BusType":7,"PartitionStyle":2,"IsBoot":false,"IsSystem":false,"IsReadOnly":false,"OperationalStatus":"Online","MediaType":"External hard disk media",
       "Partitions":[{"Number":1,"DriveLetter":"F","Size":2000000000000,"FileSystem":"NTFS","Label":"Backup"}]},
      {"Number":4,"FriendlyName":"Generic SD Reader","BusType":"SD","Size":0,"OperationalStatus":"No Media","Partitions":[]},
      {"Number":5,"FriendlyName":"Kingston DataTraveler","Manufacturer":"Kingston","BusType":"USB","PartitionStyle":"RAW","Size":15500000000,"IsBoot":false,"IsSystem":false,"IsReadOnly":true,"MediaType":"Removable Media","Partitions":[]},
      {"Number":6,"FriendlyName":"Windows To Go","BusType":"USB","PartitionStyle":"GPT","Size":64000000000,"IsBoot":false,"IsSystem":false,"MediaType":"External hard disk media",
       "Partitions":[{"Number":2,"DriveLetter":"G","Size":63000000000,"FileSystem":"NTFS","Label":"Portable"}]},
      {"Number":7,"FriendlyName":"Msft Virtual Disk","BusType":"SCSI","Size":127000000000,"MediaType":"Fixed hard disk media","Partitions":[]},
      {"FriendlyName":"Broken entry without number","BusType":"USB","Size":8000000000}
    ]}"#;

    fn parse() -> Vec<DiskInfo> {
        parse_inventory(FIXTURE, &WindowsHost { app_drives: vec!['G'] }).unwrap()
    }

    #[test]
    fn only_external_disks_with_media_are_listed() {
        let disks = parse();
        let paths: Vec<_> = disks.iter().map(|d| d.device_path.as_str()).collect();
        assert_eq!(paths, [r"\\.\PhysicalDrive2", r"\\.\PhysicalDrive3", r"\\.\PhysicalDrive5", r"\\.\PhysicalDrive6"]);
    }

    #[test]
    fn usb_stick_fields() {
        let disks = parse();
        let stick = &disks[0];
        assert_eq!(stick.model.as_deref(), Some("SanDisk Ultra USB 3.0"));
        assert_eq!(stick.vendor.as_deref(), Some("SanDisk"));
        assert_eq!(stick.serial_number.as_deref(), Some("4C530001231115117453"));
        assert_eq!(stick.transport.as_deref(), Some("usb"));
        assert!(stick.removable);
        assert_eq!(stick.partition_table.as_deref(), Some("mbr"));
        assert_eq!(stick.size_display, "30.8 GB");
        assert_eq!(stick.partitions.len(), 1);
        assert_eq!(stick.partitions[0].mount_point.as_deref(), Some("E:\\"));
        assert_eq!(stick.partitions[0].filesystem.as_deref(), Some("exfat"));
        assert!(!stick.is_system_disk);
        assert!(stick.blocked_reason.is_none());
    }

    #[test]
    fn numeric_bus_and_style_codes_are_understood() {
        let disks = parse();
        let hdd = &disks[1];
        assert_eq!(hdd.transport.as_deref(), Some("usb"));
        assert_eq!(hdd.partition_table.as_deref(), Some("gpt"));
        assert!(!hdd.removable);
        assert!(hdd.serial_number.is_none());
    }

    #[test]
    fn bitlocker_and_read_only_disks_are_blocked_but_not_system() {
        let disks = parse();
        let hdd = &disks[1];
        assert!(!hdd.is_system_disk);
        assert!(hdd.blocked_reason.as_deref().unwrap().contains("BitLocker"));
        let ro = &disks[2];
        assert!(!ro.is_system_disk);
        assert!(ro.blocked_reason.as_deref().unwrap().contains("write-protected"));
        assert!(ro.partition_table.is_none());
    }

    #[test]
    fn disk_hosting_the_app_is_a_system_disk() {
        let disks = parse();
        let wtg = &disks[3];
        assert!(wtg.is_system_disk);
        assert!(wtg.blocked_reason.as_deref().unwrap().contains("(G:)"));
    }

    #[test]
    fn boot_disk_on_usb_is_flagged() {
        let json = r#"{"SystemDrive":"C","PageFileDrives":[],"ProtectedDrives":[],"Disks":[
          {"Number":1,"FriendlyName":"USB SSD","BusType":"USB","Size":256000000000,"IsBoot":true,"IsSystem":false,"MediaType":"External hard disk media",
           "Partitions":[{"Number":1,"DriveLetter":"","Size":100000000,"IsSystem":true},{"Number":2,"DriveLetter":"C","Size":255000000000,"IsBoot":true}]},
          {"Number":2,"FriendlyName":"Pagefile stick","BusType":"USB","Size":16000000000,"MediaType":"Removable Media",
           "Partitions":[{"Number":1,"DriveLetter":"P","Size":16000000000}]}]}"#;
        let json = json.replace(r#""PageFileDrives":[]"#, r#""PageFileDrives":["C","P"]"#);
        let disks = parse_inventory(&json, &WindowsHost::default()).unwrap();
        assert!(disks[0].is_system_disk);
        let reason = disks[0].blocked_reason.clone().unwrap();
        assert!(reason.contains("Windows is running"));
        assert!(reason.contains("EFI system partition"));
        assert!(reason.contains("system drive (C:)"));
        assert!(disks[1].is_system_disk);
        assert!(disks[1].blocked_reason.as_deref().unwrap().contains("page file (P:)"));
    }

    #[test]
    fn single_disk_object_and_empty_inventory() {
        let single = r#"{"SystemDrive":"C","Disks":{"Number":9,"FriendlyName":"Stick","BusType":"USB","Size":8000000000,"MediaType":"Removable Media","Partitions":null}}"#;
        let disks = parse_inventory(single, &WindowsHost::default()).unwrap();
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].device_path, r"\\.\PhysicalDrive9");
        assert!(disks[0].partitions.is_empty());
        let empty = r#"{"SystemDrive":"C","PageFileDrives":[],"ProtectedDrives":[],"Disks":[]}"#;
        assert!(parse_inventory(empty, &WindowsHost::default()).unwrap().is_empty());
        assert!(parse_inventory("not json", &WindowsHost::default()).is_err());
    }

    #[test]
    fn unreadable_partitions_block_the_disk() {
        let json = r#"{"SystemDrive":"C","Disks":[{"Number":4,"FriendlyName":"Stick","BusType":"USB","Size":16000000000,"MediaType":"Removable Media",
           "Partitions":[{"Number":1,"DriveLetter":"E","Size":8000000000},{"Number":"two","DriveLetter":"C","Size":8000000000}]}]}"#;
        let disks = parse_inventory(json, &WindowsHost::default()).unwrap();
        assert_eq!(disks[0].partitions.len(), 1);
        assert!(disks[0].blocked_reason.as_deref().unwrap().contains("could not be read"));
    }

    #[test]
    fn wrapped_arrays_from_windows_powershell_are_unwrapped() {
        let json = r#"{"SystemDrive":"C","PageFileDrives":{"value":["P"],"Count":1},"ProtectedDrives":[],"Disks":{"value":[
          {"Number":4,"FriendlyName":"Stick","BusType":"USB","Size":16000000000,"MediaType":"Removable Media",
           "Partitions":{"value":[{"Number":1,"DriveLetter":"P","Size":16000000000}],"Count":1}}],"Count":1}}"#;
        let disks = parse_inventory(json, &WindowsHost::default()).unwrap();
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].partitions.len(), 1);
        assert!(disks[0].is_system_disk);
        assert!(disks[0].blocked_reason.as_deref().unwrap().contains("page file (P:)"));
    }

    /// Verdict for one internal SATA disk with the given partitions.
    fn internal(disk: &str, partitions: &str) -> DiskInfo {
        let json = format!(
            r#"{{"SystemDrive":"C","PageFileDrives":[],"ProtectedDrives":["K"],"Disks":[{{"Number":1,"FriendlyName":"SSD","Size":256060514304,
              "BusType":"SATA","MediaType":"Fixed hard disk media","IsBoot":false,"IsSystem":false,"IsOffline":false,"IsReadOnly":false,
              "PartitionStyle":"GPT","PartitionsRead":true,{disk}"Partitions":[{partitions}]}}]}}"#
        );
        // serde keeps the last duplicate only for maps, so overrides replace the default.
        let value: Value = serde_json::from_str(&json).unwrap();
        let mut value = value;
        let count = value["Disks"][0]["Partitions"].as_array().unwrap().len();
        if value["Disks"][0].get("PartitionCount").is_none() {
            value["Disks"][0]["PartitionCount"] = count.into();
        }
        let mut found = parse_internal(&value.to_string(), &WindowsHost::default()).unwrap();
        assert_eq!(found.len(), 1);
        found.remove(0)
    }

    const DATA: &str = r#"{"Number":2,"DriveLetter":"D","Size":200000000000,"GptType":"{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}","IsActive":false,"SystemFiles":false,"FileSystem":"NTFS","Label":"Games"}"#;
    const MSR: &str = r#"{"Number":1,"DriveLetter":"","Size":16777216,"GptType":"{e3c9e316-0b5c-4db8-817d-f92df00215ae}","FileSystem":"","Label":""}"#;

    #[test]
    fn internal_disks_with_only_plain_data_are_offered() {
        for (disk, parts) in [
            (r#""PartitionStyle":"RAW","#, String::new()),
            ("", String::new()),
            ("", MSR.to_string()),
            ("", format!("{MSR},{DATA}")),
            (r#""PartitionStyle":"MBR","#, DATA.replace("{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}", "")),
        ] {
            let found = internal(disk, &parts);
            assert!(!super::super::is_blocked(&found), "{parts}: {found:?}");
        }
    }

    #[test]
    fn internal_disks_with_another_system_are_blocked() {
        let replaced = |from: &str, to: &str| {
            assert!(DATA.contains(from));
            DATA.replace(from, to)
        };
        let basic = "{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}";
        for (disk, parts, reason) in [
            // Linux: its own type, and ext4 inside a Windows data partition.
            ("", replaced(basic, "{0fc63daf-8483-4772-8e79-3d69d8477de4}"), "belongs to another system"),
            ("", replaced(r#""NTFS""#, r#""""#), "may belong to Linux"),
            ("", replaced(r#""NTFS""#, r#""RAW""#), "may belong to Linux"),
            // macOS, an EFI partition, Windows recovery.
            ("", replaced(basic, "{7c3457ef-0000-11aa-aa11-00306543ecac}"), "belongs to another system"),
            ("", replaced(basic, "{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}"), "belongs to another system"),
            ("", replaced(basic, "{de94bba4-06d1-4d40-a16a-bfd50179d6ac}"), "belongs to another system"),
            // A second Windows, an active MBR partition, an unknown flag.
            ("", replaced(r#""SystemFiles":false"#, r#""SystemFiles":true"#), "files of an operating system"),
            ("", replaced(r#""SystemFiles":false,"#, ""), "files of an operating system"),
            (r#""PartitionStyle":"MBR","#, replaced(r#""IsActive":false"#, r#""IsActive":true"#), "files of an operating system"),
            ("", replaced(r#""DriveLetter":"D""#, r#""DriveLetter":"""#), "no drive letter"),
            ("", replaced(r#""DriveLetter":"D""#, r#""DriveLetter":"K""#), "BitLocker"),
            // Contents that could not be read completely.
            (r#""PartitionCount":3,"#, DATA.to_string(), "could not be read"),
            (r#""PartitionsRead":false,"#, String::new(), "could not be read"),
            (r#""IsOffline":true,"#, String::new(), "offline"),
            (r#""PartitionStyle":"RAW","#, DATA.to_string(), "not recognised"),
            (r#""BusType":"RAID","#, String::new(), "AHCI"),
        ] {
            let found = internal(disk, &parts);
            assert!(found.blocked_reason.as_deref().is_some_and(|r| r.contains(reason)), "{reason}: {found:?}");
        }
        assert!(internal(r#""IsSystem":true,"#, "").is_system_disk);
        assert!(internal("", &replaced(r#""DriveLetter":"D""#, r#""DriveLetter":"C""#)).is_system_disk);
    }

    #[test]
    fn the_layout_of_this_app_can_be_written_again() {
        let efi = r#"{"Number":1,"DriveLetter":"","Size":536870912,"GptType":"{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}","FileSystem":"FAT32","Label":"OPENCORE"}"#;
        let recovery = r#"{"Number":2,"DriveLetter":"E","Size":10737418240,"GptType":"{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}","SystemFiles":false,"FileSystem":"FAT32","Label":"RECOVERY"}"#;
        assert!(internal("", &format!("{efi},{recovery}")).blocked_reason.is_none());
        // An attempt that stopped before formatting.
        let raw = recovery.replace("FAT32", "").replace("RECOVERY", "");
        assert!(internal("", &format!("{efi},{raw}")).blocked_reason.is_none());
        // With the full installer.
        let installer = r#"{"Number":3,"DriveLetter":"F","Size":21474836480,"GptType":"{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}","SystemFiles":false,"FileSystem":"exFAT","Label":"HACKOS"}"#;
        assert!(internal("", &format!("{efi},{recovery},{installer}")).blocked_reason.is_none());
        assert!(internal("", &format!("{efi},{recovery},{installer},{}", installer.replace("HACKOS", "DATA").replace("exFAT", "")))
            .blocked_reason
            .is_some());
        // macOS was installed in the meantime.
        let apfs = r#"{"Number":3,"DriveLetter":"","Size":200000000000,"GptType":"{7c3457ef-0000-11aa-aa11-00306543ecac}","FileSystem":"","Label":""}"#;
        assert!(internal("", &format!("{efi},{recovery},{apfs}")).blocked_reason.is_some());
        // Somebody else's EFI partition of the same size.
        assert!(internal("", &efi.replace("OPENCORE", "SYSTEM")).blocked_reason.is_some());
    }

    #[test]
    fn usb_and_internal_lists_do_not_overlap() {
        let internal = parse_internal(FIXTURE, &WindowsHost::default()).unwrap();
        let paths: Vec<_> = internal.iter().map(|d| d.device_path.as_str()).collect();
        assert_eq!(paths, [r"\\.\PhysicalDrive0", r"\\.\PhysicalDrive7"]);
        assert!(internal[0].is_system_disk);
    }
}
