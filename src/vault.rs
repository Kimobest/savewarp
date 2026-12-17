use crate::error::{Result, SaveWarpError};
use crate::model::{
    slugify, BackupOutcome, GameProfile, RestoreOutcome, Snapshot, SnapshotTrigger, VaultData,
};
use chrono::{Duration, Utc};
use directories::ProjectDirs;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Core Time-Machine Vault managing game profiles, compressed snapshots,
/// SHA-256 deduplication, crash-safe restore, and auto-pruning.
#[derive(Debug)]
pub struct Vault {
    root_dir: PathBuf,
    data: VaultData,
}

impl Vault {
    /// Resolve the default OS application data directory for SaveWarp.
    pub fn default_root_dir() -> PathBuf {
        if let Some(proj) = ProjectDirs::from("com", "SaveWarp", "SaveWarp") {
            proj.data_local_dir().to_path_buf()
        } else {
            PathBuf::from(".savewarp-vault")
        }
    }

    /// Open (or initialize) a SaveWarp vault at `root_dir`.
    pub fn open<P: AsRef<Path>>(root_dir: P) -> Result<Self> {
        let root_dir = root_dir.as_ref().to_path_buf();
        fs::create_dir_all(root_dir.join("archives"))?;

        let meta_path = root_dir.join("vault.json");
        let data = if meta_path.exists() {
            let raw = fs::read_to_string(&meta_path)?;
            serde_json::from_str(&raw)?
        } else {
            VaultData::new()
        };

        let vault = Self { root_dir, data };
        vault.save_metadata()?;
        Ok(vault)
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn data(&self) -> &VaultData {
        &self.data
    }

    pub fn games(&self) -> &[GameProfile] {
        &self.data.games
    }

    pub fn get_game(&self, game_id: &str) -> Option<&GameProfile> {
        self.data.games.iter().find(|g| g.id == game_id)
    }

    pub fn set_global_watch(&mut self, enabled: bool) -> Result<()> {
        self.data.global_watch_enabled = enabled;
        self.save_metadata()
    }

    /// Register a new game profile in the vault.
    pub fn add_game(
        &mut self,
        name: impl Into<String>,
        save_path: PathBuf,
        category: impl Into<String>,
        auto_watch: bool,
        interval_minutes: u32,
        max_unpinned: usize,
    ) -> Result<GameProfile> {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return Err(SaveWarpError::GameNotFound(
                "game name cannot be empty".into(),
            ));
        }

        let base_id = slugify(&name);
        if self.data.games.iter().any(|g| g.id == base_id) {
            return Err(SaveWarpError::DuplicateGame(name));
        }

        let profile = GameProfile {
            id: base_id,
            name,
            save_path,
            category: category.into(),
            auto_watch,
            interval_minutes: interval_minutes.clamp(1, 240),
            max_unpinned: max_unpinned.clamp(3, 200),
            created_at: Utc::now(),
            last_backup_at: None,
            last_hash: None,
            snapshots: Vec::new(),
        };

        self.data.games.push(profile.clone());
        self.save_metadata()?;
        Ok(profile)
    }

    /// Update per-game watch settings.
    pub fn update_game_settings(
        &mut self,
        game_id: &str,
        auto_watch: bool,
        interval_minutes: u32,
        max_unpinned: usize,
    ) -> Result<()> {
        let game = self
            .data
            .games
            .iter_mut()
            .find(|g| g.id == game_id)
            .ok_or_else(|| SaveWarpError::GameNotFound(game_id.to_string()))?;
        game.auto_watch = auto_watch;
        game.interval_minutes = interval_minutes.clamp(1, 240);
        game.max_unpinned = max_unpinned.clamp(3, 200);
        self.save_metadata()
    }

    /// Remove a game profile (and optionally delete all stored `.zip` snapshots).
    pub fn remove_game(&mut self, game_id: &str, delete_archives: bool) -> Result<()> {
        let pos = self
            .data
            .games
            .iter()
            .position(|g| g.id == game_id)
            .ok_or_else(|| SaveWarpError::GameNotFound(game_id.to_string()))?;
        let removed = self.data.games.remove(pos);

        if delete_archives {
            let game_archive_dir = self.game_archive_dir(&removed.id);
            if game_archive_dir.exists() {
                let _ = fs::remove_dir_all(game_archive_dir);
            }
        }
        self.save_metadata()
    }

    /// Create a compressed `.zip` checkpoint of a game's save folder.
    ///
    /// When `skip_if_unchanged` is `true`, computes a deterministic SHA-256 content hash
    /// across all files and returns `BackupOutcome::SkippedUnchanged` if identical to the latest backup.
    pub fn create_snapshot(
        &mut self,
        game_id: &str,
        label: impl Into<String>,
        note: impl Into<String>,
        trigger: SnapshotTrigger,
        pinned: bool,
        skip_if_unchanged: bool,
    ) -> Result<BackupOutcome> {
        let game_idx = self
            .data
            .games
            .iter()
            .position(|g| g.id == game_id)
            .ok_or_else(|| SaveWarpError::GameNotFound(game_id.to_string()))?;

        let save_path = self.data.games[game_idx].save_path.clone();
        if !save_path.exists() {
            return Err(SaveWarpError::SavePathMissing(save_path));
        }

        let (sha256, file_count, original_bytes) = compute_path_fingerprint(&save_path)?;
        if file_count == 0 {
            return Err(SaveWarpError::EmptySaveFolder(save_path));
        }

        if skip_if_unchanged && self.data.games[game_idx].last_hash.as_deref() == Some(&sha256) {
            return Ok(BackupOutcome::SkippedUnchanged);
        }

        let now = Utc::now();
        let snap_id = format!("{}-{}", now.format("%Y%m%d-%H%M%S"), &sha256[..6]);
        let archive_filename = format!("{snap_id}.zip");
        let archive_dir = self.game_archive_dir(game_id);
        fs::create_dir_all(&archive_dir)?;
        let archive_path = archive_dir.join(&archive_filename);

        let compressed_bytes = compress_path_to_zip(&save_path, &archive_path)?;

        let clean_label = label.into().trim().to_string();
        let final_label = if clean_label.is_empty() {
            match trigger {
                SnapshotTrigger::AutoWatch => format!("Auto Checkpoint {}", now.format("%H:%M")),
                SnapshotTrigger::PreRestoreSafety => "Auto Safety (Before Restore)".to_string(),
                _ => format!("Checkpoint {}", now.format("%b %d, %H:%M")),
            }
        } else {
            clean_label
        };

        let snapshot = Snapshot {
            id: snap_id,
            game_id: game_id.to_string(),
            label: final_label,
            note: note.into().trim().to_string(),
            created_at: now,
            trigger,
            pinned,
            file_count,
            original_bytes,
            compressed_bytes,
            sha256: sha256.clone(),
            archive_filename,
        };

        {
            let game = &mut self.data.games[game_idx];
            game.snapshots.insert(0, snapshot.clone());
            game.last_backup_at = Some(now);
            game.last_hash = Some(sha256);
        }

        self.prune_game_snapshots(game_idx)?;
        self.save_metadata()?;
        Ok(BackupOutcome::Created(snapshot))
    }

    /// Time-warp restore: automatically creates a safety backup of the current save first,
    /// verifies the target zip archive in a staging folder, and cleanly restores the save.
    pub fn restore_snapshot(&mut self, game_id: &str, snapshot_id: &str) -> Result<RestoreOutcome> {
        let game_idx = self
            .data
            .games
            .iter()
            .position(|g| g.id == game_id)
            .ok_or_else(|| SaveWarpError::GameNotFound(game_id.to_string()))?;

        let target_snap = self.data.games[game_idx]
            .snapshots
            .iter()
            .find(|s| s.id == snapshot_id)
            .cloned()
            .ok_or_else(|| SaveWarpError::SnapshotNotFound(snapshot_id.to_string()))?;

        let save_path = self.data.games[game_idx].save_path.clone();
        let archive_path = self
            .game_archive_dir(game_id)
            .join(&target_snap.archive_filename);
        if !archive_path.exists() {
            return Err(SaveWarpError::SnapshotNotFound(format!(
                "archive file missing: {}",
                archive_path.display()
            )));
        }

        // Step 1: Always take an automatic safety backup of the live save before modifying anything!
        let safety_snapshot = if save_path.exists() {
            match self.create_snapshot(
                game_id,
                format!("Safety Before '{}'", target_snap.label),
                "Automatic pre-restore protection — restore this anytime to undo.",
                SnapshotTrigger::PreRestoreSafety,
                false,
                true,
            ) {
                Ok(BackupOutcome::Created(s)) => Some(s),
                _ => None,
            }
        } else {
            None
        };

        // Step 2: Extract zip into a staging directory first to guarantee archive integrity.
        let staging_dir = self
            .root_dir
            .join("staging")
            .join(format!("restore-{}", Utc::now().timestamp_millis()));
        fs::create_dir_all(&staging_dir)?;

        let extracted_files = extract_zip_to_dir(&archive_path, &staging_dir)?;

        // Step 3: Clean target save path and copy verified restored files into place.
        if save_path.is_file() {
            // Single-file save restoration
            let restored_file = WalkDir::new(&staging_dir)
                .into_iter()
                .filter_map(|e| e.ok())
                .find(|e| e.file_type().is_file())
                .map(|e| e.into_path());
            if let Some(src) = restored_file {
                fs::copy(src, &save_path)?;
            }
        } else {
            if save_path.exists() {
                clear_directory_contents(&save_path)?;
            } else {
                fs::create_dir_all(&save_path)?;
            }
            copy_dir_recursive(&staging_dir, &save_path)?;
        }

        let _ = fs::remove_dir_all(&staging_dir);

        // Update cached hash so Auto-Watch knows the restored state matches this snapshot
        if let Some(game) = self.data.games.iter_mut().find(|g| g.id == game_id) {
            game.last_hash = Some(target_snap.sha256.clone());
        }
        self.save_metadata()?;

        Ok(RestoreOutcome {
            restored_label: target_snap.label,
            restored_files: extracted_files,
            safety_snapshot,
        })
    }

    /// Toggle the Star/Pin status on a snapshot (pinned snapshots are never auto-pruned).
    pub fn toggle_pin(&mut self, game_id: &str, snapshot_id: &str) -> Result<bool> {
        let game = self
            .data
            .games
            .iter_mut()
            .find(|g| g.id == game_id)
            .ok_or_else(|| SaveWarpError::GameNotFound(game_id.to_string()))?;
        let snap = game
            .snapshots
            .iter_mut()
            .find(|s| s.id == snapshot_id)
            .ok_or_else(|| SaveWarpError::SnapshotNotFound(snapshot_id.to_string()))?;
        snap.pinned = !snap.pinned;
        let new_state = snap.pinned;
        self.save_metadata()?;
        Ok(new_state)
    }

    /// Delete a specific snapshot from disk and metadata.
    pub fn delete_snapshot(&mut self, game_id: &str, snapshot_id: &str) -> Result<()> {
        let game = self
            .data
            .games
            .iter_mut()
            .find(|g| g.id == game_id)
            .ok_or_else(|| SaveWarpError::GameNotFound(game_id.to_string()))?;
        let pos = game
            .snapshots
            .iter()
            .position(|s| s.id == snapshot_id)
            .ok_or_else(|| SaveWarpError::SnapshotNotFound(snapshot_id.to_string()))?;
        let snap = game.snapshots.remove(pos);
        let path = self.game_archive_dir(game_id).join(&snap.archive_filename);
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        self.save_metadata()
    }

    /// Export a snapshot `.zip` to any destination path (great for moving saves to a new PC!).
    pub fn export_snapshot<P: AsRef<Path>>(
        &self,
        game_id: &str,
        snapshot_id: &str,
        dest: P,
    ) -> Result<u64> {
        let game = self
            .get_game(game_id)
            .ok_or_else(|| SaveWarpError::GameNotFound(game_id.to_string()))?;
        let snap = game
            .snapshots
            .iter()
            .find(|s| s.id == snapshot_id)
            .ok_or_else(|| SaveWarpError::SnapshotNotFound(snapshot_id.to_string()))?;
        let src = self.game_archive_dir(game_id).join(&snap.archive_filename);
        let bytes = fs::copy(src, dest)?;
        Ok(bytes)
    }

    /// Total vault disk footprint across all tracked games.
    pub fn total_vault_bytes(&self) -> u64 {
        self.data.games.iter().map(|g| g.total_vault_bytes()).sum()
    }

    /// Total number of snapshots stored across all games.
    pub fn total_snapshots(&self) -> usize {
        self.data.games.iter().map(|g| g.snapshots.len()).sum()
    }

    /// Populate a realistic, safe sandboxed demo environment inside the vault so first-time
    /// gamers can try Time-Warp Restore, Pinning, and Auto-Backup with zero risk to real saves.
    pub fn setup_demo_showcase(&mut self) -> Result<String> {
        let demo_root = self.root_dir.join("demo-saves");
        fs::create_dir_all(&demo_root)?;

        type DemoCheckpoint = (&'static str, &'static str, bool, i64, &'static str);
        type DemoGameSpec = (&'static str, &'static str, &'static [DemoCheckpoint]);

        let specs: &[DemoGameSpec] = &[
            (
                "Elden Ring",
                "Soulslike RPG",
                &[
                    (
                        "Fresh Character — Limgrave",
                        "Starting Vagabond build, Level 14",
                        false,
                        -185,
                        "ER0000.sl2:level=14;runes=4200;zone=Limgrave;bosses=0\n",
                    ),
                    (
                        "Stormveil Castle Cleared",
                        "Defeated Godrick the Grafted, Great Rune active",
                        true,
                        -92,
                        "ER0000.sl2:level=42;runes=38500;zone=Liurnia;bosses=2\n",
                    ),
                    (
                        "Before Malenia Boss Fight",
                        "Level 128 Dex/Bleed build — pinned before Haligtree!",
                        true,
                        -18,
                        "ER0000.sl2:level=128;runes=195000;zone=Haligtree;bosses=11\n",
                    ),
                    (
                        "Auto Checkpoint — Elphael Grace",
                        "Auto-saved right before entering fog gate",
                        false,
                        -3,
                        "ER0000.sl2:level=129;runes=214800;zone=Elphael_FogGate;bosses=11\n",
                    ),
                ],
            ),
            (
                "Minecraft — Survival Realm",
                "Sandbox",
                &[
                    (
                        "Before Nether Expedition",
                        "Full Diamond Armor + Enchanted Pickaxe",
                        true,
                        -140,
                        "level.dat:day=48;diamonds=32;biome=Overworld_Base\n",
                    ),
                    (
                        "Castle Redstone Expansion",
                        "Finished automated iron farm and storage hall",
                        false,
                        -12,
                        "level.dat:day=74;diamonds=89;biome=Mountain_Castle\n",
                    ),
                ],
            ),
            (
                "Cyberpunk 2077",
                "Open World RPG",
                &[(
                    "Point of No Return — Nocturne Op55N1",
                    "Pinned to replay all endings!",
                    true,
                    -65,
                    "sav.dat:street_cred=50;eddies=482000;quest=Nocturne_Op55N1\n",
                )],
            ),
            (
                "Hollow Knight",
                "Metroidvania",
                &[(
                    "112% Steel Soul — Before Radiance",
                    "Pure Nail + Unbreakable Strength equipped",
                    true,
                    -34,
                    "user1.dat:geo=18400;completion=112;mode=SteelSoul\n",
                )],
            ),
        ];

        let mut first_id = String::new();
        for (name, category, checkpoints) in specs {
            let id = slugify(name);
            if first_id.is_empty() {
                first_id = id.clone();
            }
            if self.get_game(&id).is_some() {
                continue;
            }
            let folder = demo_root.join(&id);
            fs::create_dir_all(&folder)?;
            self.add_game(*name, folder.clone(), *category, true, 10, 25)?;

            for (idx, (label, note, pinned, mins_ago, payload)) in checkpoints.iter().enumerate() {
                // Write realistic multi-file save payload (~16 KB of compressible binary/text)
                let repeated = payload.repeat(240);
                fs::write(folder.join("save_slot_01.sav"), &repeated)?;
                fs::write(
                    folder.join("profile_meta.json"),
                    format!(
                        "{{\"game\":\"{name}\",\"checkpoint\":\"{label}\",\"revision\":{}}}",
                        idx + 1
                    ),
                )?;

                let trigger = if label.starts_with("Auto") {
                    SnapshotTrigger::AutoWatch
                } else {
                    SnapshotTrigger::Manual
                };

                if let Ok(BackupOutcome::Created(mut snap)) =
                    self.create_snapshot(&id, *label, *note, trigger, *pinned, false)
                {
                    let backdated = Utc::now() + Duration::minutes(*mins_ago);
                    snap.created_at = backdated;
                    if let Some(game) = self.data.games.iter_mut().find(|g| g.id == id) {
                        if let Some(stored) = game.snapshots.iter_mut().find(|s| s.id == snap.id) {
                            stored.created_at = backdated;
                        }
                        game.last_backup_at = game.snapshots.first().map(|s| s.created_at);
                    }
                }
            }
        }

        self.save_metadata()?;
        Ok(first_id)
    }

    fn game_archive_dir(&self, game_id: &str) -> PathBuf {
        self.root_dir.join("archives").join(game_id)
    }

    fn prune_game_snapshots(&mut self, game_idx: usize) -> Result<()> {
        let game_id = self.data.games[game_idx].id.clone();
        let max_unpinned = self.data.games[game_idx].max_unpinned;

        let mut unpinned_seen = 0usize;
        let mut to_remove_indices = Vec::new();
        for (i, snap) in self.data.games[game_idx].snapshots.iter().enumerate() {
            if !snap.pinned {
                unpinned_seen += 1;
                if unpinned_seen > max_unpinned {
                    to_remove_indices.push(i);
                }
            }
        }

        for idx in to_remove_indices.into_iter().rev() {
            let removed = self.data.games[game_idx].snapshots.remove(idx);
            let p = self
                .game_archive_dir(&game_id)
                .join(&removed.archive_filename);
            if p.exists() {
                let _ = fs::remove_file(p);
            }
        }
        Ok(())
    }

    fn save_metadata(&self) -> Result<()> {
        let meta_path = self.root_dir.join("vault.json");
        let tmp_path = self.root_dir.join("vault.json.tmp");
        let json = serde_json::to_string_pretty(&self.data)?;
        {
            let mut f = fs::File::create(&tmp_path)?;
            f.write_all(json.as_bytes())?;
            f.sync_all()?;
        }
        if meta_path.exists() {
            let _ = fs::remove_file(&meta_path);
        }
        fs::rename(&tmp_path, &meta_path)?;
        Ok(())
    }
}

/// Deterministically hash every file under `path` (sorted relative paths + bytes) with SHA-256.
pub fn compute_path_fingerprint(path: &Path) -> Result<(String, usize, u64)> {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    if path.is_file() {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "save.dat".into());
        files.push((name, path.to_path_buf()));
    } else {
        for entry in WalkDir::new(path).into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file() {
                let rel = entry
                    .path()
                    .strip_prefix(path)
                    .unwrap_or(entry.path())
                    .to_string_lossy()
                    .replace('\\', "/");
                files.push((rel, entry.into_path()));
            }
        }
    }

    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = Sha256::new();
    let mut total_bytes = 0u64;
    let mut buf = [0u8; 64 * 1024];

    for (rel, full) in &files {
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        let mut f = fs::File::open(full)?;
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            total_bytes += n as u64;
        }
        hasher.update([0xFFu8]);
    }

    let digest = hasher.finalize();
    let hex = digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    Ok((hex, files.len(), total_bytes))
}

fn compress_path_to_zip(src: &Path, dst_zip: &Path) -> Result<u64> {
    let tmp_zip = dst_zip.with_extension("zip.tmp");
    let file = fs::File::create(&tmp_zip)?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644);

    let mut buf = [0u8; 64 * 1024];

    if src.is_file() {
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "save.dat".into());
        writer.start_file(name, options)?;
        let mut f = fs::File::open(src)?;
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n])?;
        }
    } else {
        for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
            let p = entry.path();
            if p == src {
                continue;
            }
            let rel = p
                .strip_prefix(src)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/");

            if entry.file_type().is_dir() {
                writer.add_directory(rel, options)?;
            } else if entry.file_type().is_file() {
                writer.start_file(rel, options)?;
                let mut f = fs::File::open(p)?;
                loop {
                    let n = f.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    writer.write_all(&buf[..n])?;
                }
            }
        }
    }

    writer.finish()?;
    if dst_zip.exists() {
        let _ = fs::remove_file(dst_zip);
    }
    fs::rename(&tmp_zip, dst_zip)?;
    Ok(fs::metadata(dst_zip)?.len())
}

fn extract_zip_to_dir(zip_path: &Path, target_dir: &Path) -> Result<usize> {
    let f = fs::File::open(zip_path)?;
    let mut archive = ZipArchive::new(f)?;
    let mut extracted = 0usize;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let out_path = target_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = fs::File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out)?;
            extracted += 1;
        }
    }
    Ok(extracted)
}

fn clear_directory_contents(dir: &Path) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() {
            fs::remove_dir_all(p)?;
        } else {
            fs::remove_file(p)?;
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
        let p = entry.path();
        let rel = p.strip_prefix(src).unwrap_or(p);
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target)?;
        } else if entry.file_type().is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(p, target)?;
        }
    }
    Ok(())
}
