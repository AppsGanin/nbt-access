use crate::i18n::tr;
use std::{
    borrow::Cow,
    future::Future,
    net::{Ipv4Addr, SocketAddrV4},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::net::{TcpSocket, TcpStream};

const USER: &str = "root";
const PASSWORD: &str = "ts&SK412";
const SYSSHELL: &str =
    "LD_LIBRARY_PATH=/lib:/usr/lib:/opt/sys/lib:/opt/sys/bin /opt/sys/bin/sysetshell";

struct NbtClient;

impl russh::client::Handler for NbtClient {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // ENET-соединение point-to-point с головой; как и в старой версии, ключ не запинен.
        Ok(true)
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("не удалось создать Tokio runtime")
}

fn block_on<F: Future>(future: F) -> F::Output {
    runtime().block_on(future)
}

fn client_config() -> Result<russh::client::Config, String> {
    let mut preferred = russh::Preferred::default();
    let mut kex = preferred.kex.into_owned();
    kex.push(russh::kex::DH_GEX_SHA1);
    kex.push(russh::kex::DH_G14_SHA1);
    kex.push(russh::kex::DH_G1_SHA1);
    preferred.kex = Cow::Owned(kex);

    let mut mac = preferred.mac.into_owned();
    mac.push(russh::mac::HMAC_SHA1);
    preferred.mac = Cow::Owned(mac);

    let mut cipher = preferred.cipher.into_owned();
    cipher.push(russh::cipher::AES_128_CBC);
    cipher.push(russh::cipher::AES_256_CBC);
    preferred.cipher = Cow::Owned(cipher);

    let mut config = russh::client::Config::default();
    config.preferred = preferred;
    config.inactivity_timeout = Some(Duration::from_secs(30));
    config.nodelay = true;
    config.gex = russh::client::GexParams::new(2048, 2048, 8192).map_err(|e| {
        tr(
            &format!("SSH: некорректные параметры DH: {e}"),
            &format!("SSH: invalid DH parameters: {e}"),
        )
    })?;
    Ok(config)
}

async fn connect_stream(
    local_ip: Ipv4Addr,
    host: Ipv4Addr,
    port: u16,
) -> Result<TcpStream, String> {
    let socket = TcpSocket::new_v4().map_err(|e| {
        tr(
            &format!("SSH: не удалось создать сокет: {e}"),
            &format!("SSH: could not create a socket: {e}"),
        )
    })?;
    socket
        .bind(SocketAddrV4::new(local_ip, 0).into())
        .map_err(|e| {
            tr(
                &format!("SSH: не удалось привязать сокет к {local_ip}: {e}"),
                &format!("SSH: could not bind the socket to {local_ip}: {e}"),
            )
        })?;
    let connect = socket.connect(SocketAddrV4::new(host, port).into());
    tokio::time::timeout(Duration::from_secs(8), connect)
        .await
        .map_err(|_| {
            tr(
                &format!("SSH: таймаут подключения к {host}:{port}"),
                &format!("SSH: connection to {host}:{port} timed out"),
            )
        })?
        .map_err(|e| {
            tr(
                &format!("SSH: не удалось подключиться к {host}:{port}: {e}"),
                &format!("SSH: could not connect to {host}:{port}: {e}"),
            )
        })
}

async fn connect_and_auth_once(
    local_ip: Ipv4Addr,
    host: Ipv4Addr,
    port: u16,
) -> Result<russh::client::Handle<NbtClient>, String> {
    let config = Arc::new(client_config()?);
    let stream = connect_stream(local_ip, host, port).await?;
    let connect = russh::client::connect_stream(config, stream, NbtClient);
    let mut session = tokio::time::timeout(Duration::from_secs(10), connect)
        .await
        .map_err(|_| {
            tr(
                &format!("SSH: таймаут рукопожатия с {host}:{port}"),
                &format!("SSH: handshake with {host}:{port} timed out"),
            )
        })?
        .map_err(|e| {
            tr(
                &format!("SSH: не удалось согласовать соединение с {host}:{port}: {e}"),
                &format!("SSH: could not negotiate a connection with {host}:{port}: {e}"),
            )
        })?;
    let auth = tokio::time::timeout(
        Duration::from_secs(15),
        session.authenticate_password(USER, PASSWORD),
    )
    .await
    .map_err(|_| {
        tr(
            "SSH: таймаут аутентификации",
            "SSH: authentication timed out",
        )
    })?
    .map_err(|e| {
        tr(
            &format!("SSH: ошибка аутентификации: {e}"),
            &format!("SSH: authentication error: {e}"),
        )
    })?;
    if !auth.success() {
        return Err(tr(
            "SSH: root-пароль не подошёл.",
            "SSH: the root password was not accepted.",
        ));
    }
    Ok(session)
}

async fn connect_and_auth(
    local_ip: Ipv4Addr,
    host: Ipv4Addr,
    port: u16,
) -> Result<russh::client::Handle<NbtClient>, String> {
    let mut last_error = String::new();
    for attempt in 0..2 {
        match connect_and_auth_once(local_ip, host, port).await {
            Ok(session) => return Ok(session),
            Err(error) => {
                last_error = error;
                if attempt == 0 {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
            }
        }
    }
    Err(last_error)
}

async fn disconnect(session: &mut russh::client::Handle<NbtClient>) {
    let _ = tokio::time::timeout(
        Duration::from_secs(1),
        session.disconnect(russh::Disconnect::ByApplication, "", "en"),
    )
    .await;
}

pub fn clean_terminal(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(next) = chars.next() {
                        if next == '\x07' {
                            break;
                        }
                        if next == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some('(') | Some(')') => {
                    chars.next();
                    chars.next();
                }
                _ => {}
            }
        } else if ch == '\r' {
            continue;
        } else if ch == '\x08' {
            if !output.ends_with('\n') {
                output.pop();
            }
        } else {
            output.push(ch);
        }
    }
    output
}

pub fn parse_debug_value(output: &str) -> Option<u32> {
    let cleaned = clean_terminal(output);
    let start = cleaned.find("VALUE:")?;
    let tail = cleaned[start..].strip_prefix("VALUE:")?.trim_start();
    let digits = tail.strip_prefix("0x")?;
    let hex: String = digits
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    u32::from_str_radix(&hex, 16).ok()
}

struct Shell {
    channel: russh::Channel<russh::client::Msg>,
    buffer: String,
}

impl Shell {
    async fn read_until(&mut self, needle: &str, timeout: Duration) -> Result<String, String> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(index) = self.buffer.find(needle) {
                let end = index + needle.len();
                let consumed = self.buffer[..end].to_string();
                self.buffer.drain(..end);
                return Ok(consumed);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let tail = self.buffer.chars().rev().take(500).collect::<String>();
                let tail: String = tail.chars().rev().collect();
                return Err(tr(
                    &format!("Голова не ответила в sysetshell вовремя. Последний вывод: {tail:?}"),
                    &format!("The head unit did not respond from sysetshell in time. Last output: {tail:?}"),
                ));
            }
            match tokio::time::timeout(remaining, self.channel.wait()).await {
                Err(_) => {
                    return Err(tr(
                        "Голова не ответила в sysetshell вовремя.",
                        "The head unit did not respond from sysetshell in time.",
                    ));
                }
                Ok(None) => {
                    return Err(tr(
                        "SSH-сеанс закрылся до завершения sysetshell.",
                        "The SSH session closed before sysetshell finished.",
                    ))
                }
                Ok(Some(russh::ChannelMsg::Data { data }))
                | Ok(Some(russh::ChannelMsg::ExtendedData { data, .. })) => {
                    let text = String::from_utf8_lossy(&data);
                    self.buffer.push_str(&clean_terminal(&text));
                }
                Ok(Some(russh::ChannelMsg::Close)) | Ok(Some(russh::ChannelMsg::Eof)) => {
                    return Err(tr(
                        "SSH-сеанс закрылся до завершения sysetshell.",
                        "The SSH session closed before sysetshell finished.",
                    ));
                }
                Ok(Some(_)) => {}
            }
        }
    }

    async fn command(
        &mut self,
        command: &str,
        prompt: &str,
        timeout: Duration,
    ) -> Result<String, String> {
        let line = format!("{command}\n");
        self.channel.data(line.as_bytes()).await.map_err(|e| {
            tr(
                &format!("SSH: не удалось отправить команду: {e}"),
                &format!("SSH: could not send the command: {e}"),
            )
        })?;
        self.read_until(prompt, timeout).await
    }
}

pub struct DebugState {
    pub changed: bool,
    pub after: u32,
}

async fn access_sys_debug_async(
    local_ip: Ipv4Addr,
    host: Ipv4Addr,
    port: u16,
    target: Option<u32>,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<DebugState, String> {
    progress("ssh_connecting", None);
    let mut session = connect_and_auth(local_ip, host, port).await?;
    progress("ssh_connected", None);
    let outcome: Result<DebugState, String> = async {
        let channel = session
            .channel_open_session()
            .await
            .map_err(|e| tr(
                &format!("SSH: не удалось открыть канал: {e}"),
                &format!("SSH: could not open a channel: {e}"),
            ))?;
        channel
            .request_pty(false, "vt100", 160, 40, 0, 0, &[])
            .await
            .map_err(|e| tr(
                &format!("SSH: не удалось запросить PTY: {e}"),
                &format!("SSH: could not request a PTY: {e}"),
            ))?;
        channel
            .exec(true, SYSSHELL)
            .await
            .map_err(|e| tr(
                &format!("SSH: не удалось запустить sysetshell: {e}"),
                &format!("SSH: could not start sysetshell: {e}"),
            ))?;
        let mut shell = Shell {
            channel,
            buffer: String::new(),
        };

        let startup = shell.read_until("syset:>", Duration::from_secs(10)).await?;
        if startup.to_ascii_lowercase().contains("evo") {
            return Err(tr(
                "Голова ответила как NBT EVO. Поддерживается только оригинальный NBT NEXT (iDrive 4).",
                "The head unit identified itself as NBT EVO. Only the original NBT NEXT (iDrive 4) is supported.",
            ));
        }
        progress("sysetshell_ready", None);

        let output = shell
            .command("connect", "syset:>", Duration::from_secs(6))
            .await?;
        if !output.contains("#CONNECTED") {
            return Err(tr(
                &format!("sysetshell не подключился к системе головы. Ответ: {output:?}"),
                &format!("sysetshell did not connect to the head unit system. Reply: {output:?}"),
            ));
        }
        let output = shell
            .command("login Diagnose", "syset:Diagnose>", Duration::from_secs(6))
            .await?;
        if !output.contains("#CONNECTED") {
            return Err(tr(
                &format!("Не удалось войти в диагностический режим NBT. Ответ: {output:?}"),
                &format!("Could not enter the NBT diagnostic mode. Reply: {output:?}"),
            ));
        }

        let output = shell
            .command("getk SYS_DEBUG", "syset:Diagnose>", Duration::from_secs(6))
            .await?;
        let before = parse_debug_value(&output).ok_or_else(|| {
            tr(
                &format!("Не удалось прочитать SYS_DEBUG. Ответ: {output:?}"),
                &format!("Could not read SYS_DEBUG. Reply: {output:?}"),
            )
        })?;
        let detail = format!("0x{before:02X}");
        progress("debug_read", Some(&detail));
        let mut after = before;
        let mut changed = false;

        if let Some(target) = target {
            if before != target {
                let command = format!("setk SYS_DEBUG=0x{target:02X}");
                let output = shell
                    .command(&command, "syset:Diagnose>", Duration::from_secs(6))
                    .await?;
                if !output.contains("#SET") {
                    return Err(tr(
                        &format!("Команда {command} не подтверждена. Ответ: {output:?}"),
                        &format!("The {command} command was not confirmed. Reply: {output:?}"),
                    ));
                }
                progress("debug_set", None);
                let output = shell
                    .command("getk SYS_DEBUG", "syset:Diagnose>", Duration::from_secs(6))
                    .await?;
                if parse_debug_value(&output) != Some(target) {
                    return Err(tr(
                        &format!("SYS_DEBUG не изменился после setk. Ответ: {output:?}"),
                        &format!("SYS_DEBUG did not change after setk. Reply: {output:?}"),
                    ));
                }
                progress("debug_verified", None);
                let output = shell
                    .command("store", "syset:Diagnose>", Duration::from_secs(8))
                    .await?;
                if !output.contains("#STORED") {
                    return Err(tr(
                        &format!("Команда store не подтверждена. Ответ: {output:?}"),
                        &format!("The store command was not confirmed. Reply: {output:?}"),
                    ));
                }
                progress("stored", None);
                after = target;
                changed = true;
            } else if target == 0x01 {
                progress("debug_ok", None);
            }
        }
        let _ = shell.channel.data(b"exit\n".as_slice()).await;
        Ok(DebugState {
            changed,
            after,
        })
    }
    .await;
    disconnect(&mut session).await;
    outcome
}

pub fn set_sys_debug(
    local_ip: Ipv4Addr,
    host: Ipv4Addr,
    port: u16,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<DebugState, String> {
    block_on(access_sys_debug_async(
        local_ip,
        host,
        port,
        Some(0x01),
        progress,
    ))
}

pub fn read_sys_debug(
    local_ip: Ipv4Addr,
    host: Ipv4Addr,
    port: u16,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<u32, String> {
    block_on(access_sys_debug_async(local_ip, host, port, None, progress)).map(|state| state.after)
}

pub fn disable_sys_debug(
    local_ip: Ipv4Addr,
    host: Ipv4Addr,
    port: u16,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<DebugState, String> {
    block_on(access_sys_debug_async(
        local_ip,
        host,
        port,
        Some(0),
        progress,
    ))
}

async fn verify_login_async(
    local_ip: Ipv4Addr,
    host: Ipv4Addr,
    port: u16,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<(), String> {
    progress("verify_connecting", None);
    let mut session = connect_and_auth(local_ip, host, port).await?;
    progress("verify_connected", None);
    let outcome: Result<(), String> = async {
        let mut channel = session
            .channel_open_session()
            .await
            .map_err(|e| tr(
                &format!("SSH: не удалось открыть канал: {e}"),
                &format!("SSH: could not open a channel: {e}"),
            ))?;
        channel
            .exec(true, "echo NBT_ACCESS_OK")
            .await
            .map_err(|e| tr(
                &format!("SSH: не удалось выполнить тестовую команду: {e}"),
                &format!("SSH: could not run the test command: {e}"),
            ))?;
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut output = String::new();
        loop {
            if output.contains("NBT_ACCESS_OK") {
                progress("login_ok", None);
                return Ok(());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(tr(
                    &format!("SSH-вход выполнен, но тестовая команда не ответила. Вывод: {output:?}"),
                    &format!("SSH login succeeded, but the test command did not respond. Output: {output:?}"),
                ));
            }
            match tokio::time::timeout(remaining, channel.wait()).await {
                Ok(Some(russh::ChannelMsg::Data { data }))
                | Ok(Some(russh::ChannelMsg::ExtendedData { data, .. })) => {
                    output.push_str(&String::from_utf8_lossy(&data));
                }
                Ok(Some(russh::ChannelMsg::Close)) | Ok(None) => break,
                Ok(Some(_)) => {}
                Err(_) => {
                    return Err(tr(
                        &format!("SSH-вход выполнен, но тестовая команда не ответила. Вывод: {output:?}"),
                        &format!("SSH login succeeded, but the test command did not respond. Output: {output:?}"),
                    ));
                }
            }
        }
        if output.contains("NBT_ACCESS_OK") {
            progress("login_ok", None);
            Ok(())
        } else {
            Err(tr(
                &format!("SSH-вход выполнен, но тестовая команда не вернула NBT_ACCESS_OK. Вывод: {output:?}"),
                &format!("SSH login succeeded, but the test command did not return NBT_ACCESS_OK. Output: {output:?}"),
            ))
        }
    }
    .await;
    disconnect(&mut session).await;
    outcome
}

pub fn verify_login(
    local_ip: Ipv4Addr,
    host: Ipv4Addr,
    port: u16,
    progress: &mut dyn FnMut(&str, Option<&str>),
) -> Result<(), String> {
    block_on(verify_login_async(local_ip, host, port, progress))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_debug_value_and_escapes() {
        let raw = "\u{1b}[1mgetk SYS_DEBUG\u{1b}[0m\r\n VALUE: 0x01 \r\n";
        assert_eq!(parse_debug_value(raw), Some(1));
        assert_eq!(parse_debug_value("no value"), None);
        assert_eq!(clean_terminal(raw), "getk SYS_DEBUG\n VALUE: 0x01 \n");
    }

    #[test]
    fn strips_backspace() {
        assert_eq!(clean_terminal("ab\x08c\r\n"), "ac\n");
    }

    #[test]
    #[ignore = "requires a mock NBT SSH server; set NBT_SSH_TEST_PORT"]
    fn ssh_flow_against_mock() {
        let port = std::env::var("NBT_SSH_TEST_PORT")
            .expect("NBT_SSH_TEST_PORT")
            .parse::<u16>()
            .expect("port");
        let loopback = Ipv4Addr::LOCALHOST;
        let mut noop = |_: &str, _: Option<&str>| {};
        let first = set_sys_debug(loopback, loopback, port, &mut noop).unwrap();
        // Первый вызов может как включить SYS_DEBUG, так и застать его уже включённым:
        // mock-сервер хранит состояние между запусками теста.
        let _ = first.changed;
        verify_login(loopback, loopback, port, &mut noop).unwrap();
        let second = set_sys_debug(loopback, loopback, port, &mut noop).unwrap();
        assert!(!second.changed);
        verify_login(loopback, loopback, port, &mut noop).unwrap();
    }
}
