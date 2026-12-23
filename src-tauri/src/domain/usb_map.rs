//! Import a codeless USBToolBox map for a particular PC. Only the property
//! list is stored in the build options; the build never needs the source folder.

use std::collections::HashSet;
use std::io::{Cursor, Read};
use std::path::Path;

use plist::{Dictionary, Value};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::AppError;

pub const BUNDLE: &str = "UTBMap.kext";
pub const ID: &str = "UTBMap";
pub const BUNDLE_ID: &str = "com.dhinakg.USBToolBox.map";
const DRIVER: &str = "com.dhinakg.USBToolBox.kext";
const MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "BuildOptions.ts")]
pub struct UsbMapInfo {
    pub plist: String,
    pub controllers: u32,
    pub ports: u32,
}

/// One USB controller of this PC as the port mapper sees it right now.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "UsbMapper.ts")]
pub struct UsbLiveController {
    /// Windows device instance id; stable while the PC is running.
    pub id: String,
    pub name: String,
    pub vendor_id: String,
    pub device_id: String,
    pub bus: u32,
    pub device: u32,
    pub function: u32,
    pub xhci: bool,
    pub ports: Vec<UsbLivePort>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "UsbMapper.ts")]
pub struct UsbLivePort {
    pub index: u32,
    /// "usb2" | "usb3"
    pub speed_class: String,
    /// Connector type reported by the firmware, as an AppleUSB value.
    pub connector: Option<u32>,
    pub user_connectable: Option<bool>,
    /// Port of the same connector that serves the other speed class.
    pub companion: Option<u32>,
    pub connected: bool,
    /// "vvvv:pppp" of the connected device, when Windows could read it.
    pub device_id: Option<String>,
    pub is_hub: bool,
}

/// The ports a user kept for one controller.
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "UsbMapper.ts")]
pub struct UsbMapSelection {
    pub vendor_id: String,
    pub device_id: String,
    pub bus: u32,
    pub device: u32,
    pub function: u32,
    pub xhci: bool,
    pub ports: Vec<UsbMapPort>,
}

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "UsbMapper.ts")]
pub struct UsbMapPort {
    pub index: u32,
    pub speed_class: String,
    pub connector: u32,
}

/// `UsbConnector` values macOS knows.
const CONNECTORS: [u32; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 255];

fn invalid(message: impl Into<String>) -> AppError {
    AppError::new("USB_MAP_INVALID", message).recoverable()
}

fn text<'a>(dict: &'a Dictionary, key: &str) -> Option<&'a str> {
    dict.get(key)?
        .as_string()
        .filter(|value| !value.trim().is_empty())
}

fn number(dict: &Dictionary, key: &str) -> Option<u32> {
    let bytes = dict.get(key)?.as_data()?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn controller_match(controller: &Dictionary) -> bool {
    let named = text(controller, "IONameMatch")
        .is_some_and(|name| name.len() <= 4 && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'));
    let path =
        text(controller, "IOPathMatch").is_some_and(|path| path.contains('/') && !path.contains(['*', '?']));
    let pci_id = text(controller, "IOPCIPrimaryMatch")
        .and_then(|id| id.strip_prefix("0x"))
        .is_some_and(|id| id.len() == 8 && id.bytes().all(|c| c.is_ascii_hexdigit()));
    let property = controller.get("IOPropertyMatch").and_then(Value::as_dictionary);
    let address = property.is_some_and(|p| {
        if number(p, "bus-number").is_some_and(|n| n <= 255) {
            return true;
        }
        let Some(bdf) = text(p, "pcidebug") else {
            return false;
        };
        let mut fields = bdf.split(':');
        [255, 31, 7].into_iter().all(|max| {
            fields
                .next()
                .and_then(|s| s.parse::<u16>().ok())
                .is_some_and(|n| n <= max)
        }) && fields.next().is_none()
    });
    named || path || pci_id || address
}

fn check_controller(name: &str, controller: &Dictionary) -> Result<u32, AppError> {
    if text(controller, "IOClass") != Some("USBToolBox")
        || text(controller, "CFBundleIdentifier") != Some(DRIVER)
        || text(controller, "IOProviderClass") != Some("IOPCIDevice")
        || text(controller, "IOMatchCategory") != Some("USBToolBox")
    {
        return Err(invalid(format!(
            "{name} is not a USBToolBox PCI controller. Choose a UTBMap made for this PC."
        )));
    }
    if !controller_match(controller) {
        return Err(invalid(format!("{name} has no controller-specific match.")));
    }
    let settings = controller
        .get("IOProviderMergeProperties")
        .and_then(Value::as_dictionary)
        .ok_or_else(|| invalid(format!("{name} has no USB port map.")))?;
    let ports = settings
        .get("ports")
        .and_then(Value::as_dictionary)
        .ok_or_else(|| invalid(format!("{name} has no ports dictionary.")))?;
    if ports.len() > 15 {
        return Err(invalid(format!(
            "{name} has {} enabled ports; keep at most 15 per controller.",
            ports.len()
        )));
    }
    let limit = number(settings, "port-count")
        .filter(|limit| *limit <= 255)
        .ok_or_else(|| invalid(format!("{name} has an invalid port-count.")))?;
    let mut indices = HashSet::new();
    for (label, value) in ports {
        let port = value
            .as_dictionary()
            .ok_or_else(|| invalid(format!("{name}/{label} is not a port dictionary.")))?;
        let index = number(port, "port")
            .filter(|n| (1..=limit).contains(n))
            .ok_or_else(|| invalid(format!("{name}/{label} is outside the controller's port-count.")))?;
        if !indices.insert(index) {
            return Err(invalid(format!("{name} maps port {index} more than once.")));
        }
        if !port
            .get("UsbConnector")
            .and_then(Value::as_unsigned_integer)
            .is_some_and(|n| n <= 255)
        {
            return Err(invalid(format!("{name}/{label} has no valid UsbConnector.")));
        }
    }
    Ok(ports.len() as u32)
}

pub fn inspect(bytes: &[u8]) -> Result<UsbMapInfo, AppError> {
    if bytes.len() > MAX_BYTES {
        return Err(invalid("The USB map exceeds 1 MiB."));
    }
    let value = Value::from_reader(Cursor::new(bytes))
        .map_err(|_| invalid("Cannot read the USB map as a property list."))?;
    let info = value
        .as_dictionary()
        .ok_or_else(|| invalid("The USB map must contain a dictionary."))?;
    if text(info, "CFBundlePackageType") != Some("KEXT")
        || text(info, "CFBundleIdentifier") != Some(BUNDLE_ID)
        || info
            .keys()
            .any(|k| k.starts_with("CFBundleExecutable") || k.starts_with("IOKitPersonalities_"))
    {
        return Err(invalid("Choose the codeless UTBMap.kext produced for this PC."));
    }
    let personalities = info
        .get("IOKitPersonalities")
        .and_then(Value::as_dictionary)
        .ok_or_else(|| invalid("The USB map has no IOKitPersonalities."))?;
    let mut ports = 0;
    for (name, personality) in personalities {
        let controller = personality
            .as_dictionary()
            .ok_or_else(|| invalid(format!("{name} is not a controller dictionary.")))?;
        ports += check_controller(name, controller)?;
    }
    if ports == 0 {
        return Err(invalid("The map does not enable any USB ports."));
    }
    let mut clean = Dictionary::new();
    for key in [
        "CFBundleIdentifier",
        "CFBundleName",
        "CFBundleVersion",
        "CFBundleShortVersionString",
        "CFBundlePackageType",
        "CFBundleInfoDictionaryVersion",
        "OSBundleRequired",
    ] {
        if let Some(value) = text(info, key) {
            clean.insert(key.to_owned(), Value::String(value.to_owned()));
        }
    }
    if text(&clean, "CFBundleVersion").is_none() {
        return Err(invalid("The USB map has no CFBundleVersion."));
    }
    let version = match info.get("OSBundleLibraries") {
        Some(libraries) => libraries
            .as_dictionary()
            .filter(|libs| libs.len() == 1)
            .and_then(|libs| text(libs, DRIVER))
            .ok_or_else(|| invalid("The map must depend only on USBToolBox.kext."))?,
        None => "1.0.0",
    };
    let mut libraries = Dictionary::new();
    libraries.insert(DRIVER.into(), Value::String(version.into()));
    clean.insert("OSBundleLibraries".into(), Value::Dictionary(libraries));
    clean.insert(
        "IOKitPersonalities".into(),
        Value::Dictionary(personalities.clone()),
    );
    let mut xml = Vec::new();
    Value::Dictionary(clean)
        .to_writer_xml(&mut xml)
        .map_err(|_| invalid("Cannot write the USB map."))?;
    if xml.len() > MAX_BYTES {
        return Err(invalid("The USB map exceeds 1 MiB as XML."));
    }
    Ok(UsbMapInfo {
        plist: String::from_utf8(xml).map_err(|_| invalid("Cannot encode the USB map."))?,
        controllers: personalities.len() as u32,
        ports,
    })
}

fn data(value: u32) -> Value {
    Value::Data(value.to_le_bytes().to_vec())
}

fn hex_id(id: &str) -> Result<String, AppError> {
    let id = id.trim().trim_start_matches("0x").to_ascii_lowercase();
    if id.len() != 4 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid("A USB controller has no readable PCI ID."));
    }
    Ok(id)
}

/// Build a UTBMap from the ports the user kept. Controllers without a kept
/// port are left out, so macOS uses its own port list for them.
///
/// A controller is matched by its PCI ID, or by its PCI address when the PC
/// has several controllers with the same ID. `all` lists every controller.
pub fn generate(all: &[UsbMapSelection]) -> Result<UsbMapInfo, AppError> {
    let ids = all
        .iter()
        .map(|c| Ok(format!("0x{}{}", hex_id(&c.device_id)?, hex_id(&c.vendor_id)?)))
        .collect::<Result<Vec<_>, AppError>>()?;
    let mut personalities = Dictionary::new();
    for (controller, id) in all.iter().zip(&ids) {
        let Some(highest) = controller.ports.iter().map(|p| p.index).max() else {
            continue;
        };
        let address = format!("{}:{}:{}", controller.bus, controller.device, controller.function);
        let mut entry = Dictionary::new();
        for (key, value) in [
            ("CFBundleIdentifier", DRIVER),
            ("IOClass", "USBToolBox"),
            ("IOMatchCategory", "USBToolBox"),
            ("IOProviderClass", "IOPCIDevice"),
        ] {
            entry.insert(key.into(), Value::String(value.into()));
        }
        if ids.iter().filter(|other| *other == id).count() == 1 {
            entry.insert("IOPCIPrimaryMatch".into(), Value::String(id.clone()));
        } else {
            let mut property = Dictionary::new();
            property.insert("pcidebug".into(), Value::String(address.clone()));
            entry.insert("IOPropertyMatch".into(), Value::Dictionary(property));
        }

        let mut kept = controller.ports.clone();
        kept.sort_by_key(|p| p.index);
        let (mut hs, mut ss) = (0, 0);
        let mut ports = Dictionary::new();
        for port in kept {
            if !CONNECTORS.contains(&port.connector) {
                return Err(invalid(format!("Port {} has an unknown connector type.", port.index)));
            }
            let usb3 = port.speed_class == "usb3";
            let count = if usb3 { &mut ss } else { &mut hs };
            *count += 1;
            let label = match (controller.xhci, usb3) {
                (true, true) => format!("SS{count:02}"),
                (true, false) => format!("HS{count:02}"),
                (false, _) => format!("PRT{count}"),
            };
            let mut item = Dictionary::new();
            item.insert("port".into(), data(port.index));
            item.insert("UsbConnector".into(), Value::Integer(port.connector.into()));
            ports.insert(label, Value::Dictionary(item));
        }
        let mut settings = Dictionary::new();
        settings.insert("port-count".into(), data(highest));
        settings.insert("ports".into(), Value::Dictionary(ports));
        entry.insert("IOProviderMergeProperties".into(), Value::Dictionary(settings));
        if personalities.insert(address.clone(), Value::Dictionary(entry)).is_some() {
            return Err(invalid(format!("Two USB controllers share the address {address}.")));
        }
    }
    let mut info = Dictionary::new();
    for (key, value) in [
        ("CFBundleIdentifier", BUNDLE_ID),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleName", ID),
        ("CFBundlePackageType", "KEXT"),
        ("CFBundleShortVersionString", "1.0"),
        ("CFBundleVersion", "1.0"),
        ("OSBundleRequired", "Root"),
    ] {
        info.insert(key.into(), Value::String(value.into()));
    }
    info.insert("IOKitPersonalities".into(), Value::Dictionary(personalities));
    let mut xml = Vec::new();
    Value::Dictionary(info)
        .to_writer_xml(&mut xml)
        .map_err(|_| invalid("Cannot write the USB map."))?;
    // The same checks as for an imported map: port limits, duplicates, match.
    inspect(&xml)
}

pub fn read(folder: &Path) -> Result<UsbMapInfo, AppError> {
    let bundle = if folder
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("kext"))
    {
        folder.to_path_buf()
    } else {
        folder.join(BUNDLE)
    };
    let path = bundle.join("Contents/Info.plist");
    if !path.is_file() {
        return Err(invalid("Select UTBMap.kext or the folder containing it."));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    inspect(&bytes)
}
