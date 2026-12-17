//! # SaveWarp
//!
//! Time Machine & Automatic Backup Manager for PC Game Saves, written in Rust.
//!
//! - Native desktop GUI powered by `eframe` / `egui`
//! - Auto-detects 25+ popular PC games (`%APPDATA%`, `%LOCALAPPDATA%`, `Documents`, `Saved Games`)
//! - SHA-256 content deduplication so Auto-Backup never creates duplicate snapshots
//! - Deflate-compressed `.zip` vault with Pinning (⭐) and smart auto-pruning
//! - Crash-safe 1-click Time-Warp Restore (automatically saves a pre-restore Safety Backup first!)

pub mod app;
pub mod error;
pub mod model;
pub mod presets;
pub mod vault;
pub mod watcher;

pub use error::{Result, SaveWarpError};
pub use model::{
    format_bytes, format_exact_time, format_relative_time, BackupOutcome, GameProfile,
    RestoreOutcome, Snapshot, SnapshotTrigger, VaultData,
};
pub use presets::{scan_known_games, GamePreset};
pub use vault::Vault;
