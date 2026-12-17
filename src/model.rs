use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// How a snapshot was created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotTrigger {
    Manual,
    AutoWatch,
    PreRestoreSafety,
    Demo,
}

impl SnapshotTrigger {
    pub fn badge(&self) -> &'static str {
        match self {
            SnapshotTrigger::Manual => "MANUAL",
            SnapshotTrigger::AutoWatch => "AUTO",
            SnapshotTrigger::PreRestoreSafety => "SAFETY",
            SnapshotTrigger::Demo => "DEMO",
        }
    }
}

/// A single compressed time-machine checkpoint for a game.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    pub game_id: String,
    pub label: String,
    #[serde(default)]
    pub note: String,
    pub created_at: DateTime<Utc>,
    pub trigger: SnapshotTrigger,
    pub pinned: bool,
    pub file_count: usize,
    pub original_bytes: u64,
    pub compressed_bytes: u64,
    pub sha256: String,
    pub archive_filename: String,
}

impl Snapshot {
    /// Compression savings percentage (e.g. `72.4% smaller`).
    pub fn savings_pct(&self) -> f64 {
        if self.original_bytes == 0 {
            return 0.0;
        }
        let ratio = 1.0 - (self.compressed_bytes as f64 / self.original_bytes as f64);
        (ratio * 100.0).clamp(0.0, 99.9)
    }
}

/// A tracked game configured inside SaveWarp.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameProfile {
    pub id: String,
    pub name: String,
    pub save_path: PathBuf,
    pub category: String,
    pub auto_watch: bool,
    pub interval_minutes: u32,
    pub max_unpinned: usize,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub last_backup_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_hash: Option<String>,
    #[serde(default)]
    pub snapshots: Vec<Snapshot>,
}

impl GameProfile {
    pub fn total_vault_bytes(&self) -> u64 {
        self.snapshots.iter().map(|s| s.compressed_bytes).sum()
    }

    pub fn pinned_count(&self) -> usize {
        self.snapshots.iter().filter(|s| s.pinned).count()
    }

    pub fn save_path_exists(&self) -> bool {
        self.save_path.exists()
    }
}

/// Persistent root state serialized to `vault.json`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VaultData {
    pub version: u32,
    pub global_watch_enabled: bool,
    pub games: Vec<GameProfile>,
}

impl VaultData {
    pub fn new() -> Self {
        Self {
            version: 1,
            global_watch_enabled: true,
            games: Vec::new(),
        }
    }
}

/// Outcome of attempting a backup (allows smart deduplication skip).
#[derive(Debug, Clone)]
pub enum BackupOutcome {
    Created(Snapshot),
    SkippedUnchanged,
}

/// Outcome of restoring a snapshot.
#[derive(Debug, Clone)]
pub struct RestoreOutcome {
    pub restored_label: String,
    pub restored_files: usize,
    pub safety_snapshot: Option<Snapshot>,
}

/// Format byte sizes cleanly for gamers (`420 B`, `14.2 KB`, `3.8 MB`, `1.2 GB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Format a UTC timestamp as a friendly relative time string + local clock.
pub fn format_relative_time(ts: DateTime<Utc>) -> String {
    let now = Utc::now();
    let secs = now.signed_duration_since(ts).num_seconds();
    if secs < 15 {
        "Just now".to_string()
    } else if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else if secs < 86_400 * 7 {
        format!("{}d ago", secs / 86_400)
    } else {
        let local: DateTime<Local> = ts.into();
        local.format("%Y-%m-%d %H:%M").to_string()
    }
}

/// Format exact local timestamp (`2026-12-17 02:40`).
pub fn format_exact_time(ts: DateTime<Utc>) -> String {
    let local: DateTime<Local> = ts.into();
    local.format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Produce a clean filesystem-safe slug from any game name.
pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "game".to_string()
    } else {
        trimmed
    }
}
