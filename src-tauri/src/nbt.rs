use crate::i18n::tr;
use crate::nbt_ssh;
use serde::Serialize;
use socket2::{Domain, Protocol, Socket, Type};
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const IDENT_PORT: u16 = 6811;
const HSFZ_PORT: u16 = 6801;
const LINK_LOCAL_BROADCAST: Ipv4Addr = Ipv4Addr::new(169, 254, 255, 255);
const RESET_PAYLOAD: [u8; 4] = [0xF4, 0x63, 0x11, 0x01];
static CANCEL_REQUESTED: AtomicBool = AtomicBool::new(false);

pub fn cancel() {
    CANCEL_REQUESTED.store(true, Ordering::SeqCst);
}

fn reset_cancel() {
    CANCEL_REQUESTED.store(false, Ordering::SeqCst);
}

fn is_cancelled() -> bool {
    CANCEL_REQUESTED.load(Ordering::SeqCst)
}

fn cancelled_error() -> String {
    tr("Поиск NBT отменён.", "NBT search cancelled.")
}

fn with_local_network_hint(message: String) -> String {
    #[cfg(target_os = "macos")]
    {
        format!(
            "{message} {}",
            tr(
                "Если macOS запросил доступ к локальной сети, разрешите его: Системные настройки → Конфиденциальность и безопасность → Локальная сеть → NBT Access.",
                "If macOS asked for local network access, allow it in System Settings → Privacy & Security → Local Network → NBT Access.",
            )
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        message
    }
}

fn pause(duration: Duration) -> Result<(), String> {
    let deadline = Instant::now() + duration;
    loop {
        if is_cancelled() {
            return Err(cancelled_error());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(());
        }
        thread::sleep(remaining.min(Duration::from_millis(100)));
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Endpoint {
    pub ip: String,
    pub port: u16,
    pub banner: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Gateway {
    pub ip: String,
    pub mac: String,
    pub vin: String,
}

#[derive(Debug, Serialize)]
pub struct RebootResult {
    pub nbt: Endpoint,
    pub gateway: Gateway,
    pub detail: String,
}

#[derive(Debug, Serialize)]
pub struct PersistResult {
    pub nbt: Endpoint,
    pub detail: String,
}

fn adapter_for(name: &str, address: &str) -> Result<(String, Ipv4Addr), String> {
    let adapter = crate::interfaces()
        .into_iter()
        .find(|item| item.name == name && item.address == address)
        .ok_or_else(|| {
            tr(
                "Адрес изменился. Обновите список.",
                "The address changed. Refresh the list.",
            )
        })?;
    if !adapter.local {
        return Err(tr(
            "Для подключения к NBT нужен интерфейс с адресом Link-local (169.254.x.x).",
            "An interface with a Link-local address (169.254.x.x) is required to connect to the NBT.",
        ));
    }
    let ip = address
        .split_once('/')
        .and_then(|(ip, _)| ip.parse::<Ipv4Addr>().ok())
        .ok_or_else(|| {
            tr(
                "Не удалось разобрать IPv4-адрес интерфейса.",
                "Could not parse the interface IPv4 address.",
            )
        })?;
    Ok((adapter.name, ip))
}

fn connect_tcp(
    local_ip: Ipv4Addr,
    host: Ipv4Addr,
    port: u16,
    timeout: Duration,
) -> Result<TcpStream, String> {
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP)).map_err(|e| {
        tr(
            &format!("Не удалось создать TCP-сокет: {e}"),
            &format!("Could not create a TCP socket: {e}"),
        )
    })?;
    let bind_address: SocketAddr = SocketAddrV4::new(local_ip, 0).into();
    socket.bind(&bind_address.into()).map_err(|e| {
        tr(
            &format!("Не удалось привязать сокет к {local_ip}: {e}"),
            &format!("Could not bind the socket to {local_ip}: {e}"),
        )
    })?;
    let address: SocketAddr = SocketAddrV4::new(host, port).into();
    socket
        .connect_timeout(&address.into(), timeout)
        .map_err(|e| {
            with_local_network_hint(tr(
                &format!("Не удалось подключиться к {host}:{port}: {e}"),
                &format!("Could not connect to {host}:{port}: {e}"),
            ))
        })?;
    Ok(socket.into())
}

fn is_timeout(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

pub fn parse_gateway_ident(data: &[u8]) -> Option<(String, String)> {
    if data.len() < 7 {
        return None;
    }
    let text = std::str::from_utf8(&data[6..]).ok()?;
    let mac = text
        .split_once("BMWMAC")
        .and_then(|(_, rest)| rest.get(..12))
        .filter(|value| value.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or("");
    let vin = text
        .split_once("BMWVIN")
        .and_then(|(_, rest)| rest.get(..17))
        .filter(|value| value.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or("");
    if mac.is_empty() && vin.is_empty() {
        None
    } else {
        Some((mac.to_string(), vin.to_string()))
    }
}

pub fn warmup_local_network(name: &str, address: &str) -> Result<(), String> {
    let (_interface, local_ip) = adapter_for(name, address)?;
    let socket = UdpSocket::bind(SocketAddrV4::new(local_ip, 0)).map_err(|e| {
        tr(
            &format!("Не удалось открыть UDP-сокет на {local_ip}: {e}"),
            &format!("Could not open a UDP socket on {local_ip}: {e}"),
        )
    })?;
    socket.set_broadcast(true).map_err(|e| {
        tr(
            &format!("Не удалось разрешить broadcast: {e}"),
            &format!("Could not enable broadcast: {e}"),
        )
    })?;
    // Любое локальное сетевое обращение запускает системный запрос macOS.
    let request = [0u8, 0, 0, 0, 0, 0x11];
    socket
        .send_to(
            &request,
            SocketAddrV4::new(LINK_LOCAL_BROADCAST, IDENT_PORT),
        )
        .map_err(|e| {
            tr(
                &format!("Не удалось запросить доступ к локальной сети: {e}"),
                &format!("Could not request local network access: {e}"),
            )
        })?;
    Ok(())
}

pub fn discover_gateway(local_ip: Ipv4Addr) -> Result<Gateway, String> {
    let socket = UdpSocket::bind(SocketAddrV4::new(local_ip, 0)).map_err(|e| {
        tr(
            &format!("Не удалось открыть UDP-сокет на {local_ip}: {e}"),
            &format!("Could not open a UDP socket on {local_ip}: {e}"),
        )
    })?;
    socket.set_broadcast(true).map_err(|e| {
        tr(
            &format!("Не удалось разрешить broadcast: {e}"),
            &format!("Could not enable broadcast: {e}"),
        )
    })?;
    // u32(0) + u16(0x0011): HSFZ identification request.
    let request = [0u8, 0, 0, 0, 0, 0x11];
    socket
        .send_to(
            &request,
            SocketAddrV4::new(LINK_LOCAL_BROADCAST, IDENT_PORT),
        )
        .map_err(|e| {
            with_local_network_hint(tr(
                &format!("Не удалось отправить запрос шлюзу: {e}"),
                &format!("Could not send the request to the gateway: {e}"),
            ))
        })?;

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut buffer = [0u8; 1024];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        socket
            .set_read_timeout(Some(remaining.min(Duration::from_millis(500))))
            .map_err(|e| {
                tr(
                    &format!("Ошибка UDP-сокета: {e}"),
                    &format!("UDP socket error: {e}"),
                )
            })?;
        match socket.recv_from(&mut buffer) {
            Ok((size, address)) => {
                if address.ip() == IpAddr::V4(local_ip) {
                    continue;
                }
                let IpAddr::V4(gateway_ip) = address.ip() else {
                    continue;
                };
                if let Some((mac, vin)) = parse_gateway_ident(&buffer[..size]) {
                    return Ok(Gateway {
                        ip: gateway_ip.to_string(),
                        mac,
                        vin,
                    });
                }
            }
            Err(error) if is_timeout(&error) => continue,
            Err(error) => {
                return Err(tr(
                    &format!("Не удалось принять ответ шлюза: {error}"),
                    &format!("Could not receive the gateway reply: {error}"),
                ))
            }
        }
    }
    Err(with_local_network_hint(tr(
        "Шлюз BMW не ответил. Проверьте ENET-кабель, зажигание и что у адаптера адрес 169.254.x.x.",
        "The BMW gateway did not respond. Check the ENET cable, ignition, and that the adapter has a 169.254.x.x address.",
    )))
}

fn reset_frame() -> [u8; 10] {
    let mut frame = [0u8; 10];
    frame[..4].copy_from_slice(&(RESET_PAYLOAD.len() as u32).to_be_bytes());
    frame[4..6].copy_from_slice(&1u16.to_be_bytes());
    frame[6..].copy_from_slice(&RESET_PAYLOAD);
    frame
}

fn send_nbt_reset_to(local_ip: Ipv4Addr, gateway_ip: Ipv4Addr, port: u16) -> Result<(), String> {
    let mut stream = connect_tcp(local_ip, gateway_ip, port, Duration::from_secs(5))?;
    stream.write_all(&reset_frame()).map_err(|e| {
        tr(
            &format!("Не удалось отправить команду перезагрузки: {e}"),
            &format!("Could not send the reboot command: {e}"),
        )
    })?;
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        stream.set_read_timeout(Some(remaining)).map_err(|e| {
            tr(
                &format!("Ошибка TCP-сокета: {e}"),
                &format!("TCP socket error: {e}"),
            )
        })?;

        let mut header = [0u8; 6];
        if let Err(error) = stream.read_exact(&mut header) {
            if is_timeout(&error) {
                break;
            }
            return Err(tr(
                &format!("Шлюз закрыл соединение: {error}"),
                &format!("The gateway closed the connection: {error}"),
            ));
        }
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let control = u16::from_be_bytes([header[4], header[5]]);
        if length > 65_535 {
            return Err(tr(
                "Шлюз вернул слишком длинный ответ.",
                "The gateway returned a reply that is too long.",
            ));
        }
        let mut body = vec![0u8; length];
        if let Err(error) = stream.read_exact(&mut body) {
            if is_timeout(&error) {
                break;
            }
            return Err(tr(
                &format!("Шлюз закрыл соединение: {error}"),
                &format!("The gateway closed the connection: {error}"),
            ));
        }
        if control == 0x0002 {
            continue;
        }
        let uds = body.get(2..).unwrap_or(&[]);
        if uds.starts_with(&[0x51, 0x01]) {
            return Ok(());
        }
        if uds.starts_with(&[0x7F, 0x11, 0x78]) {
            continue;
        }
        if uds.len() >= 3 && uds[0] == 0x7F && uds[1] == 0x11 {
            return Err(tr(
                &format!(
                    "Голова отказалась перезагружаться (UDS NRC 0x{:02X}).",
                    uds[2]
                ),
                &format!(
                    "The head unit refused to reboot (UDS NRC 0x{:02X}).",
                    uds[2]
                ),
            ));
        }
    }
    Err(tr(
        "Шлюз не подтвердил перезагрузку головы. Проверьте зажигание и связь с NBT.",
        "The gateway did not confirm the head unit reboot. Check the ignition and the NBT connection.",
    ))
}

fn send_nbt_reset(local_ip: Ipv4Addr, gateway_ip: Ipv4Addr) -> Result<(), String> {
    send_nbt_reset_to(local_ip, gateway_ip, HSFZ_PORT)
}

#[allow(dead_code)]
pub fn parse_macos_arp(text: &str) -> Vec<Ipv4Addr> {
    text.lines()
        .filter_map(|line| {
            let start = line.find('(')?;
            let end = line[start + 1..].find(')')?;
            line[start + 1..start + 1 + end].parse::<Ipv4Addr>().ok()
        })
        .filter(|ip| ip.is_link_local())
        .collect()
}

#[allow(dead_code)]
pub fn parse_linux_neigh(text: &str) -> Vec<Ipv4Addr> {
    text.lines()
        .filter(|line| line.contains("lladdr"))
        .filter_map(|line| line.split_whitespace().next()?.parse::<Ipv4Addr>().ok())
        .filter(|ip| ip.is_link_local())
        .collect()
}

#[allow(dead_code)]
pub fn parse_windows_arp(text: &str) -> Vec<Ipv4Addr> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let ip = parts.next()?.parse::<Ipv4Addr>().ok()?;
            let mac = parts.next()?;
            if mac.len() != 17 || mac.bytes().filter(|b| *b == b'-').count() != 5 {
                return None;
            }
            if !mac.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit()) {
                return None;
            }
            let first = u8::from_str_radix(mac.get(..2)?, 16).ok()?;
            if first & 1 != 0 || first == 0xFF {
                return None;
            }
            Some(ip).filter(|ip| ip.is_link_local())
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn wake_neighbors(interface: &str) {
    let _ = Command::new("/sbin/ping")
        .args(["-c", "1", "-W", "500", "-b", interface, "169.254.255.255"])
        .output();
    let _ = Command::new("/sbin/ping")
        .args(["-c", "1", "-W", "500", "169.254.255.255"])
        .output();
}

#[cfg(target_os = "linux")]
fn wake_neighbors(interface: &str) {
    let _ = Command::new("ping")
        .args([
            "-c",
            "1",
            "-W",
            "1",
            "-I",
            interface,
            "-b",
            "169.254.255.255",
        ])
        .output();
}

#[cfg(target_os = "windows")]
fn wake_neighbors(_interface: &str, local_ip: Ipv4Addr) {
    use std::os::windows::process::CommandExt;
    let local = local_ip.to_string();
    let _ = Command::new("ping")
        .args(["-n", "1", "-w", "500", "-S", &local, "169.254.255.255"])
        .creation_flags(0x08000000)
        .output();
}

#[cfg(target_os = "macos")]
fn neighbors() -> Vec<Ipv4Addr> {
    let out = Command::new("/usr/sbin/arp").arg("-an").output().ok();
    out.map(|out| parse_macos_arp(&String::from_utf8_lossy(&out.stdout)))
        .unwrap_or_default()
}

#[cfg(target_os = "linux")]
fn neighbors() -> Vec<Ipv4Addr> {
    let out = ["/usr/sbin/ip", "/sbin/ip", "ip"]
        .iter()
        .find_map(|program| {
            Command::new(program)
                .args(["-4", "neigh", "show"])
                .output()
                .ok()
        });
    out.map(|out| parse_linux_neigh(&String::from_utf8_lossy(&out.stdout)))
        .unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn neighbors() -> Vec<Ipv4Addr> {
    use std::os::windows::process::CommandExt;
    let out = Command::new("arp")
        .arg("-a")
        .creation_flags(0x08000000)
        .output()
        .ok();
    out.map(|out| parse_windows_arp(&String::from_utf8_lossy(&out.stdout)))
        .unwrap_or_default()
}

fn probe_ssh(local_ip: Ipv4Addr, host: Ipv4Addr, port: u16, timeout: Duration) -> Option<String> {
    let mut stream = connect_tcp(local_ip, host, port, timeout).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    let mut buffer = [0u8; 255];
    let size = stream.read(&mut buffer).ok()?;
    let bytes = &buffer[..size];
    if !bytes.starts_with(b"SSH-") {
        return None;
    }
    Some(
        String::from_utf8_lossy(bytes)
            .lines()
            .next()?
            .trim()
            .to_string(),
    )
}

fn find_nbt(
    local_ip: Ipv4Addr,
    interface: &str,
    gateway: Option<Ipv4Addr>,
    hints: &[Ipv4Addr],
    timeout: Duration,
    require_port: Option<u16>,
) -> Result<Option<Endpoint>, String> {
    let deadline = Instant::now() + timeout;
    let ports: Vec<u16> = match require_port {
        Some(port) => vec![port],
        None => vec![22, 31],
    };
    loop {
        if is_cancelled() {
            return Err(cancelled_error());
        }
        #[cfg(target_os = "windows")]
        wake_neighbors(interface, local_ip);
        #[cfg(not(target_os = "windows"))]
        wake_neighbors(interface);

        let mut candidates = neighbors();
        candidates.extend_from_slice(hints);
        if let Some(gateway) = gateway {
            candidates.push(gateway);
        }
        candidates.sort();
        candidates.dedup();
        for candidate in candidates {
            if is_cancelled() {
                return Err(cancelled_error());
            }
            if candidate == local_ip || !candidate.is_link_local() {
                continue;
            }
            for &port in &ports {
                if let Some(banner) =
                    probe_ssh(local_ip, candidate, port, Duration::from_millis(700))
                {
                    return Ok(Some(Endpoint {
                        ip: candidate.to_string(),
                        port,
                        banner,
                    }));
                }
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        pause(Duration::from_millis(700))?;
    }
    Ok(None)
}

fn not_found_error(require_port: Option<u16>, timeout: Duration) -> String {
    let hint = match require_port {
        Some(port) => tr(
            &format!("SSH на порту {port}"),
            &format!("SSH on port {port}"),
        ),
        None => tr("открытый SSH", "open SSH"),
    };
    with_local_network_hint(tr(
        &format!(
            "NBT не найден: {hint} не появился за {} с. Проверьте, что голова перезагрузилась, USB-патч применился, а ENET-адаптер имеет адрес 169.254.x.x.",
            timeout.as_secs()
        ),
        &format!(
            "NBT not found: {hint} did not appear within {} s. Check that the head unit rebooted, the USB patch was applied, and the ENET adapter has a 169.254.x.x address.",
            timeout.as_secs()
        ),
    ))
}

pub fn scan_ssh(name: &str, address: &str, hint: Option<&str>) -> Result<Option<Endpoint>, String> {
    let (interface, local_ip) = adapter_for(name, address)?;
    reset_cancel();
    let hint_ip = hint.and_then(|value| value.trim().parse::<Ipv4Addr>().ok());
    let hints: Vec<Ipv4Addr> = hint_ip.into_iter().collect();
    find_nbt(
        local_ip,
        &interface,
        None,
        &hints,
        Duration::from_secs(4),
        None,
    )
}

pub fn connect_ip(name: &str, address: &str, ip: &str) -> Result<Endpoint, String> {
    let (_interface, local_ip) = adapter_for(name, address)?;
    let host = ip.trim().parse::<Ipv4Addr>().map_err(|_| {
        tr(
            "Некорректный IPv4-адрес. Формат: 169.254.x.x.",
            "Invalid IPv4 address. Format: 169.254.x.x.",
        )
    })?;
    for port in [22u16, 31] {
        if let Some(banner) = probe_ssh(local_ip, host, port, Duration::from_secs(1)) {
            return Ok(Endpoint {
                ip: host.to_string(),
                port,
                banner,
            });
        }
    }
    Err(tr(
        &format!("SSH не отвечает на {host} (порты 22 и 31). Проверьте IP и ENET-кабель."),
        &format!("SSH is not responding at {host} (ports 22 and 31). Check the IP and ENET cable."),
    ))
}

pub fn reboot(
    name: &str,
    address: &str,
    hint: Option<&str>,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<RebootResult, String> {
    reset_cancel();
    let (interface, local_ip) = adapter_for(name, address)?;
    let hint_ip = hint.and_then(|value| value.trim().parse::<Ipv4Addr>().ok());
    let hints: Vec<Ipv4Addr> = hint_ip.into_iter().collect();
    progress("gateway_search", None);
    let gateway = discover_gateway(local_ip)?;
    let gateway_ip = gateway.ip.parse::<Ipv4Addr>().map_err(|_| {
        tr(
            "Шлюз вернул некорректный IP-адрес.",
            "The gateway returned an invalid IP address.",
        )
    })?;
    let gateway_detail = if gateway.vin.is_empty() {
        gateway.ip.clone()
    } else {
        format!("{} · VIN {}", gateway.ip, gateway.vin)
    };
    progress("gateway_found", Some(&gateway_detail));
    send_nbt_reset(local_ip, gateway_ip)?;
    progress("reset_sent", None);
    progress("waiting_nbt", None);
    // NBT принимает UDS 11 01 и уходит в ребут примерно через секунду.
    pause(Duration::from_secs(4))?;
    let endpoint = find_nbt(
        local_ip,
        &interface,
        Some(gateway_ip),
        &hints,
        Duration::from_secs(70),
        None,
    )?
    .ok_or_else(|| not_found_error(None, Duration::from_secs(70)))?;
    let endpoint_detail = format!("root@{}:{}", endpoint.ip, endpoint.port);
    progress("nbt_found", Some(&endpoint_detail));
    let vin = if gateway.vin.is_empty() {
        String::new()
    } else {
        format!(" · VIN {}", gateway.vin)
    };
    let detail = tr(
        &format!(
            "Шлюз BMW {}{}. NBT найден: root@{}:{}.",
            gateway.ip, vin, endpoint.ip, endpoint.port
        ),
        &format!(
            "BMW gateway {}{}. NBT found: root@{}:{}.",
            gateway.ip, vin, endpoint.ip, endpoint.port
        ),
    );
    Ok(RebootResult {
        nbt: endpoint,
        gateway,
        detail,
    })
}

pub fn persist_ssh(
    name: &str,
    address: &str,
    ip: &str,
    port: u16,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<PersistResult, String> {
    reset_cancel();
    let (interface, local_ip) = adapter_for(name, address)?;
    let host = ip
        .parse::<Ipv4Addr>()
        .map_err(|_| tr("Некорректный IP-адрес NBT.", "Invalid NBT IPv4 address."))?;
    if port != 22 && port != 31 {
        return Err(tr(
            "Порт SSH должен быть 22 или 31.",
            "SSH port must be 22 or 31.",
        ));
    }

    let debug = nbt_ssh::set_sys_debug(local_ip, host, port, progress)?;
    let needs_reboot = debug.changed || port != 22;
    if !needs_reboot {
        nbt_ssh::verify_login(local_ip, host, 22, progress)?;
        return Ok(PersistResult {
            nbt: Endpoint {
                ip: host.to_string(),
                port: 22,
                banner: String::new(),
            },
            detail: tr(
                "SSH уже постоянный. Вход под root проверен.",
                "SSH is already persistent. Root login verified.",
            ),
        });
    }

    progress("gateway_search", None);
    let gateway = discover_gateway(local_ip).map_err(|e| {
        tr(
            &format!("SYS_DEBUG сохранён, но перезагрузить NBT не удалось: {e}"),
            &format!("SYS_DEBUG was saved, but the NBT could not be rebooted: {e}"),
        )
    })?;
    let gateway_ip = gateway.ip.parse::<Ipv4Addr>().map_err(|_| {
        tr(
            "Шлюз вернул некорректный IP-адрес.",
            "The gateway returned an invalid IP address.",
        )
    })?;
    let gateway_detail = if gateway.vin.is_empty() {
        gateway.ip.clone()
    } else {
        format!("{} · VIN {}", gateway.ip, gateway.vin)
    };
    progress("gateway_found", Some(&gateway_detail));
    send_nbt_reset(local_ip, gateway_ip).map_err(|e| {
        tr(
            &format!("SYS_DEBUG сохранён, но перезагрузить NBT не удалось: {e}"),
            &format!("SYS_DEBUG was saved, but the NBT could not be rebooted: {e}"),
        )
    })?;
    progress("reset_sent", None);
    progress("waiting_port22", None);
    pause(Duration::from_secs(4))?;
    let endpoint = find_nbt(
        local_ip,
        &interface,
        Some(gateway_ip),
        &[host],
        Duration::from_secs(75),
        Some(22),
    )
    .map_err(|e| {
        tr(
            &format!("SYS_DEBUG сохранён, но после перезагрузки SSH на порту 22 не найден: {e}"),
            &format!("SYS_DEBUG was saved, but SSH on port 22 was not found after the reboot: {e}"),
        )
    })?
    .ok_or_else(|| {
        tr(
            "SYS_DEBUG сохранён, но после перезагрузки SSH на порту 22 не найден.",
            "SYS_DEBUG was saved, but SSH on port 22 was not found after the reboot.",
        )
    })?;
    let endpoint_detail = format!("root@{}:{}", endpoint.ip, endpoint.port);
    progress("nbt_found", Some(&endpoint_detail));
    let new_host = endpoint.ip.parse::<Ipv4Addr>().map_err(|_| {
        tr(
            "Найден некорректный IP-адрес NBT.",
            "An invalid NBT IPv4 address was found.",
        )
    })?;
    nbt_ssh::verify_login(local_ip, new_host, 22, progress).map_err(|e| {
        tr(
            &format!(
                "SSH на {}:22 найден, но проверка входа не удалась: {e}",
                endpoint.ip
            ),
            &format!(
                "SSH on {}:22 was found, but login verification failed: {e}",
                endpoint.ip
            ),
        )
    })?;
    progress("recheck_scan", None);
    let rechecked = find_nbt(
        local_ip,
        &interface,
        Some(gateway_ip),
        &[new_host],
        Duration::from_secs(8),
        Some(22),
    )
    .map_err(|e| {
        tr(
            &format!("SSH закреплён, но повторное сканирование сети не удалось: {e}"),
            &format!("SSH is persistent, but the network rescan failed: {e}"),
        )
    })?
    .ok_or_else(|| {
        tr(
            "SSH закреплён, но повторное сканирование не нашло SSH на порту 22.",
            "SSH is persistent, but the network rescan did not find SSH on port 22.",
        )
    })?;
    let recheck_host = rechecked.ip.parse::<Ipv4Addr>().map_err(|_| {
        tr(
            "Найден некорректный IP-адрес NBT.",
            "An invalid NBT IPv4 address was found.",
        )
    })?;
    let mut noop = |_: &str, _: Option<&str>| {};
    nbt_ssh::verify_login(local_ip, recheck_host, 22, &mut noop).map_err(|e| {
        tr(
            &format!("SSH закреплён, но повторный вход не подтвердил его: {e}"),
            &format!("SSH is persistent, but the second login check failed: {e}"),
        )
    })?;
    progress("recheck_ok", None);
    let endpoint = rechecked;
    let detail = tr(
        &format!(
            "SSH закреплён: SYS_DEBUG сохранён, NBT перезагружен. Вход root и повторное сканирование на {}:22 подтверждены.",
            endpoint.ip
        ),
        &format!(
            "SSH is persistent: SYS_DEBUG saved, NBT rebooted. Root login and the network rescan on {}:22 verified.",
            endpoint.ip
        ),
    );
    Ok(PersistResult {
        nbt: endpoint,
        detail,
    })
}

pub fn verify_ssh(
    name: &str,
    address: &str,
    ip: &str,
    port: u16,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<String, String> {
    let (_interface, local_ip) = adapter_for(name, address)?;
    let host = ip
        .parse::<Ipv4Addr>()
        .map_err(|_| tr("Некорректный IP-адрес NBT.", "Invalid NBT IPv4 address."))?;
    if port != 22 && port != 31 {
        return Err(tr(
            "Порт SSH должен быть 22 или 31.",
            "SSH port must be 22 or 31.",
        ));
    }
    nbt_ssh::verify_login(local_ip, host, port, progress)?;
    Ok(tr(
        &format!("SSH отвечает: root@{ip}:{port}; команда NBT_ACCESS_OK выполнена."),
        &format!("SSH responds: root@{ip}:{port}; the NBT_ACCESS_OK command succeeded."),
    ))
}

pub fn unpin_ssh(
    name: &str,
    address: &str,
    ip: &str,
    port: u16,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<String, String> {
    reset_cancel();
    let (_interface, local_ip) = adapter_for(name, address)?;
    let host = ip
        .parse::<Ipv4Addr>()
        .map_err(|_| tr("Некорректный IP-адрес NBT.", "Invalid NBT IPv4 address."))?;
    if port != 22 {
        return Err(tr(
            "Открепить можно только постоянный SSH на порту 22.",
            "Only persistent SSH on port 22 can be unpinned.",
        ));
    }

    progress("unpin_disabling", None);
    let mut noop = |_: &str, _: Option<&str>| {};
    let state = nbt_ssh::disable_sys_debug(local_ip, host, port, &mut noop)?;
    progress("unpin_disabled", Some(&format!("0x{:02X}", state.after)));

    progress("gateway_search", None);
    let gateway = discover_gateway(local_ip).map_err(|e| {
        tr(
            &format!("SYS_DEBUG сохранён, но перезагрузить NBT не удалось: {e}"),
            &format!("SYS_DEBUG was saved, but the NBT could not be rebooted: {e}"),
        )
    })?;
    let gateway_ip = gateway.ip.parse::<Ipv4Addr>().map_err(|_| {
        tr(
            "Шлюз вернул некорректный IP-адрес.",
            "The gateway returned an invalid IPv4 address.",
        )
    })?;
    let gateway_detail = if gateway.vin.is_empty() {
        gateway.ip.clone()
    } else {
        format!("{} · VIN {}", gateway.ip, gateway.vin)
    };
    progress("gateway_found", Some(&gateway_detail));
    send_nbt_reset(local_ip, gateway_ip).map_err(|e| {
        tr(
            &format!("SYS_DEBUG сохранён, но перезагрузить NBT не удалось: {e}"),
            &format!("SYS_DEBUG was saved, but the NBT could not be rebooted: {e}"),
        )
    })?;
    progress("reset_sent", None);
    progress("waiting_ssh_close", None);

    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if is_cancelled() {
            return Err(cancelled_error());
        }
        if probe_ssh(local_ip, host, 22, Duration::from_millis(700)).is_none() {
            progress("ssh_closed", None);
            return Ok(tr(
                "SSH отключён: SYS_DEBUG сохранён как 0x00, NBT перезагружен, порт 22 закрылся.",
                "SSH disabled: SYS_DEBUG saved as 0x00, NBT rebooted, port 22 is closed.",
            ));
        }
        if Instant::now() >= deadline {
            return Err(tr(
                "SYS_DEBUG сохранён, но SSH на порту 22 не закрылся за 30 с.",
                "SYS_DEBUG was saved, but SSH on port 22 did not close within 30 seconds.",
            ));
        }
        pause(Duration::from_millis(500))?;
    }
}

pub fn check_gateway(name: &str, address: &str) -> Result<Gateway, String> {
    let (_interface, local_ip) = adapter_for(name, address)?;
    reset_cancel();
    discover_gateway(local_ip)
}

pub fn read_debug(
    name: &str,
    address: &str,
    ip: &str,
    port: u16,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<u32, String> {
    let (_interface, local_ip) = adapter_for(name, address)?;
    let host = ip
        .parse::<Ipv4Addr>()
        .map_err(|_| tr("Некорректный IP-адрес NBT.", "Invalid NBT IPv4 address."))?;
    if port != 22 && port != 31 {
        return Err(tr(
            "Порт SSH должен быть 22 или 31.",
            "SSH port must be 22 or 31.",
        ));
    }
    nbt_ssh::read_sys_debug(local_ip, host, port, progress)
}

pub fn disable_debug(
    name: &str,
    address: &str,
    ip: &str,
    port: u16,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<String, String> {
    let (_interface, local_ip) = adapter_for(name, address)?;
    let host = ip
        .parse::<Ipv4Addr>()
        .map_err(|_| tr("Некорректный IP-адрес NBT.", "Invalid NBT IPv4 address."))?;
    if port != 22 && port != 31 {
        return Err(tr(
            "Порт SSH должен быть 22 или 31.",
            "SSH port must be 22 or 31.",
        ));
    }
    let state = nbt_ssh::disable_sys_debug(local_ip, host, port, progress)?;
    if state.changed {
        Ok(tr(
            &format!(
                "SYS_DEBUG сохранён как 0x{:02X}. Перезагрузите NBT, чтобы применить изменение — после перезагрузки SSH перестанет работать.",
                state.after
            ),
            &format!(
                "SYS_DEBUG saved as 0x{:02X}. Reboot the NBT to apply it — SSH will stop working after the reboot.",
                state.after
            ),
        ))
    } else {
        Ok(tr(
            &format!("SYS_DEBUG уже 0x{:02X}.", state.after),
            &format!("SYS_DEBUG is already 0x{:02X}.", state.after),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};

    #[test]
    fn parses_gateway_identification() {
        let packet = b"\0\0\0\0\0\0DIAGADR10BMWMAC001A378D7CA8BMWVINX4XXG55470DS40550";
        let (mac, vin) = parse_gateway_ident(packet).unwrap();
        assert_eq!(mac, "001A378D7CA8");
        assert_eq!(vin, "X4XXG55470DS40550");
        assert!(parse_gateway_ident(b"garbage").is_none());
    }

    #[test]
    fn reset_frame_is_exactly_uds_hard_reset() {
        let frame = reset_frame();
        assert_eq!(&frame[..4], &4u32.to_be_bytes());
        assert_eq!(&frame[4..6], &1u16.to_be_bytes());
        assert_eq!(&frame[6..], &[0xF4, 0x63, 0x11, 0x01]);
    }

    #[test]
    fn parses_macos_arp() {
        let text = "? (169.254.160.238) at 0:1c:d7:4b:cc:a1 on en8 [ethernet]\n? (169.254.126.31) at 0:1a:37:8d:7c:a8 on en8 [ethernet]\n? (169.254.199.99) at (incomplete) on en8 [ethernet]\n? (192.168.1.1) at 0:1a:2b:3c:4d:5e on en0 [ethernet]";
        assert_eq!(
            parse_macos_arp(text),
            vec![
                "169.254.160.238".parse::<Ipv4Addr>().unwrap(),
                "169.254.126.31".parse::<Ipv4Addr>().unwrap(),
                "169.254.199.99".parse::<Ipv4Addr>().unwrap()
            ]
        );
    }

    #[test]
    fn parses_linux_neigh() {
        let text = "169.254.160.238 lladdr 00:1c:d7:4b:cc:a1 REACHABLE\n169.254.1.9 FAILED\n192.168.1.2 lladdr aa:bb:cc:dd:ee:ff REACHABLE";
        assert_eq!(
            parse_linux_neigh(text),
            vec!["169.254.160.238".parse::<Ipv4Addr>().unwrap()]
        );
    }

    #[test]
    fn parses_windows_arp() {
        let text = "  169.254.160.238       00-1c-d7-4b-cc-a1     dynamic\n  169.254.255.255       ff-ff-ff-ff-ff-ff     static\n  192.168.1.2           01-00-5e-00-00-01     static";
        assert_eq!(
            parse_windows_arp(text),
            vec!["169.254.160.238".parse::<Ipv4Addr>().unwrap()]
        );
    }

    #[test]
    fn parses_positive_uds_reset_reply() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut header = [0u8; 6];
            stream.read_exact(&mut header).unwrap();
            let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
            let mut body = vec![0u8; length];
            stream.read_exact(&mut body).unwrap();
            assert_eq!(body, RESET_PAYLOAD);
            // HSFZ ACK и положительный UDS-ответ 51 01.
            stream.write_all(&[0, 0, 0, 0, 0, 2]).unwrap();
            stream
                .write_all(&[0, 0, 0, 4, 0, 1, 0x63, 0xF4, 0x51, 0x01])
                .unwrap();
        });
        send_nbt_reset_to(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST, port).unwrap();
        server.join().unwrap();
    }

    #[test]
    fn reports_negative_uds_reset_reply() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut header = [0u8; 6];
            stream.read_exact(&mut header).unwrap();
            let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
            let mut body = vec![0u8; length];
            stream.read_exact(&mut body).unwrap();
            stream
                .write_all(&[0, 0, 0, 5, 0, 1, 0x63, 0xF4, 0x7F, 0x11, 0x22])
                .unwrap();
        });
        let error = send_nbt_reset_to(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST, port).unwrap_err();
        assert!(error.contains("NRC"));
        server.join().unwrap();
    }

    #[test]
    fn find_nbt_can_be_cancelled() {
        cancel();
        let error = find_nbt(
            Ipv4Addr::LOCALHOST,
            "lo",
            None,
            &[],
            Duration::from_secs(1),
            None,
        )
        .unwrap_err();
        reset_cancel();
        assert!(error.contains("отменён") || error.contains("cancelled"));
    }
}
