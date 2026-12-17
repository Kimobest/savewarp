use crate::model::{BackupOutcome, SnapshotTrigger};
use crate::vault::Vault;
use chrono::Utc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Notification emitted when the background watcher creates an automatic checkpoint.
#[derive(Debug, Clone)]
pub struct WatchNotification {
    pub game_name: String,
    pub snapshot_label: String,
}

/// Lightweight background Auto-Backup watcher (near-zero CPU usage while gaming).
pub struct AutoWatcher {
    stop_flag: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl AutoWatcher {
    pub fn spawn(vault: Arc<Mutex<Vault>>, tx: mpsc::Sender<WatchNotification>) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);

        let handle = thread::spawn(move || {
            let mut tick_secs = 0u64;
            while !stop_clone.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_secs(1));
                tick_secs += 1;

                // Poll every 15 seconds so CPU usage stays effectively 0.0%
                if !tick_secs.is_multiple_of(15) {
                    continue;
                }

                let due_games: Vec<(String, String)> = {
                    let Ok(v) = vault.lock() else { continue };
                    if !v.data().global_watch_enabled {
                        continue;
                    }
                    let now = Utc::now();
                    v.games()
                        .iter()
                        .filter(|g| g.auto_watch && g.save_path_exists())
                        .filter(|g| match g.last_backup_at {
                            None => true,
                            Some(last) => {
                                now.signed_duration_since(last).num_seconds()
                                    >= (g.interval_minutes as i64 * 60)
                            }
                        })
                        .map(|g| (g.id.clone(), g.name.clone()))
                        .collect()
                };

                for (game_id, game_name) in due_games {
                    if stop_clone.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(mut v) = vault.lock() else { break };
                    if let Ok(BackupOutcome::Created(snap)) = v.create_snapshot(
                        &game_id,
                        "",
                        "Captured automatically when save changes were detected.",
                        SnapshotTrigger::AutoWatch,
                        false,
                        true,
                    ) {
                        let _ = tx.send(WatchNotification {
                            game_name,
                            snapshot_label: snap.label,
                        });
                    }
                }
            }
        });

        Self {
            stop_flag,
            handle: Some(handle),
        }
    }
}

impl Drop for AutoWatcher {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
