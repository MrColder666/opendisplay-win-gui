# opendisplay-win-gui

Liquid-glass desktop companion GUI (egui) for [opendisplay-win](https://github.com/MrColder666/opendisplay-win) — use your iPad as a second display for Windows.

## Features

- Device discovery over mDNS (`_opensidecar._tcp`) with one-click connect, start/stop/restart of the sender.
- Accurate process state: when the sender is not running, cards show **发送端未运行** instead of stale log lines, with a one-click **启动并连接** button.
- Dual-screen layout controls: portrait orientation, place on left/right, unclone to right side (**解克隆放右侧**), window move/recall.
- Diagnostics: encoder / virtual-display preflight, logs, one-click connection fixes (`--ensure-mtt-vdd`, `--ensure-mtt-edid`, `--cleanup-monitors`).
- System tray with embedded app icon, toast notifications, and frameless window with native vibrancy.

## Layout & display policy

- Default mode is **extended** (`ipadSide = "right"`), placed to the right of the primary monitor.
- Mirror/extend operations never change the primary monitor's resolution — only the secondary/virtual display adapts to the iPad.

## Build

Requires Rust (edition 2024) and the sibling `opendisplay-win` sender executable in the same directory as the built GUI (or on the configured path).

```bash
cargo build --release
cargo test
```

The resulting binary is `target/release/opendisplay-win-gui.exe`. To register a Start Menu shortcut pointing at an installed folder, run `install_start_menu.py` shipped in the release package.

## License

GPL-3.0-only (see `LICENSE`).
