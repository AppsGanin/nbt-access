"""UI smoke-тест NBT Access с моками Tauri IPC.

Запуск: npm run dev, затем python tools/ui_smoke.py.
Нужны playwright и Chrome (CHROME_PATH можно переопределить).
Скриншоты пишутся во временную папку; NBT_UI_OUT задаёт её явно.
"""
import json
import os
import tempfile
from pathlib import Path
from playwright.sync_api import sync_playwright

OUT = Path(os.environ.get('NBT_UI_OUT') or tempfile.mkdtemp(prefix='nbt-access-ui-'))
BASE_URL = os.environ.get('NBT_DEV_URL', 'http://127.0.0.1:1420/')

state = {
    'snapshot': {
        'os': 'macOS',
        'volumes': [{
            'name': 'NBTUSB', 'path': '/Volumes/NBTUSB', 'fs': 'FAT32', 'scheme': 'MBR',
            'read_only': False, 'capacity': 32000000000, 'free': 16000000000,
            'target': {'device': 'disk12', 'identity': 'uuid:disk12s1:NBTUSB', 'size': 32000000000},
            'patch_ready': False,
        }],
        'adapters': [
            {'name': 'en8', 'address': '169.254.7.41/16', 'local': True},
            {'name': 'en0', 'address': '192.168.1.25/24', 'local': False},
        ],
    }
}

MOCK_JS = r'''
(() => {
  window.isTauri = true;
  const st = window.__NBT_MOCK_STATE__;
  window.__NBT_CALLS__ = [];
  window.__NBT_DEBUG__ = 1;
  try { Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (text) => { window.__COPIED__ = text; } }, configurable: true }); } catch (e) { console.error(e); }
  let seq = 1;
  const cbs = {};
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const emit = async (payload) => {
    for (const cb of Object.values(cbs)) {
      try { cb({event: 'nbt-progress', id: 1, payload}); } catch (e) { console.error(e); }
    }
  };
  const stages = async (operation, list) => {
    for (const [stage, detail, ms] of list) {
      await emit({operation, stage, detail: detail ?? null});
      await sleep(ms ?? 90);
    }
  };
  window.__TAURI_INTERNALS__ = {
    invoke: async (cmd, args) => {
      window.__NBT_CALLS__.push([cmd, args || {}]);
      if (cmd === 'set_language') return null;
      if (cmd === 'plugin:event|listen') return seq;
      if (cmd === 'plugin:event|unlisten') return null;
      if (cmd === 'snapshot') return JSON.parse(JSON.stringify(st.snapshot));
      if (cmd === 'check_adapter') return 'en8 · 169.254.7.41 · Маска 255.255.0.0 · Link-local. Локальный адрес доступен. Связь с автомобилем не проверялась.';
      if (cmd === 'format_volume') {
        st.snapshot.volumes[0].fs = 'FAT32';
        st.snapshot.volumes[0].scheme = 'MBR';
        st.snapshot.volumes[0].name = 'NBTUSB';
        st.snapshot.volumes[0].target.identity = 'uuid:disk12s1:NBTUSB-formatted';
        st.snapshot.volumes[0].patch_ready = true;
        return 'USB подготовлен: MBR + FAT32, UPD12345.bin записан, SHA-256 совпадает.';
      }
      if (cmd === 'nbt_reboot') {
        await stages('nbt_reboot', [
          ['gateway_search', null, 130],
          ['gateway_found', '169.254.126.31 · VIN X4XXG55470DS40550', 130],
          ['reset_sent', null, 130],
          ['waiting_nbt', null, 180],
          ['nbt_found', 'root@169.254.160.238:31', 120],
        ]);
        return {nbt: {ip: '169.254.160.238', port: 31, banner: 'SSH-2.0-OpenSSH_5.2 QNX_Secure_Shell'}, gateway: {ip: '169.254.126.31', mac: '001A378D7CA8', vin: 'X4XXG55470DS40550'}, detail: 'Шлюз BMW 169.254.126.31 · VIN X4XXG55470DS40550. NBT найден: root@169.254.160.238:31.'};
      }
      if (cmd === 'nbt_persist') {
        await stages('nbt_persist', [
          ['ssh_connecting', null, 80],
          ['ssh_connected', null, 80],
          ['sysetshell_ready', null, 80],
          ['debug_read', '0x00', 80],
          ['debug_set', '0x01', 80],
          ['debug_verified', '0x01', 80],
          ['stored', null, 80],
          ['gateway_search', null, 100],
          ['gateway_found', '169.254.126.31 · VIN X4XXG55470DS40550', 100],
          ['reset_sent', null, 100],
          ['waiting_port22', null, 160],
          ['nbt_found', 'root@169.254.160.238:22', 100],
          ['verify_connecting', null, 80],
          ['verify_connected', null, 80],
          ['login_ok', null, 100],
          ['recheck_scan', null, 100],
          ['recheck_ok', null, 100],
        ]);
        return {nbt: {ip: '169.254.160.238', port: 22, banner: ''}, detail: 'SSH закреплён: SYS_DEBUG сохранён, NBT перезагружен. Вход root и повторное сканирование на 169.254.160.238:22 подтверждены.'};
      }
      if (cmd === 'nbt_verify') {
        await stages('nbt_verify', [['verify_connecting', null, 100], ['verify_connected', null, 100], ['login_ok', null, 120]]);
        return 'SSH отвечает: root@169.254.160.238:22; команда NBT_ACCESS_OK выполнена.';
      }
      if (cmd === 'compare_files') return null;
      if (cmd === 'nbt_scan') return window.__NBT_SCAN_RESULT__ === null ? null : {ip: '169.254.160.238', port: 31, banner: 'SSH-2.0-test'};
      if (cmd === 'nbt_connect_ip') {
        if (args.ip !== '169.254.160.238') throw new Error('SSH не отвечает на ' + args.ip + ' (порты 22 и 31). Проверьте IP и ENET-кабель.');
        return {ip: args.ip, port: 22, banner: 'SSH-2.0-test'};
      }
      if (cmd === 'nbt_cancel') { window.__NBT_CANCELLED__ = true; return null; }
      if (cmd === 'save_report') { window.__SAVED_NAME__ = args.name; window.__SAVED_CONTENT__ = args.content; return '/tmp/nbt-report.txt'; }
      if (cmd === 'open_github') { window.__GITHUB_OPENED__ = true; return null; }
      if (cmd === 'warmup_local_network') return null;
      if (cmd === 'nbt_gateway') { await sleep(120); return {ip: '169.254.126.31', mac: '001A378D7CA8', vin: 'X4XXG55470DS40550'}; }
      if (cmd === 'nbt_read_debug') return window.__NBT_DEBUG__;
      if (cmd === 'nbt_disable_debug') { window.__NBT_DEBUG__ = 0; return 'SYS_DEBUG сохранён как 0x00. Перезагрузите NBT, чтобы применить изменение — после перезагрузки SSH перестанет работать.'; }
      if (cmd === 'eject_volume') { st.snapshot.volumes = []; return 'Флешка извлечена. Её можно вынимать.'; }
      if (cmd === 'nbt_unpin') {
        await stages('nbt_unpin', [
          ['unpin_disabling', null, 90],
          ['unpin_disabled', '0x00', 90],
          ['gateway_search', null, 90],
          ['gateway_found', '169.254.126.31 · VIN X4XXG55470DS40550', 90],
          ['reset_sent', null, 90],
          ['waiting_ssh_close', null, 150],
          ['ssh_closed', null, 90],
        ]);
        window.__NBT_DEBUG__ = 0;
        return 'SSH отключён: SYS_DEBUG сохранён как 0x00, NBT перезагружен, порт 22 закрылся.';
      }
      throw new Error('unknown cmd: ' + cmd);
    },
    transformCallback: (cb) => { const id = seq++; cbs[id] = cb; return id; },
    unregisterCallback: (id) => { delete cbs[id]; },
    convertFileSrc: (p) => p,
  };
})();
'''

errors=[]
with sync_playwright() as p:
    chrome = os.environ.get('CHROME_PATH', '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
    launch_kwargs = {'headless': True, 'args': ['--no-sandbox']}
    if Path(chrome).exists():
        launch_kwargs['executable_path'] = chrome
    browser = p.chromium.launch(**launch_kwargs)
    ctx = browser.new_context(viewport={'width': 1040, 'height': 720}, device_scale_factor=1)
    ctx.add_init_script("try { localStorage.setItem('nbt-access.language','ru'); localStorage.setItem('nbt-access.tab','usb'); } catch(e) {}")
    page = ctx.new_page()
    page.on('console', lambda m: errors.append(f'console {m.type}: {m.text}') if m.type == 'error' else None)
    page.on('pageerror', lambda e: errors.append(f'pageerror: {e}'))
    page.add_init_script('window.__NBT_MOCK_STATE__ = ' + json.dumps(state, ensure_ascii=False) + ';' + MOCK_JS)
    page.goto(BASE_URL, wait_until='networkidle')
    page.wait_for_timeout(500)
    print('title:', page.locator('h1').inner_text(), '| tabs:', page.locator('[role=tab]').all_inner_texts())
    print('scroll height', page.evaluate('document.documentElement.scrollHeight'), '| window height', page.evaluate('window.innerHeight'))
    print('startup ssh scan calls:', page.evaluate("window.__NBT_CALLS__.filter(x=>x[0]==='nbt_scan').length"))
    page.evaluate("window.dispatchEvent(new Event('focus'))")
    page.wait_for_timeout(300)
    print('focus ssh scan calls (endpoint known):', page.evaluate("window.__NBT_CALLS__.filter(x=>x[0]==='nbt_scan').length"))
    page.evaluate('window.scrollTo(0, 500)')
    print('window scroll after attempt:', page.evaluate('window.scrollY'))
    print('github href:', page.locator('.github-link').get_attribute('href'))
    page.locator('.github-link').click()
    page.wait_for_timeout(100)
    print('github open invoked:', page.evaluate('window.__GITHUB_OPENED__ === true'))
    page.screenshot(path=str(OUT / 'screen-usb.png'), full_page=True)
    page.get_by_role('button', name='Что дальше?', exact=True).click()
    page.wait_for_timeout(200)
    guide = page.locator('dialog[open]')
    print('guide title:', guide.locator('h3').inner_text())
    print('guide steps:', guide.locator('.guide-steps li').count(), '| has 30 seconds:', '30' in guide.inner_text())
    print('guide text:', guide.inner_text().replace('\n',' | ')[:420])
    page.screenshot(path=str(OUT / 'screen-usb-guide.png'), full_page=False)
    guide.get_by_role('button', name='Закрыть').click()
    page.wait_for_timeout(100)
    print('focus after guide close:', page.evaluate("(() => { const e = document.activeElement; if (!e) return 'none'; const s = getComputedStyle(e); return e.tagName + ' ' + e.className + ' / outline=' + s.outlineStyle + ' ' + s.outlineWidth + ' / ' + (e.innerText || '').slice(0, 24); })()"))

    # English toggle test early
    page.get_by_role('button', name='EN', exact=True).click()
    page.wait_for_timeout(250)
    print('EN heading:', page.locator('h2').inner_text(), '| EN tabs:', page.locator('[role=tab]').all_inner_texts())
    page.screenshot(path=str(OUT / 'screen-usb-en.png'), full_page=True)
    page.locator('.language-switch button').filter(has_text='RU').click()
    page.wait_for_timeout(250)

    page.locator('#tab-nbt').click()
    page.wait_for_timeout(250)
    print('NBT tab text:', page.locator('.tab-panel').inner_text().replace('\n', ' | ')[:260])
    page.screenshot(path=str(OUT / 'screen-nbt.png'), full_page=True)
    page.wait_for_selector('text=Шлюз доступен', timeout=3000)
    print('gateway auto-check:', page.locator('.side-panel').inner_text().replace('\n',' | ')[:220])
    print('gateway calls before manual:', page.evaluate("window.__NBT_CALLS__.filter(x=>x[0]==='nbt_gateway').length"))
    page.screenshot(path=str(OUT / 'screen-nbt-gateway.png'), full_page=True)
    page.get_by_role('button', name='Перезагрузить NBT', exact=True).click()
    try:
        page.wait_for_selector('button:has-text("Остановить поиск")', timeout=2000)
        print('cancel button: visible')
    except Exception as exc:
        print('cancel button: missing', exc)
    page.wait_for_timeout(250)
    print('progress during reboot:', page.locator('.progress-box').inner_text().replace('\n', ' | ')[:500] if page.locator('.progress-box').count() else 'none')
    page.screenshot(path=str(OUT / 'screen-nbt-progress.png'), full_page=True)
    page.wait_for_selector('text=К проверке SSH →', timeout=5000)
    print('after reboot status: tab=', page.locator('#tab-nbt').inner_text().replace('\n',' '), '| found=', page.locator('.side-panel').inner_text().replace('\n',' | ')[:300])
    page.screenshot(path=str(OUT / 'screen-nbt-found.png'), full_page=True)
    page.get_by_role('button', name='К проверке SSH →').click()
    page.wait_for_timeout(250)
    print('SSH tab status:', page.locator('.tab-panel').inner_text().replace('\n',' | ')[:250])
    page.screenshot(path=str(OUT / 'screen-ssh.png'), full_page=True)
    page.get_by_role('button', name='Закрепить SSH', exact=True).click()
    page.wait_for_timeout(450)
    print('progress during persist:', page.locator('.progress-box').inner_text().replace('\n',' | ')[:500] if page.locator('.progress-box').count() else 'none')
    page.screenshot(path=str(OUT / 'screen-ssh-progress.png'), full_page=True)
    page.wait_for_function("document.querySelectorAll('.progress-box').length === 0 && document.querySelector('.tab-panel').innerText.includes('root@169.254.160.238:22')", timeout=6000)
    page.wait_for_timeout(300)
    print('SSH done:', page.locator('.tab-panel').inner_text().replace('\n',' | ')[:500])
    print('credentials block:', page.locator('.credentials-block').inner_text().replace('\n',' | '))
    page.get_by_role('button', name='Скопировать IP и порт', exact=True).click()
    print('copied address:', page.evaluate('window.__COPIED__'))
    page.get_by_role('button', name='Скопировать логин', exact=True).click()
    print('copied login:', page.evaluate('window.__COPIED__'))
    page.get_by_role('button', name='Скопировать пароль', exact=True).click()
    print('copied password:', page.evaluate('window.__COPIED__'))
    page.screenshot(path=str(OUT / 'screen-ssh-persistent.png'), full_page=True)
    print('SSH panel scroll metrics:', page.evaluate("[document.querySelector('.tab-panel').clientHeight, document.querySelector('.tab-panel').scrollHeight]"))
    page.wait_for_timeout(100)
    print('debug after persist:', page.locator('.debug-block').inner_text().replace('\n',' | ')[:220])
    page.screenshot(path=str(OUT / 'screen-ssh-debug.png'), full_page=True)
    page.get_by_role('button', name='Открепить SSH', exact=True).click()
    page.wait_for_timeout(150)
    confirm = page.locator('dialog[open]')
    print('unpin confirm:', confirm.inner_text().replace('\n',' | ')[:300])
    page.screenshot(path=str(OUT / 'screen-ssh-unpin-confirm.png'), full_page=False)
    confirm.get_by_role('button', name='Отмена').click()
    page.wait_for_timeout(100)
    page.get_by_role('button', name='Открепить SSH', exact=True).click()
    page.wait_for_timeout(150)
    page.locator('dialog[open]').get_by_role('button', name='Открепить SSH').click()
    page.wait_for_function("document.querySelectorAll('.progress-box').length === 0 && document.querySelector('.tab-panel').innerText.includes('SSH отключён')", timeout=6000)
    page.wait_for_timeout(200)
    print('after unpin:', page.locator('.tab-panel').inner_text().replace('\n',' | ')[:400])
    page.screenshot(path=str(OUT / 'screen-ssh-unpinned.png'), full_page=True)
    print('unpin calls:', page.evaluate("window.__NBT_CALLS__.filter(x=>x[0]==='nbt_unpin').length"))
    # USB format flow in English
    page.locator('.language-switch button').filter(has_text='EN').click()
    page.wait_for_timeout(250)
    page.locator('#tab-usb').click()
    page.wait_for_timeout(250)
    page.screenshot(path=str(OUT / 'screen-usb-en-final.png'), full_page=True)
    page.get_by_role('button', name='Prepare USB', exact=True).click()
    page.wait_for_timeout(150)
    dlg = page.locator('dialog[open]')
    print('EN dialog:', dlg.inner_text().replace('\n',' | ')[:280])
    print('dialog buttons:', dlg.locator('.dialog-actions button').evaluate_all("els => els.map(e => { const r=e.getBoundingClientRect(); return [e.innerText.trim(), Math.round(r.x), Math.round(r.y), Math.round(r.width), Math.round(r.height)]; })"))
    dlg.get_by_role('checkbox').check()
    dlg.get_by_role('button', name='Overwrite').click()
    page.wait_for_selector('dialog[open] .guide-steps', timeout=3000)
    auto_guide = page.locator('dialog[open]')
    page.wait_for_selector('dialog[open] .dialog-actions button:has-text("Eject USB drive")', timeout=2000)
    print('auto guide title:', auto_guide.locator('h3').inner_text())
    print('auto guide buttons:', auto_guide.locator('.dialog-actions button').all_inner_texts())
    page.screenshot(path=str(OUT / 'screen-usb-auto-guide.png'), full_page=False)
    auto_guide.get_by_role('button', name='Close').click()
    page.wait_for_timeout(150)
    page.screenshot(path=str(OUT / 'screen-usb-en-ready.png'), full_page=True)
    print('after format calls:', page.evaluate('window.__NBT_CALLS__.filter(x=>x[0]==="format_volume").length'))

    # detail dialog remains a simple details view
    page.locator('.indicator button').first.click()
    page.wait_for_timeout(150)
    dd = page.locator('dialog[open]')
    detail_buttons = dd.locator('.dialog-actions button').all_inner_texts()
    print('detail buttons:', detail_buttons)
    assert 'EJECT USB DRIVE' in detail_buttons, detail_buttons
    page.screenshot(path=str(OUT / 'screen-format-details.png'), full_page=False)
    dd.get_by_role('button', name='Close').click()
    page.wait_for_timeout(100)
    page.get_by_role('button', name="What's next?", exact=True).click()
    page.wait_for_selector('dialog[open] .guide-steps', timeout=2000)
    eject_guide = page.locator('dialog[open]')
    print('guide eject buttons:', eject_guide.locator('.dialog-actions button').all_inner_texts())
    eject_guide.get_by_role('button', name='Eject USB drive').click()
    page.wait_for_timeout(800)
    print('dialog open after eject:', page.locator('dialog[open]').count())
    print('after eject:', page.locator('.tab-panel').inner_text().replace('\n',' | ')[:220])
    print('eject calls:', page.evaluate("window.__NBT_CALLS__.filter(x=>x[0]==='eject_volume').length"))
    page.screenshot(path=str(OUT / 'screen-usb-ejected.png'), full_page=True)

    # opening SSH tab with no endpoint triggers auto scan (no reboot)
    ctx2 = browser.new_context(viewport={'width': 1040, 'height': 720})
    ctx2.add_init_script("try { localStorage.setItem('nbt-access.language','ru'); localStorage.setItem('nbt-access.tab','ssh'); } catch(e) {}")
    p2 = ctx2.new_page()
    p2.add_init_script('window.__NBT_MOCK_STATE__ = ' + json.dumps(state, ensure_ascii=False) + ';' + MOCK_JS)
    p2.goto(BASE_URL, wait_until='networkidle')
    p2.wait_for_selector('text=SSH доступен · временный', timeout=5000)
    print('auto-scan status:', p2.locator('.nbt-checks .status').nth(1).inner_text())
    print('auto-scan calls:', p2.evaluate("window.__NBT_CALLS__.filter(x=>x[0]==='nbt_scan').length"))
    ctx2.close()

    # manual IP fallback when the automatic scan finds nothing
    ctx3 = browser.new_context(viewport={'width': 1040, 'height': 720})
    ctx3.add_init_script("try { localStorage.setItem('nbt-access.language','ru'); localStorage.setItem('nbt-access.tab','ssh'); } catch(e) {}")
    p3 = ctx3.new_page()
    p3.add_init_script('window.__NBT_MOCK_STATE__ = ' + json.dumps(state, ensure_ascii=False) + ';' + MOCK_JS)
    p3.add_init_script('window.__NBT_SCAN_RESULT__ = null;')
    p3.goto(BASE_URL, wait_until='networkidle')
    p3.wait_for_selector('text=Не обнаружен', timeout=5000)
    p3.get_by_role('button', name='Не обнаружен', exact=True).click()
    p3.wait_for_selector('#manual-ssh-ip', state='visible', timeout=2000)
    print('manual modal:', p3.locator('dialog[open]').inner_text().replace('\n',' | ')[:200])
    p3.screenshot(path=str(OUT / 'screen-ssh-manual-ip.png'), full_page=True)
    p3.fill('#manual-ssh-ip', '169.254.160.238')
    p3.get_by_role('button', name='Подключиться', exact=True).click()
    p3.wait_for_selector('text=SSH доступен · постоянный', timeout=3000)
    print('dialogs after manual connect:', p3.locator('dialog[open]').count())
    assert p3.locator('dialog[open]').count() == 0
    print('manual connect status:', p3.locator('.nbt-checks .status').nth(1).inner_text())
    p3.screenshot(path=str(OUT / 'screen-ssh-manual-found.png'), full_page=True)
    ctx3.close()

    errors = [item for item in errors if 'Failed to load resource' not in item]
    assert not errors, errors
    print('errors:', errors)
    print('screenshots:', OUT)
    browser.close()
