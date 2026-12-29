<div align="center">

[**English**](README.md) · [Русский](README.ru.md)

<img src="logo.svg" width="88" alt="NBT Access logo" />

# NBT Access

**A native desktop companion for the original BMW NBT NEXT (iDrive 4).**
Prepare a USB drive, reboot the head unit, and set up SSH — no terminal required.

[![GitHub stars](https://img.shields.io/github/stars/AppsGanin/nbt-access?style=for-the-badge&logo=github)](https://github.com/AppsGanin/nbt-access)
![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-111111?style=for-the-badge)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?style=for-the-badge&logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-stable-B7410E?style=for-the-badge&logo=rust&logoColor=white)
![React](https://img.shields.io/badge/React-19-61DAFB?style=for-the-badge&logo=react&logoColor=111111)
[![License: PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/license-PolyForm%20Noncommercial%201.0.0-1c69d4?style=for-the-badge)](LICENSE)

[**⬇️ Download the latest release**](https://github.com/AppsGanin/nbt-access/releases/latest)

</div>

<p align="center">
  <img src="docs/preview.png" alt="NBT Access — USB preparation tab" width="860">
</p>

> [!WARNING]
> **For the original NBT NEXT / HU_NBT only** (F-series, around 2012–2016).
> Not for NBT EVO (ID4/ID5/ID6), CIC, MGU or EntryNav. Modifying the head unit is at your own risk.

## ✨ Why NBT Access

- **One guided workflow.** Prepare the USB patch, reboot NBT and set up SSH without a terminal.
- **Plug and play.** ENET adapter detection, gateway discovery, gateway VIN and SSH endpoint detection are automatic.
- **No stuck screens.** Long operations show live steps and can be cancelled while waiting for the head unit.
- **Built to be safe.** Device identity is checked again right before a write; concurrent operations are blocked.
- **Runs locally.** No Python or local HTTP server is needed at runtime. RU / EN interface.

## 🧭 The workflow

| Tab                  | What it does                                                                                                                                                        |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **01 · Prepare USB** | Erases the selected removable disk, creates MBR + FAT32 `NBTUSB`, writes the bundled `UPD12345.bin` and validates SHA-256. Opens the next-step guide automatically. |
| **02 · Reboot NBT**  | Finds the HSFZ gateway, sends a UDS hard reset, and finds the head unit again after reboot — even if its link-local IP changes.                                     |
| **03 · Check SSH**   | Discover SSH on ports 22/31, copies the credentials, pins SSH across reboots, or unpins it.                                                                         |
| **04 · Apps**        | Shows the latest GitHub releases of community NBT projects with links to GitHub and their release download pages.                                                   |

<p align="center">
  <img src="docs/screenshot-apps.png" alt="NBT Access — Applications tab" width="860">
</p>

## ⚡ Quick start

1. Download the build for your OS from **[Releases](https://github.com/AppsGanin/nbt-access/releases/latest)**.
2. Connect the ENET cable to the OBD port and your computer, then turn on the ignition.
   The computer should get a `169.254.x.x` address automatically.
3. Open **01 · Prepare USB**, pick the drive, confirm the data-loss checkbox and press **Prepare USB**.
   Follow the five-step guide after it is ready.
4. Open **02 · Reboot NBT** and press **Reboot NBT**. The app will find the gateway, reboot the head unit and find SSH again.
5. Open **03 · Check SSH**. If SSH works, optionally press **Pin SSH** to keep it on port 22 across reboots.

ENET is auto-detected. SSH credentials are `root` / `ts&SK412` and are shown with copy buttons in the app.

## ✅ Requirements

- Original **BMW NBT NEXT / HU_NBT**, iDrive 4 (F-series, approximately 2012–2016).
- **ENET cable** connected to OBD and an active wired adapter with a `169.254.x.x` address.
  Exactly one active wired link-local adapter is required; ambiguous Ethernet states block the action.
- Ignition on while working with NBT.
- USB drive **from 256 MiB to 32 GiB**, one partition. Every Prepare USB run erases the whole physical disk.
- macOS, Windows 10/11, Linux. On Linux formatting needs `parted`, `dosfstools`, `util-linux`, `polkit` (`pkexec`) and `udisks2`.
- macOS 15+: allow **Local Network** access when asked. If the prompt does not appear, enable NBT Access in System Settings → Privacy & Security → Local Network.
- To build from source: Node.js 24, Rust stable and Tauri 2 system dependencies.

## 🛡️ Safety

> [!CAUTION]
> **Formatting erases every partition and all data on the selected physical disk.** Check the device, path and size in the confirmation dialog. Do not unplug the drive before the operation finishes.

- The app re-checks the drive identity right before formatting and ejecting. A replacement behind the same mount point cannot reuse a previous confirmation.
- Switching away or hiding the window revokes an open erase confirmation.
- `SYS_DEBUG` enables debug access and may leave traces in ISTA. Keep the ignition on during a reboot. Use at your own risk.
- NBT Access is not affiliated with BMW AG.

## 🔬 Technical details

<details>
<summary><strong>01 · Prepare USB</strong></summary>

- Finds a removable volume and shows its size, free space, filesystem, partition scheme and write protection.
- Writes one **MBR + FAT32** volume labeled `NBTUSB` with a built-in **`UPD12345.bin`** at its root, then verifies SHA-256.
- Accepts removable drives from 256 MiB to 32 GiB with one partition. The source layout may be anything, including APFS/GPT; a single-volume APFS disk is formatted as a whole physical disk.
- A drive counts as **USB ready** only when MBR and FAT32 are both confirmed. Reads on other disks are blocked after an inventory error.
- Confirmation shows name, path, device and size and requires an explicit checkbox. Device identity is checked again immediately before the operation; OS permissions are checked on every attempt.
- Volume/adapter lists update from OS events and use changed-part inventory deltas. A hidden window suspends polling. If watching is unavailable, a 30-second fallback refresh is used.
- After an inventory error the app retries after 1, 3, 5, 15 and then every 30 seconds. Meanwhile erase/eject actions stay blocked.
- Time limits: 8 s for a metadata command, 12 s per inventory read, 15 s for the application deadline, 60 s for an eject reply. On timeout the OS command may still complete; unlinking is blocked until it does.
- Formatting backends: macOS `diskutil eraseDisk … MBR`; Windows PowerShell `Storage` + UAC; Linux `pkexec`, `parted`, `mkfs.vfat`, `udevadm`, `udisksctl`.
- On macOS, known AppleDouble files (`._UPD12345.bin`, `.DS_Store`) are removed after writing. User files are never intentionally modified.
- The **What's next?** guide opens automatically after a successful write. While the drive is still inserted, its **Eject USB drive** button safely ejects it before closing the guide.

</details>

<details>
<summary><strong>02 · Reboot NBT</strong></summary>

- Sends an HSFZ identification broadcast to UDP `6811`, receives the gateway IP and VIN, then sends UDS hard reset `11 01` to the head unit over TCP `6801`.
- After reboot the app finds the head unit via ARP and the SSH banner on ports `31` / `22`, even if its link-local IP changed. It also checks the last known NBT IP and the gateway address as candidates, and keeps the last successful IP in `localStorage`.
- ARP candidates in the `(incomplete)` state are included too: an outgoing connection triggers ARP resolution again.
- The tab shows **ENET connected / not connected** and **gateway available / checking / unreachable / unavailable** separately. The gateway is re-checked automatically every 5 seconds while the tab is open.
- As soon as the ENET adapter appears, the app makes a harmless network request so macOS asks for Local Network access _before_ pressing Reboot NBT. After allowing it, the first reboot works.
- During reboot the right column shows a live list of stages. Waiting for NBT or port 22 can be cancelled with **Stop search**.

</details>

<details>
<summary><strong>03 · Check SSH</strong></summary>

- Searches for an already running SSH over the current link-local interface automatically at startup, on opening the tab and when the window regains focus. While the tab is open the check repeats every 10 seconds; there is no separate manual verify button.
- Probes the SSH banner on ports `22` and `31`. It uses the last known IP and gateway address as extra candidates.
- **Not found** opens the manual IPv4 dialog: enter an address and the app probes ports 22/31 there.
- Credentials are shown with copy buttons: `root` / `ts&SK412`.
- **Pin SSH** logs in over SSH (`russh`, including legacy QNX OpenSSH algorithms), runs `sysetshell`, then `connect → login Diagnose → getk SYS_DEBUG → setk SYS_DEBUG=0x01 → getk → store`. It reboots NBT, waits for standard port 22, verifies the login, rescans the network and verifies the port-22 login once more.
- **Unpin SSH** sets `SYS_DEBUG=0`, stores it, reboots and waits until port 22 closes. `SYS_DEBUG` is shown in the side panel once known.
- After pinning, SSH listens on the standard port **22** and survives reboots. Port 31 is temporary SSH from the USB patch.

</details>

<details>
<summary><strong>04 · Apps</strong></summary>

- Shows the latest GitHub release for selected community projects: latest/prerelease status, tag and publish date.
- Each card has **GitHub** and **Download** links. Download opens the release page with the assets.
- The catalog caches successful responses for one hour and keeps stale data visible when GitHub is unavailable. It retries on reconnect.

</details>

## 🛠️ Development

```sh
npm ci
npm run tauri -- dev
```

`npm run dev` starts only Vite, without real device or Tauri commands.

```sh
npm run types                    # device contracts from Rust via Specta
npm run lint
npm run format:check
npm run typecheck
npm run test:unit                # Vitest
npm run test:ui                  # Playwright
NBT_BROWSER=webkit npm run test:ui
npm test                         # Rust tests
npm run build                    # tsc + Vite
npm run tauri -- build           # native bundle
```

- Playwright runs against a local Vite server with mocked Tauri IPC; it also covers USB edge cases, scale factors, hidden tabs and reconnect behavior.
- Field checks for macOS image formatting and SSH flow are described in the source tests and use a temporary disk image / local mock SSH server.
- GitHub Actions (`.github/workflows/build.yml`) builds macOS, Windows and Ubuntu packages on every push to `main`, pull requests, manual runs or `v*` tags. A release publishes all six installers to GitHub Releases with `SHA256SUMS.txt`.
- Releases are prepared by **release-please** from Conventional Commit messages (`feat:`, `fix:` and so on). Merge its release PR to create the tag and publish the builds automatically.

## License

The project and its releases are available under the **[PolyForm Noncommercial License 1.0.0](LICENSE)**. You may use, modify, and distribute the project for noncommercial purposes only. **Commercial use is prohibited.** See [LICENSE](LICENSE) for the full terms.

<div align="center">

If NBT Access was useful, **give the repository a ⭐**

</div>
