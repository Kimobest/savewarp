use savewarp::{BackupOutcome, SnapshotTrigger, Vault};
use std::fs;
use tempfile::tempdir;

#[test]
fn test_snapshot_dedup_and_crash_safe_restore_with_safety_backup() {
    let tmp = tempdir().unwrap();
    let vault_dir = tmp.path().join("vault");
    let game_dir = tmp.path().join("elden-save");
    fs::create_dir_all(&game_dir).unwrap();

    fs::write(game_dir.join("ER0000.sl2"), b"state-v1-before-boss").unwrap();

    let mut vault = Vault::open(&vault_dir).unwrap();
    let game = vault
        .add_game("Elden Ring", game_dir.clone(), "RPG", true, 10, 5)
        .unwrap();

    // 1. First backup succeeds
    let first = vault
        .create_snapshot(
            &game.id,
            "Before Boss",
            "Level 90",
            SnapshotTrigger::Manual,
            true,
            true,
        )
        .unwrap();
    let snap1 = match first {
        BackupOutcome::Created(s) => s,
        BackupOutcome::SkippedUnchanged => panic!("expected first snapshot to be created"),
    };
    assert_eq!(snap1.file_count, 1);

    // 2. Identical save with skip_if_unchanged=true is deduplicated via SHA-256
    let dup = vault
        .create_snapshot(
            &game.id,
            "Auto",
            "",
            SnapshotTrigger::AutoWatch,
            false,
            true,
        )
        .unwrap();
    assert!(matches!(dup, BackupOutcome::SkippedUnchanged));

    // 3. Game saves new corrupted/unwanted progress + an extra file
    fs::write(
        game_dir.join("ER0000.sl2"),
        b"state-v2-accidentally-lost-runes",
    )
    .unwrap();
    fs::write(game_dir.join("extra_temp.dat"), b"junk").unwrap();

    // 4. Time-warp restore back to snap1 -> MUST auto-create a Safety Backup of v2 first!
    let restored = vault.restore_snapshot(&game.id, &snap1.id).unwrap();
    assert_eq!(restored.restored_label, "Before Boss");
    assert!(restored.safety_snapshot.is_some());

    // Live save folder is cleanly restored to v1 and junk file is gone
    let live_content = fs::read(game_dir.join("ER0000.sl2")).unwrap();
    assert_eq!(live_content, b"state-v1-before-boss");
    assert!(!game_dir.join("extra_temp.dat").exists());

    // 5. Undo the restore by warping to the automatic Safety Backup!
    let safety = restored.safety_snapshot.unwrap();
    vault.restore_snapshot(&game.id, &safety.id).unwrap();
    let undone = fs::read(game_dir.join("ER0000.sl2")).unwrap();
    assert_eq!(undone, b"state-v2-accidentally-lost-runes");
}

#[test]
fn test_auto_prune_protects_pinned_checkpoints_and_export_works() {
    let tmp = tempdir().unwrap();
    let vault_dir = tmp.path().join("vault");
    let game_dir = tmp.path().join("mc-world");
    fs::create_dir_all(&game_dir).unwrap();

    let mut vault = Vault::open(&vault_dir).unwrap();
    // Keep at most 3 unpinned snapshots
    let game = vault
        .add_game("Minecraft", game_dir.clone(), "Sandbox", true, 5, 3)
        .unwrap();

    // Create 1 pinned milestone first
    fs::write(game_dir.join("level.dat"), b"day-1-milestone").unwrap();
    let pinned_snap = match vault
        .create_snapshot(
            &game.id,
            "Day 1 Pinned",
            "",
            SnapshotTrigger::Manual,
            true,
            false,
        )
        .unwrap()
    {
        BackupOutcome::Created(s) => s,
        _ => panic!("expected created"),
    };

    // Create 5 unpinned auto snapshots -> oldest 2 unpinned must be pruned, pinned stays safe!
    for day in 2..=6 {
        fs::write(game_dir.join("level.dat"), format!("day-{day}-progress")).unwrap();
        vault
            .create_snapshot(
                &game.id,
                format!("Day {day}"),
                "",
                SnapshotTrigger::AutoWatch,
                false,
                false,
            )
            .unwrap();
    }

    let g = vault.get_game(&game.id).unwrap();
    assert_eq!(g.snapshots.len(), 4); // 1 pinned + 3 newest unpinned
    assert!(g
        .snapshots
        .iter()
        .any(|s| s.id == pinned_snap.id && s.pinned));

    // Export pinned snapshot to a portable zip
    let export_zip = tmp.path().join("portable-mc.zip");
    let bytes = vault
        .export_snapshot(&game.id, &pinned_snap.id, &export_zip)
        .unwrap();
    assert!(bytes > 30);
    assert!(export_zip.exists());
}

#[test]
fn test_demo_showcase_populates_four_games() {
    let tmp = tempdir().unwrap();
    let mut vault = Vault::open(tmp.path()).unwrap();
    let first = vault.setup_demo_showcase().unwrap();
    assert_eq!(first, "elden-ring");
    assert_eq!(vault.games().len(), 4);
    assert!(vault.total_snapshots() >= 8);
}
