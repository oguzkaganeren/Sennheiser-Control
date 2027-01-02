# Sennheiser Control (Rust + gpui-kit)

Linux desktop controller for **Sennheiser Bluetooth headphones & earbuds** built with **Rust** and **[`gpui-kit`](https://github.com/longbridge/gpui-kit)**, speaking Qualcomm/Sennheiser **GAIA v3** over local Bluetooth RFCOMM — no cloud account, no telemetry.

Inspired by and incorporating verified GAIA v3 protocol findings from:
- [Ariazonaa/momentum-control](https://github.com/Ariazonaa/momentum-control)
- [DanSmith888/omarchy-momentum4](https://github.com/DanSmith888/omarchy-momentum4)

## Screenshots

### Overview
![Overview](screens/overview.png)

### Noise Control
![Noise Control](screens/noise.png)

### Parametric Equalizer Studio (A/B compare, Undo, presets)
![Equalizer](screens/eq.png)

### Controls & Device (incl. Desktop Notifications)
![Controls & Device](screens/controls.png)

### Connections
![Connections](screens/connections.png)

> Screenshots are captured from the built-in MOMENTUM 5 simulator. Regenerate them on KDE with `scripts/capture-screens.sh` (uses Spectacle; set `SENNHEISER_CONTROL_TAB=overview|noise|eq|controls|connections` to open the app on a specific tab).

## Supported Models

The app detects the connected headset via GAIA `0x1206` (Model ID) and `0x1201` (Firmware Version) and enables only hardware-safe features for that model:

| Model | ANC & Transparency | Equalizer & Sound | Model-Specific Features |
|---|---|---|---|
| **MOMENTUM 5** (`M5AEBT`) | Adaptive / Custom / Transparency / Off, blend slider, separate Transparency level (`0x1802`/`0x1803`), Anti-Wind (Off/Max) | Dynamic multi-band EQ, Smart Control presets, Custom presets, Bass Boost, Podcast mode | Immersive Audio (`0x3604`), Head Tracking (`0x3602`), Battery Protection (`0x060A`), Sidetone (`0x0805`) |
| **MOMENTUM TW 5 / MTW 4 / MTW 3** | ANC & dedicated Transparency level, Anti-Wind, Pause on Transparency | Multi-band EQ, presets, Bass Boost | Battery Protection (MTW 4/5), Sidetone, Spatial Audio (MTW 5) |
| **MOMENTUM 4** (`M4AEBT`) | Adaptive / Custom / Transparency / Off, unified ANC↔Transparency blend (`0x1A02`), Anti-Wind (Off/Auto/Max) | 5-band EQ, presets, Bass Boost (FW ≥ 3.x), Podcast mode | On-Head Detection, Smart Pause, Auto-Answer, Comfort Calls, Touch Controls, Multipoint (`0x060A`/`0x060B` strictly blocked on M4) |
| **ACCENTUM / ACCENTUM Plus / ACCENTUM TW / Generic GAIA** | Live capability probing | Multi-band EQ, presets, Bass Boost | Sidetone, Auto Power Off, Audio Prompts |

## Features Beyond the GUI

- **Headless CLI & Waybar integration** — control ANC, EQ presets, bass boost, spatial audio, battery history (`--json` / `--csv`), AutoEq GraphicEQ import, backup/restore, and autostart from the terminal (`sennheiser-control help` for full usage).
- **D-Bus service (`org.sennheiser.Control`)** — scriptable control and live status snapshots over session D-Bus at `/org/sennheiser/Control`.
- **System tray icon** — quick noise-mode switching, presets, and refresh via StatusNotifierItem (`ksni`).
- **PipeWire automation** — live BlueZ codec detection, automatic ANC switching during microphone use, and per-app ANC/EQ rules (via `pw-dump`).
- **Time-based scheduler** — automatic noise mode switching by local time windows (including overnight windows).
- **Desktop notifications** — connect/disconnect, low battery, battery protection, and codec change alerts via D-Bus (with `notify-send` fallback).
- **GAIA packet inspector & read-only firmware status** — inspect recent `TX`/`RX`/`BLK` frames in-app, export them as `gaia-packets.json`, and compare firmware versions without any OTA risk.
- **Localization (EN / TR)** — switch between English and Turkish across the interface.

### CLI Quick Examples

```bash
sennheiser-control devices --json
sennheiser-control status --json
sennheiser-control status --waybar --watch 5
sennheiser-control anc cycle
sennheiser-control anc level 80
sennheiser-control transparency level 60
sennheiser-control eq save "Late Night"
sennheiser-control eq import-autoeq harman.txt "Harman"
sennheiser-control battery-history --csv
sennheiser-control backup export backup.json
sennheiser-control completions zsh > ~/.zfunc/_sennheiser-control
sennheiser-control --simulate m5 status
```

## Hardware Safety

Hazardous and destructive GAIA commands (factory reset `0x0040`, firmware upgrade `0x02xx`, M4 power/link-drop hazards `0x0605`/`0x0607`/`0x0613`/`0x0685`, unpairing `0x1403`/`0x1405`/`0x1406`, MMI reset `0x1604`) are **hard-blocked** in [`src/protocol/gaia.rs`](src/protocol/gaia.rs).

## Installation

### Arch Linux (AUR)

```bash
yay -S sennheiser-control-git
# or
paru -S sennheiser-control-git
```

### Build & Run from Source

```bash
cargo run
```

If no physical Sennheiser headset is currently connected via Bluetooth, the app starts in **MOMENTUM 5 Simulator** mode so you can test every tab and switch between simulated models (`MOMENTUM 5`, `MOMENTUM TW 5`, `MOMENTUM 4`, `ACCENTUM Plus`) or connect to a real Bluetooth headset from the **Connections** tab.

## Running Tests

```bash
cargo test
```
