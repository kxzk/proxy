use std::collections::HashSet;
use std::thread;
use std::time::Duration;

use hidapi::{DeviceInfo, HidApi, HidDevice, HidResult};

const CONTROLLER_VENDOR_ID: u16 = 0x2dc8;
const CONTROLLER_PRODUCT_IDS: [u16; 2] = [0x301d, 0x310a];
const MAX_HID_REPORT_LENGTH: usize = 128;
const POLL_INTERVAL: Duration = Duration::from_millis(1);

struct OpenControllerInterface {
    path: String,
    device: HidDevice,
    last_report: Option<Vec<u8>>,
}

fn main() -> HidResult<()> {
    let hid_api: HidApi = HidApi::new()?;
    let matching_interfaces: Vec<DeviceInfo> = hid_api
        .device_list()
        .filter(is_target_controller)
        .cloned()
        .collect();

    if matching_interfaces.is_empty() {
        eprintln!("8BitDo Ultimate 2C Wired Controller is not connected");
        std::process::exit(1);
    }

    for device_info in &matching_interfaces {
        println!(
            "interface path={:?} usage_page=0x{:04x} usage=0x{:04x} interface_number={}",
            device_info.path(),
            device_info.usage_page(),
            device_info.usage(),
            device_info.interface_number()
        );
    }

    println!("Listening for reports. Press controller buttons; press Control-C to stop.");

    let mut opened_paths: HashSet<String> = HashSet::new();
    let mut open_interfaces: Vec<OpenControllerInterface> = Vec::new();
    for device_info in &matching_interfaces {
        let path: String = device_info.path().to_string_lossy().into_owned();
        if !opened_paths.insert(path.clone()) {
            continue;
        }

        match device_info.open_device(&hid_api) {
            Ok(device) => {
                device.set_blocking_mode(false)?;
                open_interfaces.push(OpenControllerInterface {
                    path,
                    device,
                    last_report: None,
                });
            }
            Err(error) => eprintln!("cannot open {:?}: {error}", device_info.path()),
        }
    }

    loop {
        for interface in &mut open_interfaces {
            read_available_reports(interface)?;
        }

        thread::sleep(POLL_INTERVAL);
    }
}

fn is_target_controller(device_info: &&DeviceInfo) -> bool {
    device_info.vendor_id() == CONTROLLER_VENDOR_ID
        && CONTROLLER_PRODUCT_IDS.contains(&device_info.product_id())
}

fn read_available_reports(interface: &mut OpenControllerInterface) -> HidResult<()> {
    let mut report: [u8; MAX_HID_REPORT_LENGTH] = [0; MAX_HID_REPORT_LENGTH];

    loop {
        let bytes_read: usize = interface.device.read(&mut report)?;
        if bytes_read == 0 {
            return Ok(());
        }

        let current_report: Vec<u8> = report[..bytes_read].to_vec();
        if interface.last_report.as_ref() == Some(&current_report) {
            continue;
        }

        let report_hex: String = current_report
            .iter()
            .map(|byte: &u8| format!("{byte:02x}"))
            .collect::<Vec<String>>()
            .join(" ");
        println!("{}: {report_hex}", interface.path);
        interface.last_report = Some(current_report);
    }
}
