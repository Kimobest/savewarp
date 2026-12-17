<div align="center">

<img src="assets/banner.png" alt="SaveWarp — Time Machine & Auto-Backup for PC Game Saves" width="100%" />

<br />

[![CI](https://github.com/Kimobest/savewarp/actions/workflows/ci.yml/badge.svg)](https://github.com/Kimobest/savewarp/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Kimobest/savewarp?color=f59e0b&label=Download)](https://github.com/Kimobest/savewarp/releases)
[![Rust](https://img.shields.io/badge/Rust-2021-8b5cf6?logo=rust)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-10b981.svg)](LICENSE)

**Never lose a 60-hour game save again.**  
*A lightweight native desktop Time Machine & Auto-Backup manager for PC game saves — built in Rust for zero FPS impact.*

[Download Latest Release](https://github.com/Kimobest/savewarp/releases) &bull;
[Features](#features) &bull;
[Watch Explainer Video](#explainer-video) &bull;
[Supported Games](#auto-detected-pc-games) &bull;
[Build from Source](#build-from-source)

</div>

---

<div align="center">
  <img src="assets/demo.gif" alt="SaveWarp Time Machine Walkthrough" width="88%" />
</div>

---

## Why SaveWarp?

Corrupted save files, accidental deaths in Steel Soul / Hardcore mode, broken mods, or wanting to replay a legendary boss fight shouldn't cost you dozens of hours of progress.

**SaveWarp** runs silently in the background with **near-zero CPU & RAM usage** (zero FPS drop!) and gives every offline/single-player PC game an instant **Time Machine**:

## Features

| Feature | How It Protects Your Progress |
|---|---|
| **One-Click Time-Warp Restore** | Jump back to any saved checkpoint in one click — **automatically creates a Safety Backup** of your current save first so you can *always* undo a restore! |
| **Auto-Detect 25+ PC Games** | Built-in scanner finds installed games (`Elden Ring`, `Minecraft`, `Cyberpunk 2077`, `Baldur's Gate 3`, `GTA V`, `Hollow Knight`, `Stardew Valley`, and more) automatically. |
| **Works With Any Game** | Add any custom Steam, Epic, GOG, Indie, or Emulator save folder with a native folder picker. |
| **Smart SHA-256 Deduplication** | Auto-Watch hashes your save folder and **only creates a snapshot when you actually saved new progress** — zero wasted disk space when paused or AFK. |
| **Compressed `.zip` Vault** | Deflate compression shrinks bulky save folders by up to **70–90%**, with exact size-savings stats on every checkpoint. |
| **Pin Favorite Milestones (★)** | Star iconic moments (*"Before Malenia"*, *"Before Installing Mods"*, *"Nocturne Op55N1"*) so auto-pruning never deletes them. |
| **Portable `.zip` Export** | Moving to a new PC or sharing a world with a friend? Export any checkpoint as a clean `.zip` file in one click. |
| **Safe Built-In Demo Vault** | Try every feature (Backup, Time-Warp Restore, Pin, Safety Undo) in 2 seconds on 4 sandboxed demo games without touching your real saves. |

---

## Chrono-Deck Desktop Interface

No generic sidebar dashboard — SaveWarp features a custom-painted **Chrono-Deck** gaming interface built natively in Rust with `egui::Painter` (~0% CPU idle, zero FPS drop):

* **Game Cartridge Dock** with genre-colored neon stripes and live radar watch status
* **Interactive Orbital Timeline** with a glowing **Time-Warp Bezier Arc** aiming from `LIVE NOW` to any selected checkpoint
* **Compression Donut Gauge** showing real-time space saved, SHA-256 fingerprint, and 1-click **Engage Time-Warp Restore**

<div align="center">
  <img src="assets/app-preview.png" alt="SaveWarp Chrono-Deck Native Rust Desktop App" width="90%" />
</div>

---

## Explainer Video

> **Want a quick 1-minute tour?** Watch the Full-HD walkthrough video included in the repository covering Auto-Detection, Smart SHA-256 Auto-Backup, and Crash-Safe Time-Warp Restore:
>
> **[Watch / Download `assets/savewarp-demo.mp4`](assets/savewarp-demo.mp4)**

---

## Download & Install (No Setup Needed!)

Grab the installer or direct portable executable for your OS from [**GitHub Releases**](https://github.com/Kimobest/savewarp/releases):

| Platform | File | How to Use |
|---|---|---|
| **Windows (Installer)** | `SaveWarp-0.1.0-Setup.exe` | Standard setup wizard with Start Menu & Desktop shortcut (Recommended) |
| **Windows (Portable)** | `SaveWarp-windows-x86_64.exe` | Direct standalone `.exe` — just double-click and run, no install needed |
| **macOS (Apple Silicon)** | `SaveWarp-macos-arm64.dmg` | Open `.dmg` and drag `SaveWarp.app` into **Applications** |
| **Ubuntu / Debian / Mint** | `savewarp_0.1.0_amd64.deb` | Install with `sudo apt install ./savewarp_0.1.0_amd64.deb` |
| **Linux (Portable)** | `savewarp-linux-x86_64.tar.gz` | Extract and run `./savewarp` |
| **Integrity Check** | `SHA256SUMS.txt` | Verify download authenticity with `sha256sum -c SHA256SUMS.txt` |

> **Tip:** Want to preview the interface right away? Launch with `SaveWarp.exe --demo` (or click **"Try Safe Demo Vault"** on the welcome screen)!

---

## Auto-Detected PC Games

SaveWarp includes 25 built-in presets across Windows, Linux, and macOS (and supports **any** custom folder via **+ Add Game Folder**):

* **Soulslike & Action RPG:** Elden Ring, Dark Souls III, Sekiro, Lies of P, Hades, Hades II
* **Open World & CRPG:** Cyberpunk 2077, Baldur's Gate 3, The Witcher 3, Skyrim SE, Fallout 4, GTA V, Red Dead Redemption 2
* **Sandbox & Survival:** Minecraft (Java Edition), Terraria, Valheim, Palworld, Subnautica, No Man's Sky
* **Indie, Cozy & Sim:** Hollow Knight, Stardew Valley, Factorio, RimWorld, Satisfactory, Cuphead

---

## How Crash-Safe Restore Works

```text
  Click "Time-Warp Restore" on an older checkpoint
                        │
                        ▼
  1. Auto-creates a [SAFETY] backup of your CURRENT live save first
                        │
                        ▼
  2. Extracts & verifies the target .zip in a temp staging folder
                        │
                        ▼
  3. Cleanly swaps restored files into your game save folder
                        │
                        ▼
  Changed your mind? Just restore the [SAFETY] checkpoint to undo!
```

---

## Build from Source

```bash
git clone https://github.com/Kimobest/savewarp.git
cd savewarp
cargo run --release
```

Run the vault safety & deduplication test suite:

```bash
cargo test --all-targets
```

---

## Project Structure

```text
savewarp/
├── assets/               # App icon, GitHub banner, app screenshot, demo GIF & explainer video
├── src/
│   ├── main.rs           # Native desktop entrypoint & OS window setup
│   ├── app.rs            # GPU-accelerated dark gaming UI (eframe / egui)
│   ├── vault.rs          # SHA-256 dedup, Deflate .zip vault, crash-safe restore & auto-pruning
│   ├── watcher.rs        # Lightweight background Auto-Backup watcher thread
│   ├── presets.rs        # 25+ popular PC game save path auto-scanner
│   ├── model.rs          # Game profiles, snapshots, and human-readable formatters
│   └── error.rs          # Typed error handling
└── tests/
    └── vault_tests.rs    # End-to-end dedup, safety-backup restore, pin & export tests
```

---

## License

MIT &copy; 2026 [Kareem Alaa](https://github.com/Kimobest)
