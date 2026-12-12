<div align="center">

# MySysMon Meters

**Windows 10 x64 · Rust · Native Win32**

[Русский](README.ru.md) · **English**

![Taskbar with CPU history, RAM gauge and network graphs](docs/history.png)

</div>

Check CPU load, memory use and transfer rates without switching windows. MySysMon Meters sits next to the notification area and follows the taskbar as it moves.

## Pick a layout

| Layout | Live taskbar capture |
| --- | --- |
| Two gauges and transfer rates | ![Gauges](docs/gauge.png) |
| CPU history, RAM gauge and network history | ![History](docs/history.png) |

Choose **gauge, pie chart, compact text, detailed text or history** separately for CPU and RAM. Detailed RAM shows used and total memory. Enable download and upload graphs independently. Each graph holds 32 samples, about 24 seconds at the default 750 ms interval. CPU and RAM use a 0–100% scale. Each network graph scales to its own recent peak.

## Settings

Double-click the tray gauge. To switch languages, choose **English** under **Язык / Language** and click **Save**. The language changes immediately in the dialog. Cancel discards the draft.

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

Traffic uses the interface selected by the IPv4 routing table. A VPN may change that selection. Samples stay in memory. Settings and diagnostics are local.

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
