<div align="center">

# MySysMon Meters

**Windows 10 / 11 · x86 / x64 / ARM64 · Rust · Native Win32**

[Русский](README.ru.md) · **English**

![Taskbar with VRAM, CPU, RAM and network graphs](docs/custom.png)

</div>

Monitor CPU load, RAM, dedicated video memory and network speeds directly in the Windows taskbar. In the layout above, the yellow ring shows VRAM usage. The green and orange lines track download and upload speeds.

## Quick start

[**Download the latest release**](https://github.com/openm1ke/MysSysMonMeters/releases/latest)

Choose **x64** for most Intel or AMD PCs, **x86** for 32-bit Windows 10, or **arm64** for Windows on Arm. Target OS is Windows 10 version 1809 or later, including Windows 11. Exit any running instance first.

1. Run **Setup.exe** to install for your account or extract **Portable.zip** to a writable folder and run `rust_taskbar_monitor.exe`. The portable build uses a local `data` folder while `portable.flag` is next to the executable.
2. Double-click the icon to open settings. For English, select **English** under **Язык / Language**.
3. Choose the meters and check the live preview. Click **Save** to apply your layout or **Cancel** to keep the previous one.

## Pick a layout

| Layout | Live taskbar capture |
| --- | --- |
| Compact CPU, RAM pie and network graphs | ![Compact layout](docs/gauge.png) |
| Custom labels and network history | ![History](docs/history.png) |

Choose **gauge, pie chart, compact text, detailed text or history** separately for CPU, RAM and VRAM. Detailed RAM shows used and total memory. Enable download and upload graphs independently. Each graph holds 32 samples, about 24 seconds at the default 750 ms interval. CPU, RAM and VRAM use a 0–100% scale. Each network graph scales to its own recent peak.

## Customize your layout

- **Labels** accept up to 16 UTF-16 units. Clear a field to hide the label. The gauge collapses to a single ring.
- **Order** offers six layouts, or 24 with VRAM enabled. The **Gaps** fields set the spacing between successive visible blocks, from 0 to 20 scaled pixels.
- **Network** lets you follow the automatic IPv4 route, select an adapter by name or sum all active non-loopback interfaces. The tray tooltip identifies the selection. VPNs and virtual interfaces can count the same traffic twice in the total. The arrows stay fixed as the numbers change.
- **VRAM** shows dedicated video memory on the hardware adapter with the largest dedicated capacity. Detailed text shows resident and total memory. Shared system memory is excluded. A dash means the driver did not provide the counters.

## Settings

For a compact layout, select **Gauge**, clear the labels and set the gaps to zero. To put the network first, choose **Net · CPU · RAM** in **Order** with VRAM disabled.

![Live settings preview in English](docs/settings-en.png)

- Pick a refresh interval from 250 ms to 5 s and a size from 80% to 125%. Height is limited by the taskbar.
- Click a color swatch to customize it. **Auto colors** restores the Windows light or dark palette.
- Left-click a meter to open Task Manager. Right-click a meter or the tray icon for startup, click-through, second monitor, tray-only mode and exit.
- With click-through enabled, use the tray icon to change settings.

## Build and run

Use 64-bit Windows, stable Rust with the MSVC toolchain, Visual Studio Build Tools with Desktop development with C++ and the Windows SDK installed in its standard location. Run in PowerShell from the project root.

```powershell
cargo +stable-x86_64-pc-windows-msvc build --release --locked
.\target\release\rust_taskbar_monitor.exe
```

The icon and dialog are embedded. You can copy the EXE alone. Exit the running instance from the tray before rebuilding.

## How it works

The app is a separate process with a transparent, per-pixel alpha window. It tracks Explorer without injecting a DLL. The overlay reserves no space, so crowded taskbars can overlap it. It hides for fullscreen windows and retries when Explorer is unavailable. The tray tooltip shows the latest readings.

A small C++ bridge reads DXGI adapter information and WDDM memory segment statistics. The rest of the application runs in Rust. Samples stay in memory. Settings and diagnostics are local.

| File | Location |
| --- | --- |
| Settings | `%APPDATA%\RustTaskbarMonitor\settings.json` |
| Diagnostics | `%LOCALAPPDATA%\RustTaskbarMonitor\app.log` |

Tested on Windows 10 22H2 at 125% scaling. Windows 11 and physical multi-monitor setups remain unverified.

## Development

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

The window discovery test briefly creates temporary Win32 windows on an interactive desktop.

## Publishing

Push a tag matching Cargo.toml, such as `v0.4.0`. The Windows release workflow tests the project, builds three MSVC targets and packages them with Inno Setup 6.3+. Only version tags publish a release. Pushes to main and manual branch runs produce test artifacts. Verify downloaded files against SHA256SUMS.txt.
