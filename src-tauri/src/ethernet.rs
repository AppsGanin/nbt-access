//! Local link state only. An Ethernet link does not identify a vehicle.
use crate::contracts::{Adapter, Link};
use std::collections::HashMap;
type Ports = HashMap<String, bool>;

pub fn inventory(adapters: Vec<Adapter>) -> (Vec<Adapter>, Link) {
    classify(adapters, ports())
}
fn classify(mut adapters: Vec<Adapter>, ports: Option<Ports>) -> (Vec<Adapter>, Link) {
    let mut addressed = false;
    let mut candidates = 0;
    for adapter in &mut adapters {
        let active = ports.as_ref().and_then(|p| p.get(&adapter.name)) == Some(&true);
        addressed |= active;
        adapter.local &= active;
        candidates += usize::from(adapter.local);
    }
    let link = match ports {
        None => Link::Unknown,
        Some(p) if p.is_empty() => Link::Absent,
        Some(p) if !p.values().any(|up| *up) => Link::Disconnected,
        _ if !addressed => Link::Waiting,
        _ if candidates == 0 => Link::Addressed,
        _ if candidates == 1 => Link::Local,
        _ => {
            for a in &mut adapters {
                a.local = false;
            }
            Link::Ambiguous
        }
    };
    (adapters, link)
}

#[cfg(target_os = "macos")]
fn ports() -> Option<Ports> {
    use crate::probe::Probe;
    use core_foundation_sys::{
        array::{CFArrayGetCount, CFArrayGetValueAtIndex, CFArrayRef},
        base::{CFEqual, CFRelease, CFTypeRef},
        string::{kCFStringEncodingUTF8, CFStringGetCString, CFStringRef},
    };
    use std::ffi::CStr;
    #[link(name = "SystemConfiguration", kind = "framework")]
    extern "C" {
        fn SCNetworkInterfaceCopyAll() -> CFArrayRef;
        fn SCNetworkInterfaceGetInterfaceType(interface: CFTypeRef) -> CFStringRef;
        fn SCNetworkInterfaceGetBSDName(interface: CFTypeRef) -> CFStringRef;
        static kSCNetworkInterfaceTypeEthernet: CFStringRef;
    }
    let mut names = Vec::new();
    // The array owns the interfaces and their strings. Copy names before releasing it.
    unsafe {
        let all = SCNetworkInterfaceCopyAll();
        if all.is_null() {
            return None;
        }
        for i in 0..CFArrayGetCount(all) {
            let item = CFArrayGetValueAtIndex(all, i);
            let kind = SCNetworkInterfaceGetInterfaceType(item);
            if kind.is_null() || CFEqual(kind.cast(), kSCNetworkInterfaceTypeEthernet.cast()) == 0 {
                continue;
            }
            let name = SCNetworkInterfaceGetBSDName(item);
            let mut bytes = [0; 64];
            if !name.is_null()
                && CFStringGetCString(
                    name,
                    bytes.as_mut_ptr(),
                    bytes.len() as _,
                    kCFStringEncodingUTF8,
                ) != 0
            {
                names.push(
                    CStr::from_ptr(bytes.as_ptr())
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
        CFRelease(all.cast());
    }
    if names.is_empty() {
        return Some(Ports::new());
    }
    let media = std::process::Command::new("/sbin/ifconfig")
        .arg("-a")
        .env("LC_ALL", "C")
        .probe()
        .ok()?;
    if !media.status.success() {
        return None;
    }
    link_states(&names, std::str::from_utf8(&media.stdout).ok()?)
}
#[cfg(any(test, target_os = "macos"))]
fn link_states(names: &[String], text: &str) -> Option<Ports> {
    let mut ports = Ports::new();
    let mut current = "";
    for line in text.lines() {
        if !line.starts_with(char::is_whitespace) {
            current = line.split(':').next()?;
        }
        if let Some(state) = line.trim().strip_prefix("status: ") {
            if names.iter().any(|name| name == current) {
                ports.insert(current.to_owned(), state == "active");
            }
        }
    }
    (!ports.is_empty()).then_some(ports)
}

#[cfg(target_os = "linux")]
fn ports() -> Option<Ports> {
    use std::fs;
    let mut ports = Ports::new();
    for item in fs::read_dir("/sys/class/net").ok()?.flatten() {
        let path = item.path();
        if !path.join("device").exists()
            || path.join("wireless").exists()
            || path.join("phy80211").exists()
            || fs::read_to_string(path.join("type")).ok()?.trim() != "1"
        {
            continue;
        }
        let up = fs::read_to_string(path.join("carrier")).is_ok_and(|s| s.trim() == "1");
        ports.insert(item.file_name().to_string_lossy().into_owned(), up);
    }
    Some(ports)
}

#[cfg(windows)]
fn ports() -> Option<Ports> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2};
    let mut table = std::ptr::null_mut();
    let mut ports = Ports::new();
    // GetIfTable2 owns a variable length array until FreeMibTable.
    unsafe {
        if GetIfTable2(&mut table) != 0 || table.is_null() {
            return None;
        }
        for row in std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize)
        {
            if row.Type != 6 || row.InterfaceAndOperStatusFlags._bitfield & 1 == 0 {
                continue;
            }
            let len = row
                .Alias
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(row.Alias.len());
            ports.insert(
                String::from_utf16_lossy(&row.Alias[..len]),
                row.OperStatus == 1 && row.MediaConnectState == 1,
            );
        }
        FreeMibTable(table.cast());
    }
    Some(ports)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn adapter(name: &str) -> Adapter {
        Adapter {
            name: name.into(),
            address: "169.254.2.3/16".into(),
            local: true,
        }
    }
    #[test]
    fn wired_only() {
        let p = Ports::from([("en3".into(), true)]);
        let (list, state) = classify(vec![adapter("en0"), adapter("en3")], Some(p));
        assert!(!list[0].local && list[1].local && state == Link::Local);
    }
    #[test]
    fn no_guess_on_failure_or_ambiguity() {
        let (list, state) = classify(vec![adapter("en0")], None);
        assert!(!list[0].local && state == Link::Unknown);
        let (list, state) = classify(
            vec![adapter("a"), adapter("b")],
            Some(Ports::from([("a".into(), true), ("b".into(), true)])),
        );
        assert!(state == Link::Ambiguous && list.iter().all(|a| !a.local));
    }
    #[test]
    fn distinguishes_cable_and_address() {
        for (up, expected) in [(false, Link::Disconnected), (true, Link::Waiting)] {
            assert!(classify(vec![], Some(Ports::from([("eth0".into(), up)]))).1 == expected);
        }
    }
    #[test]
    fn mac_port_types() {
        let ports = link_states(
            &["en7".into()],
            "en0: flags\n  status: active\nen7: flags\n  status: inactive",
        )
        .unwrap();
        assert_eq!(ports.get("en7"), Some(&false));
        assert!(!ports.contains_key("en0"));
    }
}
