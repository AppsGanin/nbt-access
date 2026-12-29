//! Observe local OS changes. Receivers coalesce bursts before refreshing inventory.
use crate::changes::{self, Changes};
use std::{thread, time::Duration};
use tauri::Emitter;

pub fn start(app: tauri::AppHandle) {
    let (tx, rx) = changes::channel();
    crate::mount_watch::init(tx.clone());
    for (kind, watch) in [("volumes", volumes as fn(Changes)), ("adapters", network)] {
        let send = tx.clone();
        thread::spawn(move || {
            loop {
                watch(send.clone());
                // Keep a fallback refresh while retrying a failed subscription.
                if send.send(kind).is_err() {
                    break;
                }
                thread::sleep(Duration::from_secs(30));
            }
        });
    }
    thread::spawn(move || {
        while rx.wait() {
            thread::sleep(Duration::from_millis(250));
            if app.emit("inventory-dirty", rx.take()).is_err() {
                break;
            }
        }
    });
}

#[cfg(unix)]
fn network(tx: Changes) {
    use std::os::fd::{FromRawFd, OwnedFd};
    // A routing socket receives link and address notifications, never packet data.
    unsafe {
        #[cfg(target_os = "macos")]
        let domain = libc::AF_ROUTE;
        #[cfg(target_os = "linux")]
        let domain = libc::AF_NETLINK;
        let fd = libc::socket(domain, libc::SOCK_RAW, 0);
        if fd < 0 {
            return;
        }
        let _socket = OwnedFd::from_raw_fd(fd);
        #[cfg(target_os = "linux")]
        {
            let mut addr: libc::sockaddr_nl = std::mem::zeroed();
            addr.nl_family = libc::AF_NETLINK as _;
            addr.nl_groups = (libc::RTMGRP_LINK | libc::RTMGRP_IPV4_IFADDR) as _;
            if libc::bind(
                fd,
                (&addr as *const libc::sockaddr_nl).cast(),
                std::mem::size_of_val(&addr) as _,
            ) != 0
            {
                return;
            }
        }
        let mut buf = [0u8; 8192];
        while libc::recv(fd, buf.as_mut_ptr().cast(), buf.len(), 0) > 0 {
            #[cfg(target_os = "macos")]
            if !matches!(
                buf[3] as i32,
                libc::RTM_NEWADDR | libc::RTM_DELADDR | libc::RTM_IFINFO | libc::RTM_IFINFO2
            ) {
                continue;
            }
            if tx.send("adapters").is_err() {
                return;
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn volumes(tx: Changes) {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    let Ok(dir) = std::fs::File::open("/Volumes") else {
        return;
    };
    unsafe {
        let fd = libc::kqueue();
        if fd < 0 {
            return;
        }
        let _queue = OwnedFd::from_raw_fd(fd);
        let mut change: libc::kevent = std::mem::zeroed();
        change.ident = dir.as_raw_fd() as _;
        change.filter = libc::EVFILT_VNODE;
        change.flags = libc::EV_ADD | libc::EV_CLEAR;
        change.fflags = libc::NOTE_WRITE | libc::NOTE_RENAME | libc::NOTE_DELETE;
        let mut event = change;
        loop {
            if libc::kevent(fd, &change, 1, &mut event, 1, std::ptr::null()) != 1
                || event.flags & libc::EV_ERROR != 0
            {
                return;
            }
            if tx.send("volumes").is_err() {
                return;
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn volumes(tx: Changes) {
    use std::os::fd::AsRawFd;
    let Ok(file) = std::fs::File::open("/proc/self/mountinfo") else {
        return;
    };
    let mut fd = libc::pollfd {
        fd: file.as_raw_fd(),
        events: libc::POLLPRI,
        revents: 0,
    };
    while unsafe { libc::poll(&mut fd, 1, -1) } > 0 && fd.revents & libc::POLLPRI != 0 {
        if tx.send("volumes").is_err() {
            return;
        }
    }
}

#[cfg(windows)]
fn network(tx: Changes) {
    use windows_sys::Win32::NetworkManagement::IpHelper::NotifyAddrChange;
    while unsafe { NotifyAddrChange(std::ptr::null_mut(), std::ptr::null_mut()) } == 0 {
        if tx.send("adapters").is_err() {
            return;
        }
    }
}

#[cfg(windows)]
fn volumes(tx: Changes) {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
    // A hidden top-level window receives broadcast device and power messages.
    static EVENTS: std::sync::OnceLock<Changes> = std::sync::OnceLock::new();
    unsafe extern "system" fn handle(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
        if let Some(tx) = EVENTS.get() {
            if msg == WM_DEVICECHANGE && matches!(w, 7 | 0x8000 | 0x8004) {
                let _ = tx.send(if w == 7 { "all" } else { "volumes" });
            }
            if msg == WM_POWERBROADCAST && w == 18 {
                let _ = tx.send("wake");
            }
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
    let _ = EVENTS.set(tx);
    unsafe {
        let class_name: Vec<u16> = "NbtInventoryListener".encode_utf16().chain([0]).collect();
        let name = class_name.as_ptr();
        let class = WNDCLASSW {
            lpfnWndProc: Some(handle),
            lpszClassName: name,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0
            && windows_sys::Win32::Foundation::GetLastError()
                != windows_sys::Win32::Foundation::ERROR_CLASS_ALREADY_EXISTS
        {
            return;
        }
        if CreateWindowExW(
            0,
            name,
            name,
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        )
        .is_null()
        {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}
#[cfg(unix)]
pub fn inactive() -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();
    let mut first = std::ptr::null_mut();
    // getifaddrs may keep a link-local IPv4 address after the cable is removed.
    unsafe {
        if libc::getifaddrs(&mut first) != 0 {
            return names;
        }
        let mut current = first;
        while let Some(entry) = current.as_ref() {
            let flags = entry.ifa_flags as i32;
            let required = libc::IFF_UP | libc::IFF_RUNNING;
            if !entry.ifa_name.is_null() && flags & required != required {
                names.insert(
                    std::ffi::CStr::from_ptr(entry.ifa_name)
                        .to_string_lossy()
                        .into_owned(),
                );
            }
            current = entry.ifa_next;
        }
        libc::freeifaddrs(first);
    }
    names
}
