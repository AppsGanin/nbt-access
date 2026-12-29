"""Локальный mock NBT SSH-сервер для интеграционного теста russh.

Запуск: python tools/mock_nbt_ssh_server.py 52231
Затем: NBT_SSH_TEST_PORT=52231 cargo test --manifest-path src-tauri/Cargo.toml ssh_flow_against_mock -- --ignored
Нужен пакет paramiko (только для этой проверки, не для приложения).
"""
import os, socket, sys, threading, time, traceback
import paramiko
from paramiko import AUTH_FAILED, AUTH_SUCCESSFUL, OPEN_FAILED_ADMINISTRATIVELY_PROHIBITED, OPEN_SUCCEEDED
from paramiko import RSAKey, ServerInterface, Transport

HOST = '127.0.0.1'
DEBUG = 0

def log(*a):
    print(time.strftime('%H:%M:%S'), *a, flush=True)

def handle_sysetshell(channel):
    global DEBUG
    channel.settimeout(30)
    state = 'root'
    channel.sendall(b'#HW: nbt (HU)\r\n\r\nsyset:>')
    buf = b''
    try:
        while True:
            data = channel.recv(1024)
            if not data:
                break
            buf += data
            while b'\n' in buf:
                raw, buf = buf.split(b'\n', 1)
                cmd = raw.decode('utf-8', 'replace').strip()
                log('cmd', state, repr(cmd))
                if cmd == 'exit':
                    channel.close()
                    return
                if state == 'root' and cmd == 'connect':
                    state = 'connected'
                    channel.sendall(b'connect\r\n#CONNECTED\r\n#STATE:FullyOperable\r\n\r\nsyset:>')
                elif state == 'connected' and cmd == 'login Diagnose':
                    state = 'diag'
                    channel.sendall(b'login Diagnose\r\n#CONNECTED\r\n\r\nsyset:Diagnose>')
                elif state == 'diag' and cmd == 'getk SYS_DEBUG':
                    val = '01' if DEBUG == 1 else '00'
                    channel.sendall(('getk SYS_DEBUG\r\n NAME: SYS_DEBUG\r\n TYPE: bool\r\n   ID: 0xf0004109\r\n SIZE: 0x1\r\nVALUE: 0x%s \r\n\r\nsyset:Diagnose>' % val).encode())
                elif state == 'diag' and cmd == 'setk SYS_DEBUG=0x01':
                    DEBUG = 1
                    channel.sendall(b'setk SYS_DEBUG=0x01\r\n#SET\r\n\r\nsyset:Diagnose>')
                elif state == 'diag' and cmd == 'store':
                    channel.sendall(b'store\r\n#STORED\r\n#STORED CHANGE_ID=1\r\n#LAST CHANGE_ID=0\r\n\r\nsyset:Diagnose>')
                else:
                    channel.sendall(('unexpected: %s\r\nsyset:Diagnose>' % cmd).encode())
    except Exception:
        log('shell error', traceback.format_exc())
    finally:
        try: channel.close()
        except Exception: pass

class Server(ServerInterface):
    def check_auth_password(self, username, password):
        log('auth', username, password)
        if username == 'root' and password == 'ts&SK412':
            return AUTH_SUCCESSFUL
        return AUTH_FAILED
    def get_allowed_auths(self, username):
        return 'password'
    def check_channel_request(self, kind, chanid):
        return OPEN_SUCCEEDED if kind == 'session' else OPEN_FAILED_ADMINISTRATIVELY_PROHIBITED
    def check_channel_pty_request(self, channel, term, width, height, pixelwidth, pixelheight, modes):
        log('pty', term, width, height)
        return True
    def check_channel_exec_request(self, channel, command):
        cmd = command.decode('utf-8', 'replace')
        log('exec', repr(cmd))
        if 'sysetshell' in cmd:
            threading.Thread(target=handle_sysetshell, args=(channel,), daemon=True).start()
            return True
        if cmd.strip() == 'echo NBT_ACCESS_OK':
            channel.sendall(b'NBT_ACCESS_OK\n')
            channel.send_exit_status(0)
            channel.close()
            return True
        channel.sendall(b'unknown command\n')
        channel.send_exit_status(127)
        channel.close()
        return True

key = RSAKey.generate(2048)
sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
sock.bind((HOST, int(sys.argv[1]) if len(sys.argv) > 1 else 0))
port = sock.getsockname()[1]
open('/tmp/fake_nbt_port.txt', 'w').write(str(port))
log('LISTENING', port)
sock.listen(20)
while True:
    client, _ = sock.accept()
    def run(client=client):
        transport = Transport(client)
        transport.add_server_key(key)
        server = Server()
        try:
            transport.start_server(server=server)
        except Exception:
            log('transport error', traceback.format_exc())
            try: transport.close()
            except Exception: pass
            return
        while transport.is_active():
            time.sleep(0.2)
        log('transport closed')
    threading.Thread(target=run, daemon=True).start()
