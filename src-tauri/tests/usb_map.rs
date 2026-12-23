use std::io::Cursor;

use app_lib::domain::model::{BuildOptions, HardwareProfile, MacOsVersion, PlistScalar};
use app_lib::domain::{planner, usb_map};
use plist::Value;

const MAP: &str = include_str!("fixtures/usb-port-map.plist");

#[test]
fn usbtoolbox_maps_round_trip_as_xml_and_binary() {
    let xml = usb_map::inspect(MAP.as_bytes()).unwrap();
    assert_eq!((xml.controllers, xml.ports), (1, 2));
    let original = Value::from_reader(Cursor::new(MAP)).unwrap();
    let mut bytes = Vec::new();
    original.to_writer_binary(&mut bytes).unwrap();
    assert_eq!(usb_map::inspect(&bytes).unwrap().plist, xml.plist);
    let captured = Value::from_reader(Cursor::new(&xml.plist)).unwrap();
    assert_eq!(original, captured);
}

#[test]
fn invalid_port_numbers_and_unscoped_maps_are_rejected() {
    for bad in [
        MAP.replace("IONameMatch", "IOPCIClassMatch"),
        MAP.replace("<data>AQAAAA==</data>", "<data>EQAAAA==</data>"),
        MAP.replace("<data>AQAAAA==</data>", "<data>EgAAAA==</data>"),
        MAP.replace("<data>AQAAAA==</data>", "<data>AAAAAA==</data>"),
        MAP.replace("<integer>255</integer>", "<integer>-1</integer>"),
        MAP.replace("<key>OSBundleRequired</key>", "<key>CFBundleExecutable</key>"),
        MAP.replace(
            "<string>USBToolBox</string>",
            "<string>AppleUSBHostMergeProperties</string>",
        ),
    ] {
        assert_eq!(
            usb_map::inspect(bad.as_bytes()).unwrap_err().code,
            "USB_MAP_INVALID"
        );
    }
}

#[test]
fn accepts_the_controller_matches_written_by_usbtoolbox() {
    let key = "<key>IONameMatch</key><string>XHC</string>";
    for selector in [
        "<key>IOPropertyMatch</key><dict><key>pcidebug</key><string>0:20:0</string></dict>",
        "<key>IOPropertyMatch</key><dict><key>bus-number</key><data>AAAAAA==</data></dict>",
        "<key>IOPCIPrimaryMatch</key><string>0x9d2f8086</string>",
        "<key>IOPathMatch</key><string>IOService:/PCI0@0/XHC@14</string>",
    ] {
        assert_eq!(
            usb_map::inspect(MAP.replace(key, selector).as_bytes())
                .unwrap()
                .ports,
            2
        );
    }
    for selector in [
        "<key>IONameMatch</key><string>*</string>",
        "<key>IOPathMatch</key><string>/*</string>",
        "<key>IOPCIPrimaryMatch</key><string>0x00000000&amp;0x00000000</string>",
        "<key>IOPropertyMatch</key><dict><key>pcidebug</key><string>0:32:0</string></dict>",
    ] {
        assert!(usb_map::inspect(MAP.replace(key, selector).as_bytes()).is_err());
    }
}

#[test]
fn counts_enabled_ports_per_controller() {
    let mut value = Value::from_reader(Cursor::new(MAP)).unwrap();
    let controllers = value
        .as_dictionary_mut()
        .unwrap()
        .get_mut("IOKitPersonalities")
        .unwrap()
        .as_dictionary_mut()
        .unwrap();
    let mut second = controllers["XHC"].clone();
    second
        .as_dictionary_mut()
        .unwrap()
        .insert("IONameMatch".into(), Value::String("XHC2".into()));
    let settings = second
        .as_dictionary_mut()
        .unwrap()
        .get_mut("IOProviderMergeProperties")
        .unwrap()
        .as_dictionary_mut()
        .unwrap();
    let ports = settings.get_mut("ports").unwrap().as_dictionary_mut().unwrap();
    let template = ports["HS01"].clone();
    ports.clear();
    let encode = |value: &Value| {
        let mut bytes = Vec::new();
        value.to_writer_binary(&mut bytes).unwrap();
        usb_map::inspect(&bytes)
    };
    for i in 1_u32..=16 {
        let mut port = template.clone();
        port.as_dictionary_mut()
            .unwrap()
            .insert("port".into(), Value::Data(i.to_le_bytes().to_vec()));
        ports.insert(format!("HS{i:02}"), port);
    }
    controllers.insert("XHC2".into(), second);
    assert!(encode(&value).is_err());
    let second = value
        .as_dictionary_mut()
        .unwrap()
        .get_mut("IOKitPersonalities")
        .unwrap()
        .as_dictionary_mut()
        .unwrap()
        .get_mut("XHC2")
        .unwrap()
        .as_dictionary_mut()
        .unwrap();
    let ports = second
        .get_mut("IOProviderMergeProperties")
        .unwrap()
        .as_dictionary_mut()
        .unwrap()
        .get_mut("ports")
        .unwrap()
        .as_dictionary_mut()
        .unwrap();
    ports.remove("HS16");
    let map = encode(&value).unwrap();
    assert_eq!((map.controllers, map.ports), (2, 17));
}

#[test]
fn custom_map_replaces_the_default_and_port_limit_patch() {
    let profile: HardwareProfile =
        serde_json::from_str(include_str!("fixtures/profiles/kabyr_i78650u_latitude7490.json")).unwrap();
    for target in [MacOsVersion::Catalina, MacOsVersion::Ventura, MacOsVersion::Tahoe] {
        let options = BuildOptions {
            target,
            usb_port_map: Some(MAP.into()),
            ..Default::default()
        };
        let plan = planner::plan(&profile, &options).unwrap();
        assert!(plan
            .kexts
            .iter()
            .any(|k| k.bundle == usb_map::BUNDLE && k.enabled && k.required));
        assert!(plan
            .kexts
            .iter()
            .any(|k| k.bundle == "USBToolBox.kext" && k.enabled && k.required));
        assert!(!plan.kexts.iter().any(|k| k.bundle == "UTBDefault.kext"));
        assert_eq!(
            plan.kernel_quirks.get("XhciPortLimit"),
            Some(&PlistScalar::Bool(false))
        );
        assert!(!plan
            .post_install
            .iter()
            .chain(&plan.notes)
            .any(|n| n.title == "Map the USB ports"));
    }
}

fn controller(device_id: &str, device: u32, ports: &[(u32, &str, u32)]) -> usb_map::UsbMapSelection {
    usb_map::UsbMapSelection {
        vendor_id: "8086".into(),
        device_id: device_id.into(),
        bus: 0,
        device,
        function: 0,
        xhci: true,
        ports: ports
            .iter()
            .map(|(index, speed, connector)| usb_map::UsbMapPort {
                index: *index,
                speed_class: speed.to_string(),
                connector: *connector,
            })
            .collect(),
    }
}

fn personality(info: &usb_map::UsbMapInfo, address: &str) -> plist::Dictionary {
    let value = plist::Value::from_reader_xml(info.plist.as_bytes()).unwrap();
    value.as_dictionary().unwrap()["IOKitPersonalities"].as_dictionary().unwrap()[address]
        .as_dictionary()
        .unwrap()
        .clone()
}

#[test]
fn generates_a_map_from_kept_ports() {
    let info = usb_map::generate(&[
        controller("7ae0", 20, &[(17, "usb3", 3), (1, "usb2", 3), (14, "usb2", 255)]),
        controller("1138", 13, &[]),
    ])
    .unwrap();
    assert_eq!((info.controllers, info.ports), (1, 3));
    let entry = personality(&info, "0:20:0");
    assert_eq!(entry["IOPCIPrimaryMatch"].as_string(), Some("0x7ae08086"));
    let settings = entry["IOProviderMergeProperties"].as_dictionary().unwrap();
    assert_eq!(settings["port-count"].as_data(), Some(&[17, 0, 0, 0][..]));
    let ports = settings["ports"].as_dictionary().unwrap();
    let port = |name: &str| {
        let p = ports[name].as_dictionary().unwrap();
        (p["port"].as_data().unwrap()[0], p["UsbConnector"].as_unsigned_integer().unwrap())
    };
    assert_eq!((port("HS01"), port("HS02"), port("SS01")), ((1, 3), (14, 255), (17, 3)));
}

#[test]
fn equal_controllers_are_matched_by_address() {
    let info = usb_map::generate(&[
        controller("7ae0", 20, &[(1, "usb2", 0)]),
        controller("7ae0", 21, &[(2, "usb2", 0)]),
    ])
    .unwrap();
    assert_eq!(info.controllers, 2);
    let entry = personality(&info, "0:21:0");
    assert!(!entry.contains_key("IOPCIPrimaryMatch"));
    assert_eq!(entry["IOPropertyMatch"].as_dictionary().unwrap()["pcidebug"].as_string(), Some("0:21:0"));
}

#[test]
fn refuses_unusable_selections() {
    let sixteen: Vec<_> = (1..=16).map(|n| (n, "usb2", 0)).collect();
    for bad in [
        controller("7ae0", 20, &[]),
        controller("7ae0", 20, &sixteen),
        controller("7ae0", 20, &[(1, "usb2", 0), (1, "usb2", 0)]),
        controller("7ae0", 20, &[(0, "usb2", 0)]),
        controller("7ae0", 20, &[(1, "usb2", 77)]),
        controller("xyz", 20, &[(1, "usb2", 0)]),
    ] {
        assert_eq!(usb_map::generate(&[bad]).unwrap_err().code, "USB_MAP_INVALID");
    }
}
