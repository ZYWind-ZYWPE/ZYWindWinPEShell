# ZYWindWinPEShell

English | [简体中文](README.zh-CN.md)

A from-scratch WinPE graphical shell written in Rust. It takes over explorer's role and provides the whole environment inside a single exe: **boot loading screen → self-drawn desktop → taskbar → two-level Start menu → system tray and popups**. What runs at boot and which program each desktop icon points to are externalized into `.ini` files next to the exe.

Built on `iced 0.13` with `tiny-skia` software rendering: **no GPU driver, no VC runtime, no system CJK font required** (fonts and brand wordmark are embedded).

By 竹影清风 (ZYWind) · FirTeam · License: [Apache License 2.0](LICENSE)

## Contents

- [What It Solves](#what-it-solves)
- [Features](#features)
- [Interface](#interface)
- [External Interfaces](#external-interfaces)
- [Environment Variables & Logs](#environment-variables--logs)
- [Source Layout](#source-layout)
- [Build & Test](#build--test)
- [Deploying to WinPE](#deploying-to-winpe)
- [Known Limitations](#known-limitations)
- [FAQ](#faq)
- [Notice & License](#notice--license)

---

## What It Solves

WinPE only gives you a command prompt. Adding a GUI usually means stitching together explorer or third-party shells, with inconsistent looks and scattered ini settings.

ZYWindWinPEShell is a **single-file, fully self-drawn, config-externalized** alternative:

- One process handles boot loading, desktop, taskbar, tray, Wi-Fi, volume, IME and calendar.
- All UI icons are vector-drawn on canvas — no icon fonts, no shell32 icon resources.
- Boot flow, desktop icon targets and external tool loading are all driven by ini files; no recompile needed.
- A failed step or command only marks that line red and keeps going — it never blanks the screen.

---

## Features

- **Boot loading screen** — Deep-gray vertical step list modeled after EasyU: shows every `Boot.ini` step with a heuristic flow icon (gear / wrench / chip) beside the centered title and a status mark at the far left (animated ring while running, green tick when done, red cross on failure). Under the active step, one fixed-height line centers the current command: it turns green on success or red on failure, scrolls vertically when switching to the next command, and wraps into line-by-line vertical scrolling when too long. The whole list scrolls to follow the active step when it overflows; standard copyright line at the bottom, all metrics resolution-adaptive.
- **Self-drawn desktop** — Borderless fullscreen window with DPI awareness; 9 fixed vector-icon shortcuts on a Windows-metric desktop grid (76×98.67 px logical cell pitch, 40 px vector icons, 11.5 px labels with balanced two-line centered wrapping). The grid flows top-to-bottom column-first like Explorer: each column is filled as far as vertical space allows before wrapping to the next column (vertical pitch may compress slightly from 98.67 to no less than 94 logical px when that avoids an early wrap); the last column uses the remaining icons. Each icon's target exe is mapped by `Desktop.ini` index.
- **Hardware panel (top-right)** — CPU model & cores, motherboard model / vendor / firmware / boot mode, RAM total & per-slot SMBIOS info, disk model / capacity / partition style / bus type; all via Win32 registry, SMBIOS and `DeviceIoControl` (no WMI). Includes 10-accent theme palette, credits, and a Breeze10 `Go →` entry.
- **Taskbar** — Start button, running-window buttons with real extracted exe icons (click switch/minimize/restore, right-click close via `WM_CLOSE`); height stays at a normal 44px across 480–1440 logical heights (never shrinks on low-resolution screens) and grows smoothly to 52px for 4K logical heights (2160); all metrics scale from it.
- **Taskbar context menu** — Task Manager and Administrator Command Prompt.
- **Two-level Start menu** — White card with 8px radius and 1px border lines: brand header (PE logo + gradient wordmark), left icon rail (theme / refresh / shutdown / reboot), category column, tool column. Hovering a rail button expands its pill to show the full name (topmost, opaque); hovering a category eases open its tool list without replaying the animation when switching categories; open/close/width/logo animations included.
- **System tray & popups** — Volume slider + mute (Core Audio `IAudioEndpointVolume` only), network panel with built-in Wi-Fi center (`wlanapi.dll` scan → select → password → connect; four result states; saved networks; location-permission guidance), IME list (TSF first, `ActivateKeyboardLayout` fallback), two-line clock with lunar calendar popup, battery detail popup.
- **Themes** — 10 accent colors (bamboo green by default), globally applied to icons, Start menu highlights and controls; `RandomColor=1` picks one at boot.
- **Power & refresh** — Shutdown/Reboot via `wpeutil` in PE (fallback `shutdown.exe`); Refresh sends `F5` to open File Explorer windows.

---

## Interface

**Desktop & hardware panel**

![Main preview](Main-Preview.png)

**Start menu**

![Start menu preview](StartMenu-Preview.png)

---

## External Interfaces

Every configuration surface exposed by the program (based on a full read of `src/*.rs`). All files live next to `ZYWBoot.exe`; missing `Boot.ini` / `Desktop.ini` are generated with commented templates on first run. Lines starting with `;` or `#` are comments.

### 1. `Boot.ini` — boot flow

| Item | Format / Meaning |
| --- | --- |
| `[Boot]` | `Title=<text>` loading title; `RandomColor=1` random theme accent per boot (`0` = fixed default); `Wait=<ms>` pause after each step (default 200) |
| `[Steps]` | Each `key=StepName` line registers a step; execution order is the line order in `[Steps]`. `StepName` must match a section `[StepName]` (case-insensitive) |
| `Run=<cmdline>` | Execute a command. Relative paths resolve against the PE root (`X:\...`), quoted args preserved, `/x` `-x` `\x` tokens treated as switches. `cmd` / `wpeutil` resolve to `%SystemRoot%\System32`. `.cmd/.bat` wrapped with `cmd /c`. Normal GUI apps are launched without blocking |
| `7zextract=<archive>\|<dest_dir>` | Built-in 7z extraction via `sevenz-rust`, synchronous & blocking. Both paths relative to PE root or absolute (`D:\...`); destination created automatically |
| `CopyALLTools\|%search%="<dir>"\|CopyAll` | Scans every non-network drive root for `<dir>` (e.g. `\BOOT\Tools`) incl. PE root, recursively copies every entry into `X:\Tools\`, overwriting. Synchronous & blocking |
| `LoadWifiDrivers\|%search%="<dir>"\|LoadAll` | Collects `*.7z` packages under `<dir>` on every non-network drive root and loads each with `DrvIndex.exe -b` |
| `RunALLini=1` (legacy `LoadTools=1`) | Scans depth-1 `*.ini` files in every non-network drive root; executes every `Run=` line found in any section of those ini files in order |
| Order guarantee | Within a step, actions execute strictly in file order; external interfaces can also be written as `Run=7zextract=...` / `Run=CopyALLTools\|...`. Copy and extraction finish completely before the next command starts; a fixed 1000 ms delay follows each command |

> Note: `LoadDrivers=` is **not** parsed by the current source; use `LoadWifiDrivers|...|LoadAll` instead.

### 2. `Desktop.ini` — desktop icons & Breeze10

| Item | Format / Meaning |
| --- | --- |
| `<n>\|<exe path>` | Maps built-in desktop icon `n` (1–9) to the program to launch; path relative to PE root or absolute, args allowed, quotes for spaces |
| `Breeze10\|<exe path>` | Named key (not a desktop icon): backend of the `Go →` button in the hardware panel |
| Fallback | Missing/commented line → built-in default action (smart search, popup if not found); out-of-range index → warning and ignored; file read once at startup |
| Built-in icon order | 1 我的电脑, 2 竹影清风备份还原, 3 引导修复, 4 分区工具, 5 Dism++, 6 密码破解, 7 浏览器, 8 驱动总裁网卡版, 9 更多工具 |

### 3. External driver ini — 驱动总裁网卡版 backend

Lookup order: `%ZYW_EXT_INI%` → `<PE root>\Auto\ZYWBoot.ini` → `<PE root>\ZYWBoot.ini` → `<PE root>\Auto\DrvIndex.ini`. Reads `[Tools]` → `DrvIndexNet=<full command line>`; if the key is absent, falls back to `DrvIndex.exe`; if no ini exists at all, a popup explains it.

### 4. ZYWToolBox export interface — Start menu tool list

| Item | Format / Meaning |
| --- | --- |
| Invocation | `<toolbox.exe> export:<output.json>` with env `ZYWPECORE_TOOLS=<Tools dir>`; timeout 30 s; no console window |
| Toolbox exe lookup | `%ZYW_TOOLBOX_EXE%` → dev source `dist\竹影清风PE工具合集.exe`, `target\x86_64-pc-windows-msvc\release\ZYWToolBox.exe`, `target\release\ZYWToolBox.exe`, source root `ZYWToolBox.exe` → in PE also `<Tools>\竹影清风PE工具合集.exe` / `ZYWToolBox.exe` |
| JSON schema | `schema` must be `"zytoolbox.apps.v1"`; `categories`: `[{index, name}]`; `apps`: `[{name, path, category_index, icon?, icon_base64?}]` |
| Icons | `icon_base64` (`data:image/png;base64,...`) preferred; otherwise `icon` path relative to the exported JSON; otherwise self-drawn fallback icon |
| Grouping | Groups without apps are dropped; the `全部` group is removed by the shell when other categories exist (kept if it is the only group); if categories are missing, everything falls back to one group |

### Example 1 — `Boot.ini` (release config)

```ini
[Boot]
Title=正在加载竹影清风PE
RandomColor=1
Wait=200

[Steps]
1=初始化竹影清风PE
2=加载维护工具
3=加载外置驱动

[初始化竹影清风PE]
Run=Auto\DrvIndex.exe -h
Run=Auto\DrvIndex.exe -b "Auto\Drive\SRS.7z"
Run=Auto\Drive\drive.cmd
Run=net start AudioEndpointBuilder
Run=net start Audiosrv
Run=wpeutil InitializeNetwork
Run=Auto\PENetwork\PENetwork.exe /autostart
Run=Auto\Sogou\Sogou.exe

[加载维护工具]
Run=Tools\文件工具\Imagine\Imagine64.cmd
Run=Tools\文件工具\7-zip\7-zip.cmd

[加载外置驱动]
CopyALLTools|%search%="\BOOT\Tools"|CopyAll
7zextract=Tools\W11Drv\Drives.7z|Tools\WinDrv
Run=Tools\WinDrv\DrvInstaller.exe /S
;LoadWifiDrivers|%search%="\BOOT\DRIVERS"|LoadAll
;RunALLini=1
```

### Example 2 — `Desktop.ini` (release config)

```ini
1|Windows\竹影清风PE文件资源管理器.exe
2|Tools\备份还原\竹影清风备份还原.exe
3|Tools\系统维护\NT6引导修复.EXE
4|Tools\硬盘工具\DiskGenius.exe
5|Tools\备份还原\DISM++\DISM++X64.EXE
6|Tools\系统维护\NT密码修改.EXE
7|Tools\网络工具\360极速浏览器.EXE
8|Tools\W11Drv\WinDrv\DrvCeo.exe
9|Tools\竹影清风PE工具合集.exe
Breeze10|Tools\备份还原\竹影清风备份还原.exe
```

---

## Environment Variables & Logs

| Variable | Purpose |
| --- | --- |
| `ZYW_PE_ROOT` | Force the PE root directory (overrides auto-detection) |
| `ZYW_FORCE_PE=1` | Force PE mode on a development machine |
| `ZYW_EXT_INI` | Explicit path of the external driver ini |
| `ZYW_TOOLBOX_EXE` | Explicit path of a ZYWToolBox exe supporting `export:` |
| `ZYWPECORE_TOOLS` | Override the Tools directory scanned by the toolbox |

PE root detection: `ZYW_PE_ROOT` → exe directory or parent containing `Auto` / `Tools` → drive root → dev fallback searching for `资源` / `Auto`.

Logs: `<exe dir>\ZYWBoot.log` (runtime `INFO/WARN/ERROR` flow); `X:\ZYWCore_StartLog.txt` (boot log in PE, falls back to exe directory / `%TEMP%` outside PE).

---

## Source Layout

13,335 lines of Rust incl. `build.rs`; 34 unit tests.

```
├─ Cargo.toml / Cargo.lock        # deps & release profile (static CRT via .cargo/config.toml)
├─ build.rs                       # icon/version/manifest resource compile, font presence check
├─ build_core.bat                 # build helper: [x64|x86] [release|debug]
├─ pe_compat_check.bat            # PE runtime self-check (DLLs / fonts / arch)
├─ 发布版配置文件/                  # Boot.ini + Desktop.ini used by release builds
├─ Main-Preview.png / StartMenu-Preview.png  # real UI screenshots used in this README
├─ res/                           # app.rc / app.ico / app.manifest / logo_128.rgba / wordmark.rgba
│  └─ font/                       # NotoSansSC-Regular.ttf + NotoSansSC-Bold.ttf (NOT in repo, see res/font/README.md)
└─ src/
   ├─ main.rs      (1352)   # entry, App state, Message/update, subscriptions, window setup, debug window size
   ├─ boot.rs       (704)   # boot loading screen (step icons/ticks, command colors & vertical scroll, spinner)
   ├─ ui.rs        (2975)   # desktop, taskbar, Start menu, popups
   ├─ icons.rs      (797)   # vector icon library (24×24 stroke style, canvas paths)
   ├─ sys.rs       (2459)   # paths, processes, volume, network, IME, window enum, COM, logs, power
   ├─ tools.rs     (1396)   # Boot.ini / Desktop.ini parsing, actions, external interfaces, 7z
   ├─ tool_list.rs  (376)   # ZYWToolBox export: invocation & JSON parsing
   ├─ wifi.rs      (1274)   # wlanapi scan / connect / internet probe
   ├─ hw.rs         (542)   # CPU / board / RAM / disk via registry, SMBIOS, DeviceIoControl
   ├─ theme.rs      (377)   # palette, 10 accents, layout constants, BarMetrics, MenuMetrics
   ├─ calendar.rs   (383)   # Gregorian / lunar / solar terms / festivals
   ├─ lunar_table.rs(227)   # lunar data table
   ├─ layout.rs     (289)   # Windows-metric desktop grid layout & label line split
   └─ fonts.rs       (71)   # embedded font registration
```

---

## Build & Test

Requirements: Rust stable (MSVC toolchain) and Windows SDK (`rc.exe` compiles resources; skipped with a warning if missing).

**Before building**, place the two Noto Sans SC fonts (not distributed in this repo):

```
res/font/NotoSansSC-Regular.ttf  Regular, family "Noto Sans SC", ~8.5 MB
res/font/NotoSansSC-Bold.ttf     Bold, family "Noto Sans SC", weight 700, ~8.7 MB
```

`build.rs` aborts early with clear instructions if either is missing; generation details are in [`res/font/README.md`](res/font/README.md).

```bat
build_core.bat              :: x64 release (default)
build_core.bat x86          :: 32-bit
build_core.bat x64 debug    :: debug
```

Or manually:

```bat
cargo build --release
cargo test
```

The release exe is about 35.6 MB (roughly 27 MB is the two embedded fonts).

### Debug window size

For inspecting the layout at different logical resolutions, start with `--size WxH` or set `ZYW_DEBUG_SIZE`. The debug window has a title bar and is resizable; its title shows the live client size, and layout / desktop icons update while dragging:

```bat
ZYWBoot.exe --size 1366x768
ZYWBoot.exe --size=800x600
set ZYW_DEBUG_SIZE=1024x768 && ZYWBoot.exe
```

Without these options the shell still starts as a borderless fullscreen desktop.

**34 unit tests**: `layout.rs` (5) — fixed Windows grid metrics across resolutions, live-taskbar reflow over five resolutions, dense column-first flow, balanced two-line label split, cell bounds & icon centering; `theme.rs` (2) — taskbar height curve and Start-menu metrics scaling/compactness; `main.rs` (2) — `--size` argument parsing and UI scale clamping; `tools.rs` (8) — path tokenization, external cmd parsing, 7z command parsing, 7z round-trip extraction, Boot.ini action order, desktop table/template consistency; `wifi.rs` (5) — wlanapi struct layouts and zero-interface safety; `calendar.rs` (5) — civil/lunar/solar-term/grid calculations; `tool_list.rs` (4) — export JSON parsing; `icons.rs` (2) — category icon matching; `boot.rs` (1) — heuristic step-icon matching.

---

## Deploying to WinPE

1. Put `ZYWBoot.exe`, `发布版配置文件/Boot.ini` and `发布版配置文件/Desktop.ini` in the same directory (usually `X:\Windows\`; configs are read from exe directory).
2. Launch `ZYWBoot.exe` as the shell from `PECMD.INI` / `winpeshl.ini` instead of explorer.
3. Adjust paths in `Boot.ini` / `Desktop.ini` to your PE layout (relative to PE root, no hard-coded drive letters).
4. Place ZYWToolBox in `Tools\` with `export:` support for the Start menu tool list.

---

## Known Limitations

- Windows / WinPE only; x64 primary, x86 compiles but not fully tested.
- Wi-Fi connection requires complete `wlanapi.dll` exports; minimal PEs may list networks only.
- Desktop icons are fixed to 9 entries; the grid mirrors Windows Explorer metrics (76×98.67 px pitch, 40 px vector icons, 11.5 px two-line labels, column-first fill) but has no drag-and-drop sorting.
- Themes change accent color only, no full light/dark skins.
- No single-instance protection; launching twice creates two shell processes.
- `7zextract` decompresses synchronously; large packages take extra time.

---

## FAQ

**Chinese characters show as boxes?** iced 0.13 does not load system fonts; this project embeds Noto Sans SC Regular and a real Bold face (`res/font/NotoSansSC-Regular.ttf` / `NotoSansSC-Bold.ttf`). Custom fonts must keep the same family name and provide a true Bold face.

**Wi-Fi scan says location services are off?** Since Windows 10 1903 scanning nearby Wi-Fi requires location permission. The panel explains the reason, offers an "open location settings" entry, and falls back to saved networks.

**No sound after changing volume?** This project only writes the Core Audio master volume, never waveOut. Start `AudioEndpointBuilder` and `Audiosrv` (included in the release `Boot.ini`); if services are missing the volume popup says Core Audio is unavailable.

**Double-clicking the exe does nothing?** Check `<exe dir>\ZYWBoot.log` and `X:\ZYWCore_StartLog.txt`. Most common historical cause was COM initialized as MTA on the main thread before winit; do not call `CoInitializeEx(COINIT_MULTITHREADED)` on the main thread.

**What if `Boot.ini` has errors?** Missing `[Steps]` enters the desktop directly; unmatched section names are skipped; a failed command marks only that line red and is logged.

---

## Notice & License

This project is the companion shell for ZYWindWinPE, intended for system maintenance and PE environments. Third-party tools (PENetwork, Dism++, DiskGenius, EasyRC, DrvIndex, HPM, etc.) are not included; prepare them yourself and point the configs to them. The fonts under `res/font/` are Noto Sans SC (SIL Open Font License 1.1) and are not distributed with this repository.

This project is licensed under the **Apache License 2.0** — Copyright 2026 竹影清风. See [`LICENSE`](LICENSE) in the repository; if there is any discrepancy, the repository `LICENSE` file prevails.