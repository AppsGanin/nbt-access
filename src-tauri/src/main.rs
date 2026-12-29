#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod eject;
mod i18n;
mod nbt;
mod nbt_ssh;
mod patch;
mod probe;
mod storage;
mod volume;
use serde::Serialize;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use sysinfo::{Disks, Networks, System};
use tauri::Emitter;

static WRITING_DISK: AtomicBool = AtomicBool::new(false);
struct DiskWriteGuard;
impl Drop for DiskWriteGuard {
    fn drop(&mut self) {
        WRITING_DISK.store(false, Ordering::SeqCst);
    }
}

mod changes;
mod contracts;
mod ethernet;
mod events;
mod mount_watch;
mod permissions;
use contracts::{Access, Adapter, DeviceError, InventoryDelta, Snapshot, Volume};

fn adapter(name: &str, addr: IpAddr, prefix: u8) -> Option<Adapter> {
    let IpAddr::V4(ip) = addr else { return None };
    if ip.is_loopback() || ip.is_unspecified() {
        return None;
    }
    Some(Adapter {
        name: name.to_string(),
        address: format!("{ip}/{prefix}"),
        local: ip.is_link_local(),
    })
}

fn inspect_volumes() -> Vec<Volume> {
    let disks = Disks::new_with_refreshed_list();
    let mut volumes: Vec<_> = disks
        .list()
        .iter()
        .filter(|d| d.is_removable() && !volume::is_disk_image(d.mount_point()))
        .map(|d| {
            probe::take_issue();
            let path = d.mount_point();
            #[cfg(target_os = "windows")]
            let (target, details) = if let Some((target, style)) = storage::inventory(path) {
                (
                    Some(target),
                    volume::Details {
                        scheme: volume::scheme(&style),
                        filesystem: None,
                    },
                )
            } else {
                (None, volume::details(path).unwrap_or_default())
            };
            #[cfg(not(target_os = "windows"))]
            let (target, details) = (
                (!d.is_read_only())
                    .then(|| storage::identify(path))
                    .flatten(),
                volume::details(path).unwrap_or_default(),
            );
            use contracts::VolumeIssue;
            let failure = probe::take_issue();
            let issue = if d.is_read_only() {
                Some(VolumeIssue::ReadOnly)
            } else if target.is_some() {
                None
            } else if let Some(reason) = failure {
                Some(reason)
            } else if d.total_space() > 32 * 1024 * 1024 * 1024 {
                Some(VolumeIssue::Size)
            } else {
                Some(VolumeIssue::Unsupported)
            };
            Volume {
                issue,
                name: d.name().to_string_lossy().into_owned(),
                path: d.mount_point().display().to_string(),
                fs: details
                    .filesystem
                    .unwrap_or_else(|| d.file_system().to_string_lossy().into_owned()),
                scheme: details.scheme,
                read_only: d.is_read_only(),
                capacity: d.total_space(),
                free: d.available_space(),
                target: if d.is_read_only() { None } else { target },
                patch_ready: !d.is_read_only() && patch::is_ready(d.mount_point()),
            }
        })
        .collect();
    volumes.sort_by(|a, b| a.path.cmp(&b.path));
    volumes
}
fn inspect() -> Snapshot {
    let volumes = inspect_volumes();
    let (adapters, link) = ethernet::inventory(interfaces());
    Snapshot {
        link,
        os: System::long_os_version().unwrap_or_else(|| std::env::consts::OS.into()),
        volumes,
        adapters,
    }
}

fn interfaces() -> Vec<Adapter> {
    let networks = Networks::new_with_refreshed_list();
    let available = networks.iter();
    #[cfg(unix)]
    let down = events::inactive();
    #[cfg(unix)]
    let available = available.filter(|(name, _)| !down.contains(name.as_str()));
    let mut adapters: Vec<_> = available
        .flat_map(|(name, net)| {
            net.ip_networks()
                .iter()
                .filter_map(move |ip| adapter(name, ip.addr, ip.prefix))
        })
        .collect();
    adapters.sort_by_key(|a| (!a.local, a.name.clone(), a.address.clone()));

    adapters
}

static OPERATION: std::sync::Mutex<()> = std::sync::Mutex::new(());
async fn run_device<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, DeviceError> + Send + 'static,
) -> Result<T, DeviceError> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = OPERATION.try_lock().map_err(|_| DeviceError::Busy)?;
        work()
    })
    .await
    .map_err(|_| DeviceError::Unavailable)?
}
async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = OPERATION.try_lock().map_err(|_| {
            i18n::tr(
                "Другая операция уже выполняется",
                "Another operation is already running",
            )
        })?;
        work()
    })
    .await
    .map_err(|_| {
        i18n::tr(
            "Не удалось завершить операцию",
            "The operation could not be completed",
        )
    })?
}

#[tauri::command]
fn set_language(language: String) {
    i18n::set_language(&language);
}

fn open_external(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg(url).status();
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .status();
    #[cfg(target_os = "linux")]
    let status = std::process::Command::new("xdg-open").arg(url).status();
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err(i18n::tr(
            "Не удалось открыть GitHub",
            "Could not open GitHub",
        )),
        Err(error) => Err(i18n::tr(
            &format!("Не удалось открыть GitHub: {error}"),
            &format!("Could not open GitHub: {error}"),
        )),
    }
}

#[tauri::command]
fn open_github() -> Result<(), String> {
    open_external("https://github.com/AppsGanin/nbt-access")
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://github.com/")
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(i18n::tr("Недопустимая ссылка", "Invalid link"));
    }
    open_external(&url)
}

#[tauri::command]
async fn format_volume(
    path: String,
    target: storage::Target,
) -> Result<Option<String>, DeviceError> {
    run_device(move || {
        // run serializes device operations, including entry into this guard.
        mount_watch::release(&path);
        WRITING_DISK.store(true, Ordering::SeqCst);
        let _guard = DiskWriteGuard;
        storage::format(&path, target).map_err(DeviceError::FormatFailed)
    })
    .await
}

#[tauri::command]
async fn nbt_reboot(
    app: tauri::AppHandle,
    name: String,
    address: String,
    hint: Option<String>,
) -> Result<nbt::RebootResult, String> {
    run(move || {
        let mut progress = |stage: &str, detail: Option<&str>| {
            let _ = app.emit(
                "nbt-progress",
                ProgressEvent {
                    operation: "nbt_reboot",
                    stage: stage.to_string(),
                    detail: detail.map(str::to_string),
                },
            );
        };
        nbt::reboot(&name, &address, hint.as_deref(), &mut progress)
    })
    .await
}

#[derive(Clone, Serialize)]
struct ProgressEvent {
    operation: &'static str,
    stage: String,
    detail: Option<String>,
}

#[tauri::command]
async fn nbt_persist(
    app: tauri::AppHandle,
    name: String,
    address: String,
    ip: String,
    port: u16,
) -> Result<nbt::PersistResult, String> {
    run(move || {
        let mut progress = |stage: &str, detail: Option<&str>| {
            let _ = app.emit(
                "nbt-progress",
                ProgressEvent {
                    operation: "nbt_persist",
                    stage: stage.to_string(),
                    detail: detail.map(str::to_string),
                },
            );
        };
        nbt::persist_ssh(&name, &address, &ip, port, &mut progress)
    })
    .await
}

#[tauri::command]
async fn nbt_verify(
    app: tauri::AppHandle,
    name: String,
    address: String,
    ip: String,
    port: u16,
) -> Result<String, String> {
    run(move || {
        let mut progress = |stage: &str, detail: Option<&str>| {
            let _ = app.emit(
                "nbt-progress",
                ProgressEvent {
                    operation: "nbt_verify",
                    stage: stage.to_string(),
                    detail: detail.map(str::to_string),
                },
            );
        };
        nbt::verify_ssh(&name, &address, &ip, port, &mut progress)
    })
    .await
}

#[tauri::command]
async fn nbt_scan(
    name: String,
    address: String,
    hint: Option<String>,
) -> Result<Option<nbt::Endpoint>, String> {
    run(move || nbt::scan_ssh(&name, &address, hint.as_deref())).await
}

#[tauri::command]
async fn nbt_connect_ip(
    name: String,
    address: String,
    ip: String,
) -> Result<nbt::Endpoint, String> {
    run(move || nbt::connect_ip(&name, &address, &ip)).await
}

#[tauri::command]
fn warmup_local_network(name: String, address: String) -> Result<(), String> {
    nbt::warmup_local_network(&name, &address)
}

#[tauri::command]
async fn nbt_gateway(name: String, address: String) -> Result<nbt::Gateway, String> {
    run(move || nbt::check_gateway(&name, &address)).await
}

#[tauri::command]
async fn nbt_read_debug(
    name: String,
    address: String,
    ip: String,
    port: u16,
) -> Result<u32, String> {
    run(move || {
        let mut noop = |_: &str, _: Option<&str>| {};
        nbt::read_debug(&name, &address, &ip, port, &mut noop)
    })
    .await
}

#[tauri::command]
async fn nbt_disable_debug(
    name: String,
    address: String,
    ip: String,
    port: u16,
) -> Result<String, String> {
    run(move || {
        let mut noop = |_: &str, _: Option<&str>| {};
        nbt::disable_debug(&name, &address, &ip, port, &mut noop)
    })
    .await
}

#[tauri::command]
async fn nbt_unpin(
    app: tauri::AppHandle,
    name: String,
    address: String,
    ip: String,
    port: u16,
) -> Result<String, String> {
    run(move || {
        let mut progress = |stage: &str, detail: Option<&str>| {
            let _ = app.emit(
                "nbt-progress",
                ProgressEvent {
                    operation: "nbt_unpin",
                    stage: stage.to_string(),
                    detail: detail.map(str::to_string),
                },
            );
        };
        nbt::unpin_ssh(&name, &address, &ip, port, &mut progress)
    })
    .await
}

#[tauri::command]
async fn eject_volume(path: String, target: storage::Target) -> Result<String, DeviceError> {
    // Timing out the caller must not kill the OS utility. The blocking task
    // retains OPERATION until the OS has actually finished.
    tokio::time::timeout(
        std::time::Duration::from_secs(60),
        run_device(move || {
            mount_watch::release(&path);
            eject::volume(&path, &target)
        }),
    )
    .await
    .map_err(|_| DeviceError::Timeout)?
}

#[tauri::command]
fn nbt_cancel() {
    nbt::cancel();
}

#[tauri::command]
async fn snapshot(
    revision: Option<String>,
    scope: Option<String>,
) -> Result<InventoryDelta, DeviceError> {
    static LAST: std::sync::Mutex<Option<(u64, Snapshot)>> = std::sync::Mutex::new(None);
    tokio::time::timeout(
        std::time::Duration::from_secs(15),
        run_device(move || {
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            let current = last
                .as_mut()
                .filter(|(id, _)| Some(id.to_string()) == revision);
            if let Some((id, data)) = current {
                let mut delta = InventoryDelta::empty(*id);
                match scope.as_deref() {
                    Some("adapters") => {
                        let (adapters, link) =
                            probe::inventory(|| ethernet::inventory(interfaces()));
                        if data.link != link {
                            delta.link = Some(link.clone());
                            data.link = link;
                        }
                        if data.adapters != adapters {
                            delta.adapters = Some(adapters.clone());
                            data.adapters = adapters;
                        }
                    }
                    Some("volumes") => {
                        let volumes = probe::inventory(inspect_volumes);
                        mount_watch::sync(&volumes);
                        if data.volumes != volumes {
                            delta.volumes = Some(volumes.clone());
                            data.volumes = volumes;
                        }
                    }
                    _ => {
                        let next = probe::inventory(inspect);
                        mount_watch::sync(&next.volumes);
                        delta = InventoryDelta::between(Some(data), &next, *id);
                        *data = next;
                    }
                }
                if delta.changed() {
                    *id = id.wrapping_add(1);
                    delta.revision = id.to_string();
                }
                return Ok(delta);
            }
            let next = probe::inventory(inspect);
            mount_watch::sync(&next.volumes);
            let id = last.as_ref().map_or(1, |(id, _)| id.wrapping_add(1));
            let delta = InventoryDelta::between(None, &next, id);
            *last = Some((id, next));
            Ok(delta)
        }),
    )
    .await
    .map_err(|_| DeviceError::InventoryTimeout)?
}

#[tauri::command]
async fn device_access(
    path: String,
    target: storage::Target,
    erase: bool,
) -> Result<Access, DeviceError> {
    run_device(move || permissions::check(&path, &target, erase)).await
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            events::start(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if WRITING_DISK.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.emit("usb-close-blocked", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            device_access,
            set_language,
            open_github,
            open_url,
            format_volume,
            nbt_reboot,
            nbt_persist,
            nbt_verify,
            nbt_scan,
            nbt_connect_ip,
            warmup_local_network,
            nbt_cancel,
            nbt_gateway,
            nbt_read_debug,
            nbt_disable_debug,
            nbt_unpin,
            eject_volume
        ])
        .run(tauri::generate_context!())
        .expect("Не удалось открыть NBT Access / Could not open NBT Access");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excludes_non_interfaces() {
        for ip in ["127.0.0.1", "0.0.0.0", "::1"] {
            assert!(adapter("test", ip.parse().unwrap(), 8).is_none());
        }
    }
    #[test]
    fn classifies_addresses() {
        for (ip, local) in [("169.254.5.8", true), ("192.168.0.4", false)] {
            let item = adapter("eth", ip.parse().unwrap(), 16).unwrap();
            assert_eq!(item.local, local);
            assert_eq!(item.address, format!("{ip}/16"));
        }
    }
    #[test]
    fn reads_host() {
        assert!(!inspect().os.is_empty())
    }
}
