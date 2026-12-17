use crate::model::{
    format_bytes, format_exact_time, format_relative_time, BackupOutcome, GameProfile, Snapshot,
    SnapshotTrigger,
};
use crate::presets::{scan_known_games, GamePreset};
use crate::vault::Vault;
use crate::watcher::{AutoWatcher, WatchNotification};
use eframe::egui::{
    self, Align, Color32, ColorImage, CornerRadius, FontId, Frame, Layout, Margin, RichText,
    Stroke, TextureHandle, TextureOptions, Vec2,
};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const ICON_PNG: &[u8] = include_bytes!("../assets/icon-64.png");

// Obsidian-Gaming Palette (matches SaveWarp Logo & Banner)
const BG_DARK: Color32 = Color32::from_rgb(13, 16, 27);
const BG_SIDEBAR: Color32 = Color32::from_rgb(18, 22, 37);
const BG_CARD: Color32 = Color32::from_rgb(24, 30, 50);
const BG_INPUT: Color32 = Color32::from_rgb(15, 19, 32);
const BORDER: Color32 = Color32::from_rgb(41, 51, 82);
const VIOLET: Color32 = Color32::from_rgb(139, 92, 246);
const VIOLET_DARK: Color32 = Color32::from_rgb(76, 46, 150);
const AMBER: Color32 = Color32::from_rgb(245, 158, 11);
const AMBER_DARK: Color32 = Color32::from_rgb(120, 74, 12);
const EMERALD: Color32 = Color32::from_rgb(16, 185, 129);
const CYAN: Color32 = Color32::from_rgb(6, 182, 212);
const RED: Color32 = Color32::from_rgb(239, 68, 68);
const TEXT_WHITE: Color32 = Color32::from_rgb(241, 245, 249);
const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);
const TEXT_DIM: Color32 = Color32::from_rgb(100, 116, 139);

#[derive(Clone)]
struct Toast {
    message: String,
    color: Color32,
    created: Instant,
}

/// Decode the embedded SaveWarp icon PNG into `eframe::egui::IconData` for the OS window & taskbar.
pub fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(ICON_PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width: w,
        height: h,
    })
}

pub struct SaveWarpApp {
    vault: Arc<Mutex<Vault>>,
    _watcher: AutoWatcher,
    watch_rx: mpsc::Receiver<WatchNotification>,
    logo_tex: Option<TextureHandle>,

    // Selection & Filters
    selected_game_id: Option<String>,
    pinned_only: bool,
    search_filter: String,
    show_game_settings: bool,

    // Quick Checkpoint Form
    new_label: String,
    new_note: String,
    new_pinned: bool,

    // Modals
    show_add_modal: bool,
    add_name: String,
    add_category: String,
    add_path: String,
    add_auto_watch: bool,
    add_interval_mins: u32,
    add_max_unpinned: usize,

    show_scan_modal: bool,
    scanned_presets: Vec<GamePreset>,
    scan_only_detected: bool,

    confirm_restore: Option<(String, String, String)>, // (game_id, snap_id, label)
    confirm_remove_game: Option<(String, String)>,     // (game_id, game_name)
    remove_delete_archives: bool,

    toast: Option<Toast>,
    screenshot_out: Option<PathBuf>,
    frames_rendered: u32,
}

impl SaveWarpApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        vault: Vault,
        screenshot_out: Option<PathBuf>,
    ) -> Self {
        apply_gaming_theme(&cc.egui_ctx);

        let logo_tex = load_logo_texture(&cc.egui_ctx);
        let initial_selected = vault.games().first().map(|g| g.id.clone());

        let vault_arc = Arc::new(Mutex::new(vault));
        let (tx, rx) = mpsc::channel();
        let watcher = AutoWatcher::spawn(Arc::clone(&vault_arc), tx);

        Self {
            vault: vault_arc,
            _watcher: watcher,
            watch_rx: rx,
            logo_tex,
            selected_game_id: initial_selected,
            pinned_only: false,
            search_filter: String::new(),
            show_game_settings: false,
            new_label: String::new(),
            new_note: String::new(),
            new_pinned: false,
            show_add_modal: false,
            add_name: String::new(),
            add_category: "RPG".to_string(),
            add_path: String::new(),
            add_auto_watch: true,
            add_interval_mins: 10,
            add_max_unpinned: 25,
            show_scan_modal: false,
            scanned_presets: Vec::new(),
            scan_only_detected: true,
            confirm_restore: None,
            confirm_remove_game: None,
            remove_delete_archives: false,
            toast: None,
            screenshot_out,
            frames_rendered: 0,
        }
    }

    fn notify(&mut self, msg: impl Into<String>, color: Color32) {
        self.toast = Some(Toast {
            message: msg.into(),
            color,
            created: Instant::now(),
        });
    }

    fn poll_watcher_events(&mut self) {
        while let Ok(ev) = self.watch_rx.try_recv() {
            self.notify(
                format!("Auto-saved '{}' -> {}", ev.game_name, ev.snapshot_label),
                EMERALD,
            );
        }
        if let Some(t) = &self.toast {
            if t.created.elapsed() > Duration::from_secs(6) {
                self.toast = None;
            }
        }
    }

    fn draw_top_bar(&mut self, ctx: &egui::Context) {
        let (game_count, snap_count, total_bytes, global_watch) = {
            let v = self.vault.lock().unwrap();
            (
                v.games().len(),
                v.total_snapshots(),
                v.total_vault_bytes(),
                v.data().global_watch_enabled,
            )
        };

        egui::TopBottomPanel::top("top_bar")
            .frame(
                Frame::new()
                    .fill(BG_SIDEBAR)
                    .inner_margin(Margin::symmetric(18, 12))
                    .stroke(stroke(1.0, BORDER)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.logo_tex {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::splat(34.0))
                                .corner_radius(CornerRadius::same(8)),
                        );
                        ui.add_space(6.0);
                    }
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("SAVEWARP")
                                    .size(18.0)
                                    .strong()
                                    .color(TEXT_WHITE),
                            );
                            ui.label(
                                RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                    .size(11.5)
                                    .color(AMBER),
                            );
                        });
                        ui.label(
                            RichText::new("Time Machine & Auto-Backup for PC Game Saves")
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Global Auto-Watch switch
                        let (btn_text, btn_bg, btn_fg) = if global_watch {
                            ("Auto-Watch: ON", Color32::from_rgb(16, 70, 52), EMERALD)
                        } else {
                            ("Auto-Watch: Paused", BG_CARD, TEXT_MUTED)
                        };
                        let watch_btn = egui::Button::new(
                            RichText::new(btn_text).size(12.5).strong().color(btn_fg),
                        )
                        .fill(btn_bg)
                        .stroke(stroke(1.0, btn_fg))
                        .corner_radius(CornerRadius::same(16));
                        if ui.add(watch_btn).clicked() {
                            if let Ok(mut v) = self.vault.lock() {
                                let _ = v.set_global_watch(!global_watch);
                            }
                            self.notify(
                                if !global_watch {
                                    "Background Auto-Watch resumed."
                                } else {
                                    "Background Auto-Watch paused."
                                },
                                CYAN,
                            );
                        }

                        ui.add_space(14.0);
                        stat_pill(ui, "VAULT", &format_bytes(total_bytes), AMBER);
                        stat_pill(ui, "SAVES", &snap_count.to_string(), CYAN);
                        stat_pill(ui, "GAMES", &game_count.to_string(), VIOLET);
                    });
                });
            });
    }

    fn draw_sidebar(&mut self, ctx: &egui::Context) {
        let games_snapshot: Vec<GameProfile> = {
            let v = self.vault.lock().unwrap();
            v.games().to_vec()
        };

        egui::SidePanel::left("sidebar")
            .exact_width(270.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(BG_SIDEBAR)
                    .inner_margin(Margin::symmetric(14, 14))
                    .stroke(stroke(1.0, BORDER)),
            )
            .show(ctx, |ui| {
                // Primary actions
                let add_btn = egui::Button::new(
                    RichText::new("+ Add Game Folder")
                        .size(13.5)
                        .strong()
                        .color(TEXT_WHITE),
                )
                .fill(VIOLET)
                .corner_radius(CornerRadius::same(8))
                .min_size(Vec2::new(ui.available_width(), 36.0));
                if ui.add(add_btn).clicked() {
                    self.show_add_modal = true;
                }

                ui.add_space(8.0);

                let scan_btn = egui::Button::new(
                    RichText::new("Scan Installed Games")
                        .size(13.0)
                        .strong()
                        .color(AMBER),
                )
                .fill(BG_CARD)
                .stroke(stroke(1.0, AMBER_DARK))
                .corner_radius(CornerRadius::same(8))
                .min_size(Vec2::new(ui.available_width(), 34.0));
                if ui.add(scan_btn).clicked() {
                    self.scanned_presets = scan_known_games();
                    self.show_scan_modal = true;
                }

                ui.add_space(14.0);
                ui.label(
                    RichText::new(format!("YOUR GAMES ({})", games_snapshot.len()))
                        .size(11.0)
                        .strong()
                        .color(TEXT_DIM),
                );
                ui.add_space(8.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if games_snapshot.is_empty() {
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new(
                                    "No games tracked yet.\n\nClick 'Scan Installed Games' or 'Add Game Folder' above — or load the Safe Demo Vault!",
                                )
                                .size(12.5)
                                .color(TEXT_MUTED),
                            );
                            ui.add_space(14.0);
                            let demo_btn = egui::Button::new(
                                RichText::new("Load Safe Demo Games")
                                    .size(12.5)
                                    .strong()
                                    .color(CYAN),
                            )
                            .fill(BG_CARD)
                            .stroke(stroke(1.0, CYAN))
                            .corner_radius(CornerRadius::same(8))
                            .min_size(Vec2::new(ui.available_width(), 32.0));
                            if ui.add(demo_btn).clicked() {
                                self.trigger_demo_setup();
                            }
                            return;
                        }

                        for game in &games_snapshot {
                            let is_sel = self.selected_game_id.as_deref() == Some(&game.id);
                            let fill = if is_sel {
                                Color32::from_rgb(33, 40, 68)
                            } else {
                                BG_CARD
                            };
                            let card_stroke = if is_sel {
                                stroke(1.5, VIOLET)
                            } else {
                                stroke(1.0, BORDER)
                            };

                            let resp = Frame::new()
                                .fill(fill)
                                .stroke(card_stroke)
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let dot_col = if !game.save_path_exists() {
                                            RED
                                        } else if game.auto_watch {
                                            EMERALD
                                        } else {
                                            TEXT_DIM
                                        };
                                        let (dot_rect, _) = ui.allocate_exact_size(
                                            Vec2::splat(9.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dot_rect.center(), 4.0, dot_col);
                                        ui.label(
                                            RichText::new(&game.name)
                                                .size(13.5)
                                                .strong()
                                                .color(TEXT_WHITE),
                                        );
                                    });
                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&game.category)
                                                .size(11.0)
                                                .color(VIOLET),
                                        );
                                        ui.label(
                                            RichText::new("•").size(11.0).color(TEXT_DIM),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} saves",
                                                game.snapshots.len()
                                            ))
                                            .size(11.0)
                                            .color(TEXT_MUTED),
                                        );
                                        if let Some(last) = game.last_backup_at {
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(format_relative_time(last))
                                                            .size(10.5)
                                                            .color(TEXT_DIM),
                                                    );
                                                },
                                            );
                                        }
                                    });
                                })
                                .response
                                .interact(egui::Sense::click());

                            if resp.clicked() {
                                self.selected_game_id = Some(game.id.clone());
                                self.show_game_settings = false;
                            }
                            ui.add_space(8.0);
                        }
                    });
            });
    }

    fn draw_main_panel(&mut self, ctx: &egui::Context) {
        let selected_game: Option<GameProfile> = {
            let v = self.vault.lock().unwrap();
            self.selected_game_id
                .as_deref()
                .and_then(|id| v.get_game(id).cloned())
        };

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG_DARK)
                    .inner_margin(Margin::symmetric(22, 18)),
            )
            .show(ctx, |ui| {
                // Toast banner if active
                if let Some(toast) = self.toast.clone() {
                    Frame::new()
                        .fill(Color32::from_rgb(22, 32, 52))
                        .stroke(stroke(1.2, toast.color))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(14, 9))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&toast.message)
                                        .size(13.0)
                                        .strong()
                                        .color(toast.color),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Dismiss").clicked() {
                                        self.toast = None;
                                    }
                                });
                            });
                        });
                    ui.add_space(12.0);
                }

                let Some(game) = selected_game else {
                    self.draw_welcome_screen(ui);
                    return;
                };

                self.draw_game_header(ui, &game);
                ui.add_space(12.0);
                self.draw_quick_backup_bar(ui, &game);
                ui.add_space(16.0);
                self.draw_snapshot_timeline(ui, &game);
            });
    }

    fn draw_welcome_screen(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(44.0);
            if let Some(tex) = &self.logo_tex {
                ui.add(
                    egui::Image::new(tex)
                        .fit_to_exact_size(Vec2::splat(88.0))
                        .corner_radius(CornerRadius::same(18)),
                );
                ui.add_space(16.0);
            }
            ui.label(
                RichText::new("Never Lose a Game Save Again")
                    .size(28.0)
                    .strong()
                    .color(TEXT_WHITE),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Automatic time-machine checkpoints, SHA-256 deduplication, and 1-click crash-safe restore for every PC game.",
                )
                .size(14.0)
                .color(TEXT_MUTED),
            );
            ui.add_space(28.0);

            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 560.0).max(0.0) / 2.0);
                let b1 = egui::Button::new(
                    RichText::new("Scan Installed Games")
                        .size(14.0)
                        .strong()
                        .color(TEXT_WHITE),
                )
                .fill(VIOLET)
                .corner_radius(CornerRadius::same(10))
                .min_size(Vec2::new(180.0, 44.0));
                if ui.add(b1).clicked() {
                    self.scanned_presets = scan_known_games();
                    self.show_scan_modal = true;
                }

                ui.add_space(12.0);
                let b2 = egui::Button::new(
                    RichText::new("+ Add Custom Folder")
                        .size(14.0)
                        .strong()
                        .color(AMBER),
                )
                .fill(BG_CARD)
                .stroke(stroke(1.2, AMBER))
                .corner_radius(CornerRadius::same(10))
                .min_size(Vec2::new(175.0, 44.0));
                if ui.add(b2).clicked() {
                    self.show_add_modal = true;
                }

                ui.add_space(12.0);
                let b3 = egui::Button::new(
                    RichText::new("Try Safe Demo Vault")
                        .size(14.0)
                        .strong()
                        .color(CYAN),
                )
                .fill(BG_CARD)
                .stroke(stroke(1.2, CYAN))
                .corner_radius(CornerRadius::same(10))
                .min_size(Vec2::new(175.0, 44.0));
                if ui.add(b3).clicked() {
                    self.trigger_demo_setup();
                }
            });
        });
    }

    fn draw_game_header(&mut self, ui: &mut egui::Ui, game: &GameProfile) {
        Frame::new()
            .fill(BG_CARD)
            .stroke(stroke(1.0, BORDER))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&game.name)
                                    .size(21.0)
                                    .strong()
                                    .color(TEXT_WHITE),
                            );
                            badge(ui, &game.category.to_uppercase(), VIOLET_DARK, TEXT_WHITE);
                            if game.auto_watch {
                                badge(
                                    ui,
                                    &format!("AUTO {}m", game.interval_minutes),
                                    Color32::from_rgb(16, 70, 52),
                                    EMERALD,
                                );
                            }
                        });
                        ui.add_space(4.0);
                        let path_str = game.save_path.to_string_lossy();
                        let path_col = if game.save_path_exists() {
                            TEXT_MUTED
                        } else {
                            RED
                        };
                        ui.label(
                            RichText::new(format!(
                                "Save Path: {}  •  {} checkpoints ({} pinned)  •  Vault: {}",
                                path_str,
                                game.snapshots.len(),
                                game.pinned_count(),
                                format_bytes(game.total_vault_bytes())
                            ))
                            .size(12.0)
                            .color(path_col),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Remove").size(12.0).color(RED))
                                    .fill(BG_INPUT)
                                    .stroke(stroke(1.0, Color32::from_rgb(90, 35, 42)))
                                    .corner_radius(CornerRadius::same(7)),
                            )
                            .clicked()
                        {
                            self.confirm_remove_game = Some((game.id.clone(), game.name.clone()));
                            self.remove_delete_archives = false;
                        }

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Settings").size(12.0).color(TEXT_WHITE),
                                )
                                .fill(BG_INPUT)
                                .stroke(stroke(1.0, BORDER))
                                .corner_radius(CornerRadius::same(7)),
                            )
                            .clicked()
                        {
                            self.show_game_settings = !self.show_game_settings;
                        }

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Open Folder").size(12.0).color(CYAN),
                                )
                                .fill(BG_INPUT)
                                .stroke(stroke(1.0, BORDER))
                                .corner_radius(CornerRadius::same(7)),
                            )
                            .clicked()
                        {
                            if let Err(e) = open::that(&game.save_path) {
                                self.notify(format!("Could not open folder: {e}"), RED);
                            }
                        }
                    });
                });

                if self.show_game_settings {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);
                    let mut auto_watch = game.auto_watch;
                    let mut interval = game.interval_minutes;
                    let mut max_keep = game.max_unpinned;
                    let mut changed = false;

                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(&mut auto_watch, "Enable Auto-Backup while playing")
                            .changed()
                        {
                            changed = true;
                        }
                        ui.add_space(16.0);
                        ui.label(RichText::new("Check every (mins):").color(TEXT_MUTED));
                        if ui
                            .add(egui::DragValue::new(&mut interval).range(1..=120))
                            .changed()
                        {
                            changed = true;
                        }
                        ui.add_space(16.0);
                        ui.label(RichText::new("Keep unpinned:").color(TEXT_MUTED));
                        if ui
                            .add(egui::DragValue::new(&mut max_keep).range(3..=100))
                            .changed()
                        {
                            changed = true;
                        }
                    });

                    if changed {
                        if let Ok(mut v) = self.vault.lock() {
                            let _ =
                                v.update_game_settings(&game.id, auto_watch, interval, max_keep);
                        }
                    }
                }
            });
    }

    fn draw_quick_backup_bar(&mut self, ui: &mut egui::Ui, game: &GameProfile) {
        Frame::new()
            .fill(Color32::from_rgb(20, 25, 44))
            .stroke(stroke(1.2, VIOLET_DARK))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("New Checkpoint:")
                            .size(13.0)
                            .strong()
                            .color(TEXT_WHITE),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_label)
                            .desired_width((ui.available_width() - 270.0).max(160.0))
                            .hint_text("e.g. Before Final Boss, Rich Base Build, Pre-Mods..."),
                    );
                    ui.checkbox(&mut self.new_pinned, RichText::new("★ Pin").color(AMBER));

                    let save_btn = egui::Button::new(
                        RichText::new("Save Checkpoint Now")
                            .size(13.5)
                            .strong()
                            .color(TEXT_WHITE),
                    )
                    .fill(VIOLET)
                    .corner_radius(CornerRadius::same(8))
                    .min_size(Vec2::new(165.0, 32.0));

                    if ui.add(save_btn).clicked() {
                        let res = {
                            let mut v = self.vault.lock().unwrap();
                            v.create_snapshot(
                                &game.id,
                                self.new_label.clone(),
                                self.new_note.clone(),
                                SnapshotTrigger::Manual,
                                self.new_pinned,
                                false,
                            )
                        };
                        match res {
                            Ok(BackupOutcome::Created(s)) => {
                                self.new_label.clear();
                                self.new_note.clear();
                                self.new_pinned = false;
                                self.notify(
                                    format!(
                                        "Saved '{}' ({} files • {} → {}, {:.0}% compressed)",
                                        s.label,
                                        s.file_count,
                                        format_bytes(s.original_bytes),
                                        format_bytes(s.compressed_bytes),
                                        s.savings_pct()
                                    ),
                                    EMERALD,
                                );
                            }
                            Ok(BackupOutcome::SkippedUnchanged) => {
                                self.notify("Save folder unchanged since last checkpoint.", CYAN);
                            }
                            Err(e) => {
                                self.notify(format!("Backup failed: {e}"), RED);
                            }
                        }
                    }
                });
            });
    }

    fn draw_snapshot_timeline(&mut self, ui: &mut egui::Ui, game: &GameProfile) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("TIME-MACHINE TIMELINE")
                    .size(12.0)
                    .strong()
                    .color(TEXT_DIM),
            );
            ui.add_space(12.0);
            ui.checkbox(
                &mut self.pinned_only,
                RichText::new("★ Pinned Only").size(12.0).color(AMBER),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search_filter)
                        .desired_width(210.0)
                        .hint_text("Filter checkpoints..."),
                );
            });
        });

        ui.add_space(10.0);

        let filter_lc = self.search_filter.trim().to_ascii_lowercase();
        let filtered: Vec<&Snapshot> = game
            .snapshots
            .iter()
            .filter(|s| !self.pinned_only || s.pinned)
            .filter(|s| {
                filter_lc.is_empty()
                    || s.label.to_ascii_lowercase().contains(&filter_lc)
                    || s.note.to_ascii_lowercase().contains(&filter_lc)
            })
            .collect();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if filtered.is_empty() {
                    ui.add_space(32.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(
                                "No checkpoints yet. Click 'Save Checkpoint Now' above to create your first Time-Machine restore point!",
                            )
                            .size(13.5)
                            .color(TEXT_MUTED),
                        );
                    });
                    return;
                }

                for (idx, snap) in filtered.iter().enumerate() {
                    self.draw_snapshot_card(ui, game, snap, idx == 0);
                    ui.add_space(10.0);
                }
            });
    }

    fn draw_snapshot_card(
        &mut self,
        ui: &mut egui::Ui,
        game: &GameProfile,
        snap: &Snapshot,
        is_latest: bool,
    ) {
        let card_stroke = if snap.pinned {
            stroke(1.3, AMBER_DARK)
        } else if is_latest {
            stroke(1.2, VIOLET_DARK)
        } else {
            stroke(1.0, BORDER)
        };

        Frame::new()
            .fill(BG_CARD)
            .stroke(card_stroke)
            .corner_radius(CornerRadius::same(11))
            .inner_margin(Margin::symmetric(16, 13))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Left column: metadata & info
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let (bg, fg) = match snap.trigger {
                                SnapshotTrigger::Manual => (VIOLET_DARK, TEXT_WHITE),
                                SnapshotTrigger::AutoWatch => (Color32::from_rgb(14, 70, 92), CYAN),
                                SnapshotTrigger::PreRestoreSafety => {
                                    (Color32::from_rgb(16, 70, 52), EMERALD)
                                }
                                SnapshotTrigger::Demo => (AMBER_DARK, AMBER),
                            };
                            badge(ui, snap.trigger.badge(), bg, fg);
                            if is_latest {
                                badge(ui, "LATEST", Color32::from_rgb(35, 45, 76), TEXT_WHITE);
                            }
                            if snap.pinned {
                                ui.label(
                                    RichText::new("★ PINNED").size(11.0).strong().color(AMBER),
                                );
                            }
                            ui.label(
                                RichText::new(&snap.label)
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT_WHITE),
                            );
                        });

                        if !snap.note.is_empty() {
                            ui.add_space(3.0);
                            ui.label(RichText::new(&snap.note).size(12.0).color(TEXT_MUTED));
                        }

                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(format!(
                                "{}  ({})  •  {} files  •  {} → {} ({:.0}% saved)  •  #{}",
                                format_relative_time(snap.created_at),
                                format_exact_time(snap.created_at),
                                snap.file_count,
                                format_bytes(snap.original_bytes),
                                format_bytes(snap.compressed_bytes),
                                snap.savings_pct(),
                                &snap.sha256[..8]
                            ))
                            .font(FontId::monospace(11.0))
                            .color(TEXT_DIM),
                        );
                    });

                    // Right column: action buttons
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Restore (hero amber action)
                        let restore_btn = egui::Button::new(
                            RichText::new("<< Time-Warp Restore")
                                .size(12.5)
                                .strong()
                                .color(Color32::from_rgb(16, 18, 28)),
                        )
                        .fill(AMBER)
                        .corner_radius(CornerRadius::same(7))
                        .min_size(Vec2::new(152.0, 30.0));
                        if ui.add(restore_btn).clicked() {
                            self.confirm_restore =
                                Some((game.id.clone(), snap.id.clone(), snap.label.clone()));
                        }

                        // Pin toggle
                        let pin_lbl = if snap.pinned { "★ Unpin" } else { "☆ Pin" };
                        let pin_col = if snap.pinned { AMBER } else { TEXT_MUTED };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(pin_lbl).size(12.0).color(pin_col))
                                    .fill(BG_INPUT)
                                    .stroke(stroke(1.0, BORDER))
                                    .corner_radius(CornerRadius::same(7)),
                            )
                            .clicked()
                        {
                            if let Ok(mut v) = self.vault.lock() {
                                let _ = v.toggle_pin(&game.id, &snap.id);
                            }
                        }

                        // Export .zip
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Export").size(12.0).color(CYAN))
                                    .fill(BG_INPUT)
                                    .stroke(stroke(1.0, BORDER))
                                    .corner_radius(CornerRadius::same(7)),
                            )
                            .clicked()
                        {
                            if let Some(dest) = rfd::FileDialog::new()
                                .set_file_name(format!("{}-{}.zip", game.id, snap.id))
                                .add_filter("ZIP Archive", &["zip"])
                                .save_file()
                            {
                                let res = {
                                    let v = self.vault.lock().unwrap();
                                    v.export_snapshot(&game.id, &snap.id, &dest)
                                };
                                match res {
                                    Ok(bytes) => self.notify(
                                        format!(
                                            "Exported {} ({})",
                                            dest.display(),
                                            format_bytes(bytes)
                                        ),
                                        EMERALD,
                                    ),
                                    Err(e) => self.notify(format!("Export error: {e}"), RED),
                                }
                            }
                        }

                        // Delete (only enabled when unpinned)
                        let del_btn = egui::Button::new(
                            RichText::new("Delete").size(12.0).color(if snap.pinned {
                                TEXT_DIM
                            } else {
                                RED
                            }),
                        )
                        .fill(BG_INPUT)
                        .stroke(stroke(1.0, BORDER))
                        .corner_radius(CornerRadius::same(7));
                        if ui
                            .add_enabled(!snap.pinned, del_btn)
                            .on_disabled_hover_text("Unpin first to delete this checkpoint")
                            .clicked()
                        {
                            let del_res = self
                                .vault
                                .lock()
                                .unwrap()
                                .delete_snapshot(&game.id, &snap.id);
                            match del_res {
                                Err(e) => self.notify(format!("Delete failed: {e}"), RED),
                                Ok(()) => {
                                    self.notify(format!("Deleted '{}'", snap.label), TEXT_MUTED)
                                }
                            }
                        }
                    });
                });
            });
    }

    fn draw_modals(&mut self, ctx: &egui::Context) {
        // 1. Add Custom Game Modal
        if self.show_add_modal {
            let mut open = self.show_add_modal;
            egui::Window::new("Add Game to SaveWarp")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(480.0, 290.0))
                .show(ctx, |ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Game Name").size(12.5).color(TEXT_MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.add_name)
                            .desired_width(f32::INFINITY)
                            .hint_text("e.g. Elden Ring, Minecraft World, GTA V..."),
                    );
                    ui.add_space(8.0);

                    ui.label(
                        RichText::new("Genre / Category")
                            .size(12.5)
                            .color(TEXT_MUTED),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.add_category)
                            .desired_width(f32::INFINITY)
                            .hint_text("RPG, Sandbox, Survival..."),
                    );
                    ui.add_space(8.0);

                    ui.label(
                        RichText::new("Game Save Folder")
                            .size(12.5)
                            .color(TEXT_MUTED),
                    );
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.add_path)
                                .desired_width(ui.available_width() - 120.0)
                                .hint_text("C:\\Users\\...\\Saves"),
                        );
                        if ui.button("Browse...").clicked() {
                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                self.add_path = folder.to_string_lossy().to_string();
                                if self.add_name.trim().is_empty() {
                                    if let Some(stem) = folder.file_name() {
                                        self.add_name = stem.to_string_lossy().to_string();
                                    }
                                }
                            }
                        }
                    });

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.add_auto_watch, "Auto-Backup");
                        ui.add_space(10.0);
                        ui.label("Every (mins):");
                        ui.add(egui::DragValue::new(&mut self.add_interval_mins).range(1..=120));
                        ui.add_space(10.0);
                        ui.label("Keep:");
                        ui.add(egui::DragValue::new(&mut self.add_max_unpinned).range(3..=100));
                    });

                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        let create_btn = egui::Button::new(
                            RichText::new("Track Game & Take First Backup")
                                .strong()
                                .color(TEXT_WHITE),
                        )
                        .fill(VIOLET)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(230.0, 34.0));
                        if ui.add(create_btn).clicked() {
                            let path = PathBuf::from(self.add_path.trim());
                            if self.add_name.trim().is_empty() || self.add_path.trim().is_empty() {
                                self.notify("Please enter a game name and save folder.", RED);
                            } else {
                                let res = {
                                    let mut v = self.vault.lock().unwrap();
                                    v.add_game(
                                        self.add_name.clone(),
                                        path,
                                        self.add_category.clone(),
                                        self.add_auto_watch,
                                        self.add_interval_mins,
                                        self.add_max_unpinned,
                                    )
                                };
                                match res {
                                    Ok(profile) => {
                                        let gid = profile.id.clone();
                                        let gname = profile.name.clone();
                                        // Attempt initial backup right away if path exists
                                        let _ = self.vault.lock().unwrap().create_snapshot(
                                            &gid,
                                            "Initial Save Backup",
                                            "Created automatically when added to SaveWarp.",
                                            SnapshotTrigger::Manual,
                                            true,
                                            false,
                                        );
                                        self.selected_game_id = Some(gid);
                                        self.add_name.clear();
                                        self.add_path.clear();
                                        self.show_add_modal = false;
                                        self.notify(format!("Now tracking '{gname}'!"), EMERALD);
                                    }
                                    Err(e) => self.notify(format!("{e}"), RED),
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.show_add_modal = false;
                        }
                    });
                });
            if !open {
                self.show_add_modal = false;
            }
        }

        // 2. Scan Installed PC Games Modal
        if self.show_scan_modal {
            let mut open = self.show_scan_modal;
            let tracked_paths: Vec<PathBuf> = {
                let v = self.vault.lock().unwrap();
                v.games().iter().map(|g| g.save_path.clone()).collect()
            };

            egui::Window::new("Auto-Detect Installed PC Games")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(620.0, 420.0))
                .show(ctx, |ui| {
                    let detected_count = self
                        .scanned_presets
                        .iter()
                        .filter(|p| p.detected_on_disk)
                        .count();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Found {detected_count} installed games out of {} built-in presets.",
                                self.scanned_presets.len()
                            ))
                            .size(13.0)
                            .color(TEXT_WHITE),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.checkbox(&mut self.scan_only_detected, "Detected only");
                        });
                    });
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);

                    let mut to_add: Option<GamePreset> = None;

                    egui::ScrollArea::vertical()
                        .max_height(330.0)
                        .show(ui, |ui| {
                            let list: Vec<&GamePreset> = self
                                .scanned_presets
                                .iter()
                                .filter(|p| !self.scan_only_detected || p.detected_on_disk)
                                .collect();

                            if list.is_empty() {
                                ui.add_space(24.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(
                                            "No preset games detected in default Windows folders.\nUncheck 'Detected only' to view all 25 presets, or use '+ Add Game Folder' for any custom game!",
                                        )
                                        .color(TEXT_MUTED),
                                    );
                                });
                                return;
                            }

                            for preset in list {
                                let already = tracked_paths.iter().any(|tp| tp == &preset.path);
                                Frame::new()
                                    .fill(BG_CARD)
                                    .stroke(stroke(1.0, BORDER))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(12, 9))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(preset.name)
                                                            .strong()
                                                            .color(TEXT_WHITE),
                                                    );
                                                    badge(
                                                        ui,
                                                        preset.category,
                                                        VIOLET_DARK,
                                                        TEXT_WHITE,
                                                    );
                                                    if preset.detected_on_disk {
                                                        badge(
                                                            ui,
                                                            "DETECTED",
                                                            Color32::from_rgb(16, 70, 52),
                                                            EMERALD,
                                                        );
                                                    }
                                                });
                                                ui.label(
                                                    RichText::new(
                                                        preset.path.to_string_lossy().as_ref(),
                                                    )
                                                    .font(FontId::monospace(10.5))
                                                    .color(TEXT_DIM),
                                                );
                                            });
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if already {
                                                        ui.label(
                                                            RichText::new("Tracked ✓")
                                                                .color(EMERALD),
                                                        );
                                                    } else if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("+ Track")
                                                                    .strong()
                                                                    .color(TEXT_WHITE),
                                                            )
                                                            .fill(VIOLET)
                                                            .corner_radius(CornerRadius::same(6)),
                                                        )
                                                        .clicked()
                                                    {
                                                        to_add = Some(preset.clone());
                                                    }
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(6.0);
                            }
                        });

                    if let Some(preset) = to_add {
                        let res = {
                            let mut v = self.vault.lock().unwrap();
                            v.add_game(preset.name, preset.path, preset.category, true, 10, 25)
                        };
                        match res {
                            Ok(profile) => {
                                let _ = self.vault.lock().unwrap().create_snapshot(
                                    &profile.id,
                                    "Initial Auto-Detected Backup",
                                    "Captured on first scan.",
                                    SnapshotTrigger::Manual,
                                    true,
                                    false,
                                );
                                self.selected_game_id = Some(profile.id);
                                self.notify(
                                    format!("Added '{}' and saved initial backup!", profile.name),
                                    EMERALD,
                                );
                            }
                            Err(e) => self.notify(format!("{e}"), RED),
                        }
                    }
                });
            if !open {
                self.show_scan_modal = false;
            }
        }

        // 3. Confirm Time-Warp Restore Modal
        if let Some((game_id, snap_id, label)) = self.confirm_restore.clone() {
            egui::Window::new("Confirm Time-Warp Restore")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(440.0, 180.0))
                .show(ctx, |ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("Restore checkpoint '{}'?", label))
                            .size(16.0)
                            .strong()
                            .color(TEXT_WHITE),
                    );
                    ui.add_space(8.0);
                    Frame::new()
                        .fill(Color32::from_rgb(16, 52, 42))
                        .stroke(stroke(1.0, EMERALD))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(
                                    "100% Safe: SaveWarp automatically creates a Safety Backup of your current save first so you can undo anytime!",
                                )
                                .size(12.0)
                                .color(EMERALD),
                            );
                        });
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        let ok_btn = egui::Button::new(
                            RichText::new("<< Yes, Restore Save")
                                .strong()
                                .color(Color32::from_rgb(15, 18, 28)),
                        )
                        .fill(AMBER)
                        .corner_radius(CornerRadius::same(7))
                        .min_size(Vec2::new(165.0, 34.0));
                        if ui.add(ok_btn).clicked() {
                            let res = {
                                let mut v = self.vault.lock().unwrap();
                                v.restore_snapshot(&game_id, &snap_id)
                            };
                            match res {
                                Ok(out) => {
                                    let safety_note = if out.safety_snapshot.is_some() {
                                        " (Safety backup created!)"
                                    } else {
                                        ""
                                    };
                                    self.notify(
                                        format!(
                                            "Time-warped to '{}' ({} files restored){safety_note}",
                                            out.restored_label, out.restored_files
                                        ),
                                        EMERALD,
                                    );
                                }
                                Err(e) => self.notify(format!("Restore failed: {e}"), RED),
                            }
                            self.confirm_restore = None;
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_restore = None;
                        }
                    });
                });
        }

        // 4. Confirm Remove Game Modal
        if let Some((game_id, game_name)) = self.confirm_remove_game.clone() {
            egui::Window::new("Remove Game")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(400.0, 150.0))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!("Stop tracking '{}'?", game_name))
                            .size(15.0)
                            .strong()
                            .color(TEXT_WHITE),
                    );
                    ui.add_space(8.0);
                    ui.checkbox(
                        &mut self.remove_delete_archives,
                        "Also delete all stored .zip backups from disk",
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Remove").color(TEXT_WHITE))
                                    .fill(RED)
                                    .corner_radius(CornerRadius::same(6)),
                            )
                            .clicked()
                        {
                            let next_sel = {
                                let mut v = self.vault.lock().unwrap();
                                let _ = v.remove_game(&game_id, self.remove_delete_archives);
                                v.games().first().map(|g| g.id.clone())
                            };
                            self.selected_game_id = next_sel;
                            self.confirm_remove_game = None;
                            self.notify(format!("Removed '{game_name}'."), TEXT_MUTED);
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_remove_game = None;
                        }
                    });
                });
        }
    }

    fn trigger_demo_setup(&mut self) {
        let res = {
            let mut v = self.vault.lock().unwrap();
            v.setup_demo_showcase()
        };
        match res {
            Ok(first_id) => {
                self.selected_game_id = Some(first_id);
                self.notify(
                    "Loaded 4 safe sandboxed demo games — try creating & restoring checkpoints!",
                    EMERALD,
                );
            }
            Err(e) => self.notify(format!("Demo setup error: {e}"), RED),
        }
    }
}

impl eframe::App for SaveWarpApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_watcher_events();
        ctx.request_repaint_after(Duration::from_secs(2));

        self.draw_top_bar(ctx);
        self.draw_sidebar(ctx);
        self.draw_main_panel(ctx);
        self.draw_modals(ctx);

        // Optional built-in framebuffer capture mode (`--screenshot <path>`)
        if let Some(out_path) = self.screenshot_out.clone() {
            self.frames_rendered += 1;
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(Arc::clone(image)),
                    _ => None,
                })
            });
            if let Some(img) = captured {
                let w = img.width() as u32;
                let h = img.height() as u32;
                let raw: Vec<u8> = img
                    .pixels
                    .iter()
                    .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
                    .collect();
                if let Some(rgba) = image::RgbaImage::from_raw(w, h, raw) {
                    let _ = rgba.save(&out_path);
                }
                self.screenshot_out = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if self.frames_rendered == 4 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            } else {
                ctx.request_repaint();
            }
        }
    }
}

#[inline]
fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

fn stat_pill(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    Frame::new()
        .fill(BG_CARD)
        .stroke(stroke(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(10.0).strong().color(TEXT_DIM));
                ui.label(RichText::new(value).size(12.5).strong().color(accent));
            });
        });
}

fn badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).strong().color(fg));
        });
}

fn load_logo_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let img = image::load_from_memory(ICON_PNG).ok()?.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_img = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("savewarp_logo", color_img, TextureOptions::LINEAR))
}

fn apply_gaming_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_SIDEBAR;
    visuals.panel_fill = BG_DARK;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_CARD;
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = stroke(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = stroke(1.0, TEXT_WHITE);
    visuals.widgets.inactive.bg_fill = BG_CARD;
    visuals.widgets.inactive.bg_stroke = stroke(1.0, BORDER);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(34, 42, 70);
    visuals.widgets.hovered.bg_stroke = stroke(1.2, VIOLET);
    visuals.widgets.active.bg_fill = VIOLET_DARK;
    visuals.selection.bg_fill = VIOLET_DARK;
    visuals.selection.stroke = stroke(1.0, VIOLET);
    ctx.set_visuals(visuals);
}
