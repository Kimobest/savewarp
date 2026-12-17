use crate::model::{
    format_bytes, format_exact_time, format_relative_time, BackupOutcome, GameProfile, Snapshot,
    SnapshotTrigger,
};
use crate::presets::{scan_known_games, GamePreset};
use crate::vault::Vault;
use crate::watcher::{AutoWatcher, WatchNotification};
use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, CornerRadius, FontId, Frame, Layout, Margin, Pos2,
    Rect, RichText, Sense, Shape, Stroke, TextureHandle, TextureOptions, Vec2,
};
use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const ICON_PNG: &[u8] = include_bytes!("../assets/icon-64.png");

// Bespoke Chrono-Console Gaming Palette (Deep Void + Neon Violet + Warm Warp Gold + Cyber Cyan)
const BG_VOID: Color32 = Color32::from_rgb(8, 10, 18);
const BG_DECK: Color32 = Color32::from_rgb(13, 17, 29);
const BG_PANEL: Color32 = Color32::from_rgb(17, 22, 38);
const BG_PANEL_HI: Color32 = Color32::from_rgb(24, 31, 54);
const BG_WELL: Color32 = Color32::from_rgb(10, 13, 23);
const GRID_DOT: Color32 = Color32::from_rgb(31, 40, 66);
const BORDER: Color32 = Color32::from_rgb(38, 49, 80);
const BORDER_HI: Color32 = Color32::from_rgb(66, 82, 130);

const VIOLET: Color32 = Color32::from_rgb(147, 102, 255);
const VIOLET_DIM: Color32 = Color32::from_rgb(64, 42, 128);
const AMBER: Color32 = Color32::from_rgb(250, 176, 30);
const AMBER_DIM: Color32 = Color32::from_rgb(122, 78, 14);
const EMERALD: Color32 = Color32::from_rgb(22, 211, 148);
const EMERALD_DIM: Color32 = Color32::from_rgb(16, 72, 54);
const CYAN: Color32 = Color32::from_rgb(34, 211, 238);
const CYAN_DIM: Color32 = Color32::from_rgb(16, 74, 96);
const CORAL: Color32 = Color32::from_rgb(244, 63, 94);

const TEXT_BRIGHT: Color32 = Color32::from_rgb(244, 247, 255);
const TEXT_SOFT: Color32 = Color32::from_rgb(160, 174, 200);
const TEXT_MUTE: Color32 = Color32::from_rgb(100, 114, 146);

#[derive(Clone)]
struct Toast {
    message: String,
    color: Color32,
    created: Instant,
}

/// Decode embedded 64x64 SaveWarp crystal icon for OS taskbar & window titlebar.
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

    // Active game & selected checkpoint node on the Chrono Timeline
    selected_game_id: Option<String>,
    selected_snap_id: Option<String>,
    pinned_only: bool,
    search_filter: String,
    show_settings_drawer: bool,

    // Quick Drop Pod form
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

    confirm_restore: Option<(String, String, String)>,
    confirm_remove_game: Option<(String, String)>,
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
        apply_chrono_theme(&cc.egui_ctx);
        let logo_tex = load_logo_texture(&cc.egui_ctx);
        let initial_game = vault.games().first().map(|g| g.id.clone());
        // Select a pinned milestone first if available (makes the warp arc look iconic immediately!)
        let initial_snap = vault.games().first().and_then(|g| {
            g.snapshots
                .iter()
                .find(|s| s.pinned)
                .or_else(|| g.snapshots.first())
                .map(|s| s.id.clone())
        });

        let vault_arc = Arc::new(Mutex::new(vault));
        let (tx, rx) = mpsc::channel();
        let watcher = AutoWatcher::spawn(Arc::clone(&vault_arc), tx);

        Self {
            vault: vault_arc,
            _watcher: watcher,
            watch_rx: rx,
            logo_tex,
            selected_game_id: initial_game,
            selected_snap_id: initial_snap,
            pinned_only: false,
            search_filter: String::new(),
            show_settings_drawer: false,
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
                format!("AUTO-CAPTURED '{}' -> {}", ev.game_name, ev.snapshot_label),
                EMERALD,
            );
        }
        if let Some(t) = &self.toast {
            if t.created.elapsed() > Duration::from_secs(6) {
                self.toast = None;
            }
        }
    }

    fn select_game(&mut self, game: &GameProfile) {
        self.selected_game_id = Some(game.id.clone());
        self.selected_snap_id = game
            .snapshots
            .iter()
            .find(|s| s.pinned)
            .or_else(|| game.snapshots.first())
            .map(|s| s.id.clone());
        self.show_settings_drawer = false;
    }

    /// Top Command Deck + Horizontal "Game Cartridge" Dock Rail (NO boring vertical ChatGPT sidebar!).
    fn draw_command_deck(&mut self, ctx: &egui::Context) {
        let (games, total_snaps, total_bytes, global_watch) = {
            let v = self.vault.lock().unwrap();
            (
                v.games().to_vec(),
                v.total_snapshots(),
                v.total_vault_bytes(),
                v.data().global_watch_enabled,
            )
        };

        egui::TopBottomPanel::top("command_deck")
            .frame(
                Frame::new()
                    .fill(BG_DECK)
                    .inner_margin(Margin::symmetric(18, 12))
                    .stroke(stroke(1.0, BORDER)),
            )
            .show(ctx, |ui| {
                // Row 1: Brand emblem + Vault Telemetry + Armed Switch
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
                                    .font(FontId::proportional(19.0))
                                    .strong()
                                    .color(TEXT_BRIGHT),
                            );
                            hud_chip(ui, &format!("v{}", env!("CARGO_PKG_VERSION")), AMBER_DIM, AMBER);
                            ui.label(
                                RichText::new("CHRONO-DECK")
                                    .font(FontId::monospace(11.0))
                                    .color(VIOLET),
                            );
                        });
                        ui.label(
                            RichText::new("Orbital Time Machine & Zero-FPS-Drop Save Vault")
                                .size(11.0)
                                .color(TEXT_MUTE),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Armed / Disarmed tactical toggle
                        let (lbl, fill, border_col, txt_col) = if global_watch {
                            ("   WATCH ARMED", EMERALD_DIM, EMERALD, EMERALD)
                        } else {
                            ("   WATCH PAUSED", BG_PANEL, BORDER_HI, TEXT_SOFT)
                        };
                        let resp = ui.add(
                            egui::Button::new(
                                RichText::new(lbl)
                                    .font(FontId::monospace(11.5))
                                    .strong()
                                    .color(txt_col),
                            )
                            .fill(fill)
                            .stroke(stroke(1.2, border_col))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(126.0, 30.0)),
                        );
                        // Paint crisp live radar dot inside the button
                        let dot_pos = Pos2::new(resp.rect.left() + 12.0, resp.rect.center().y);
                        ui.painter().circle_filled(
                            dot_pos,
                            3.8,
                            if global_watch { EMERALD } else { TEXT_MUTE },
                        );
                        if global_watch {
                            ui.painter().circle_stroke(
                                dot_pos,
                                6.5,
                                stroke(1.0, Color32::from_rgba_unmultiplied(22, 211, 148, 90)),
                            );
                        }
                        if resp.clicked() {
                            if let Ok(mut v) = self.vault.lock() {
                                let _ = v.set_global_watch(!global_watch);
                            }
                            self.notify(
                                if !global_watch {
                                    "Chrono Auto-Watch ARMED — silently monitoring your games."
                                } else {
                                    "Chrono Auto-Watch paused."
                                },
                                CYAN,
                            );
                        }

                        ui.add_space(10.0);
                        telemetry_badge(ui, "VAULT", &format_bytes(total_bytes), AMBER);
                        telemetry_badge(ui, "NODES", &total_snaps.to_string(), CYAN);
                        telemetry_badge(ui, "CARTRIDGES", &games.len().to_string(), VIOLET);
                    });
                });

                ui.add_space(10.0);

                // Row 2: Horizontal Game Cartridge Dock Rail (sleek, visual, gamer-first!)
                ui.horizontal(|ui| {
                    // Quick Deck Action Triggers
                    let scan_btn = egui::Button::new(
                        RichText::new("SCAN PC")
                            .font(FontId::monospace(11.5))
                            .strong()
                            .color(AMBER),
                    )
                    .fill(BG_WELL)
                    .stroke(stroke(1.2, AMBER_DIM))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(Vec2::new(88.0, 42.0));
                    if ui.add(scan_btn).clicked() {
                        self.scanned_presets = scan_known_games();
                        self.show_scan_modal = true;
                    }

                    let add_btn = egui::Button::new(
                        RichText::new("+ ADD")
                            .font(FontId::monospace(11.5))
                            .strong()
                            .color(TEXT_BRIGHT),
                    )
                    .fill(VIOLET_DIM)
                    .stroke(stroke(1.2, VIOLET))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(Vec2::new(74.0, 42.0));
                    if ui.add(add_btn).clicked() {
                        self.show_add_modal = true;
                    }

                    ui.add_space(6.0);
                    // Vertical neon separator
                    let sep_rect = ui.allocate_space(Vec2::new(2.0, 36.0)).1;
                    ui.painter().rect_filled(sep_rect, 1.0, BORDER);
                    ui.add_space(6.0);

                    // Scrollable Game Cartridge Strip
                    egui::ScrollArea::horizontal()
                        .id_salt("cartridge_rail")
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if games.is_empty() {
                                    ui.label(
                                        RichText::new(
                                            "No game cartridges docked yet — click SCAN PC, + ADD, or Try Demo Vault below.",
                                        )
                                        .size(12.5)
                                        .color(TEXT_MUTE),
                                    );
                                    return;
                                }

                                for game in &games {
                                    let is_sel =
                                        self.selected_game_id.as_deref() == Some(&game.id);
                                    let accent = genre_accent(&game.category);
                                    let clicked = draw_game_cartridge(ui, game, is_sel, accent);
                                    if clicked {
                                        self.select_game(game);
                                    }
                                    ui.add_space(8.0);
                                }
                            });
                        });
                });
            });
    }

    /// Central Gaming Workspace: Hero Visual Chrono-Timeline Canvas + Bottom Asymmetric Warp Console.
    fn draw_workspace(&mut self, ctx: &egui::Context) {
        let selected_game: Option<GameProfile> = {
            let v = self.vault.lock().unwrap();
            self.selected_game_id
                .as_deref()
                .and_then(|id| v.get_game(id).cloned())
        };

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG_VOID)
                    .inner_margin(Margin::symmetric(18, 14)),
            )
            .show(ctx, |ui| {
                // Floating HUD Toast Notification
                if let Some(toast) = self.toast.clone() {
                    Frame::new()
                        .fill(BG_PANEL)
                        .stroke(stroke(1.2, toast.color))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(14, 7))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&toast.message)
                                        .font(FontId::monospace(12.0))
                                        .strong()
                                        .color(toast.color),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("X").clicked() {
                                        self.toast = None;
                                    }
                                });
                            });
                        });
                    ui.add_space(10.0);
                }

                let Some(game) = selected_game else {
                    self.draw_empty_portal(ui);
                    return;
                };

                // Ensure selected_snap_id stays valid
                if self
                    .selected_snap_id
                    .as_deref()
                    .is_none_or(|sid| !game.snapshots.iter().any(|s| s.id == sid))
                {
                    self.selected_snap_id = game.snapshots.first().map(|s| s.id.clone());
                }

                // 1. HERO INTERACTIVE ORBITAL CHRONO-TIMELINE CANVAS
                self.draw_chrono_timeline_canvas(ui, &game);
                ui.add_space(12.0);

                // 2. BOTTOM ASYMMETRIC TACTICAL WARP CONSOLE (Left 58% Target Deck, Right 42% Drop Pod + Roster)
                let avail_w = ui.available_width();
                let left_w = (avail_w * 0.56).max(420.0);
                let right_w = (avail_w - left_w - 14.0).max(320.0);
                let console_h = ui.available_height().max(260.0);

                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, console_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            self.draw_warp_target_console(ui, &game);
                        },
                    );

                    ui.add_space(14.0);

                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, console_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            self.draw_drop_pod_and_roster(ui, &game);
                        },
                    );
                });
            });
    }

    /// Bespoke Visual Time-Machine Canvas painted with `egui::Painter`:
    /// Blueprint dot-grid, chronological warp rail, glowing orbital nodes, and a live Bezier warp arc from NOW!
    fn draw_chrono_timeline_canvas(&mut self, ui: &mut egui::Ui, game: &GameProfile) {
        let canvas_h = 224.0;
        let avail_w = ui.available_width();
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(avail_w, canvas_h), Sense::click_and_drag());
        let painter = ui.painter_at(rect);

        // 1. Deep void canvas + subtle blueprint grid
        painter.rect(
            rect,
            CornerRadius::same(12),
            BG_WELL,
            stroke(1.2, BORDER),
            egui::StrokeKind::Inside,
        );
        let step = 28.0;
        let mut gx = rect.left() + 18.0;
        while gx < rect.right() - 12.0 {
            let mut gy = rect.top() + 18.0;
            while gy < rect.bottom() - 12.0 {
                painter.circle_filled(Pos2::new(gx, gy), 1.0, GRID_DOT);
                gy += step;
            }
            gx += step;
        }
        // Tactical HUD Corner Brackets
        draw_hud_corners(&painter, rect.shrink(6.0), 14.0, VIOLET);

        // 2. Canvas top telemetry header overlay (Game title + quick controls)
        let accent = genre_accent(&game.category);
        painter.text(
            Pos2::new(rect.left() + 22.0, rect.top() + 16.0),
            Align2::LEFT_TOP,
            game.name.to_uppercase(),
            FontId::proportional(19.0),
            TEXT_BRIGHT,
        );
        painter.text(
            Pos2::new(rect.left() + 22.0, rect.top() + 40.0),
            Align2::LEFT_TOP,
            format!(
                "{}  //  {} CHECKPOINTS  •  {} PINNED  •  AUTO {}m  •  {}",
                game.category.to_uppercase(),
                game.snapshots.len(),
                game.pinned_count(),
                game.interval_minutes,
                format_bytes(game.total_vault_bytes())
            ),
            FontId::monospace(11.0),
            TEXT_SOFT,
        );

        // Floating quick action pills top-right inside canvas
        let mut btn_ui_rect = Rect::from_min_max(
            Pos2::new(rect.right() - 320.0, rect.top() + 12.0),
            Pos2::new(rect.right() - 16.0, rect.top() + 46.0),
        );
        btn_ui_rect.min.x = btn_ui_rect.min.x.max(rect.left() + 300.0);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(btn_ui_rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        if child
            .add(
                egui::Button::new(
                    RichText::new("REMOVE")
                        .font(FontId::monospace(10.5))
                        .color(CORAL),
                )
                .fill(BG_PANEL)
                .stroke(stroke(1.0, Color32::from_rgb(95, 34, 48)))
                .corner_radius(CornerRadius::same(5)),
            )
            .clicked()
        {
            self.confirm_remove_game = Some((game.id.clone(), game.name.clone()));
            self.remove_delete_archives = false;
        }
        if child
            .add(
                egui::Button::new(
                    RichText::new(if self.show_settings_drawer {
                        "HIDE CONFIG"
                    } else {
                        "CONFIG"
                    })
                    .font(FontId::monospace(10.5))
                    .color(TEXT_BRIGHT),
                )
                .fill(BG_PANEL)
                .stroke(stroke(1.0, BORDER_HI))
                .corner_radius(CornerRadius::same(5)),
            )
            .clicked()
        {
            self.show_settings_drawer = !self.show_settings_drawer;
        }
        if child
            .add(
                egui::Button::new(
                    RichText::new("OPEN FOLDER")
                        .font(FontId::monospace(10.5))
                        .color(CYAN),
                )
                .fill(BG_PANEL)
                .stroke(stroke(1.0, CYAN_DIM))
                .corner_radius(CornerRadius::same(5)),
            )
            .clicked()
        {
            if let Err(e) = open::that(&game.save_path) {
                self.notify(format!("Could not open folder: {e}"), CORAL);
            }
        }

        // 3. Draw the Horizontal Chrono Time Rail (Past on Left -> NOW Live Save on Right)
        let rail_y = rect.top() + 148.0;
        let rail_left = rect.left() + 58.0;
        let rail_right = rect.right() - 78.0;

        // Subtle outer glow rail + core rail
        painter.line_segment(
            [Pos2::new(rail_left, rail_y), Pos2::new(rail_right, rail_y)],
            stroke(6.0, Color32::from_rgba_unmultiplied(147, 102, 255, 22)),
        );
        painter.line_segment(
            [Pos2::new(rail_left, rail_y), Pos2::new(rail_right, rail_y)],
            stroke(2.0, BORDER_HI),
        );

        // Direction label placed cleanly above the left start of the rail
        painter.text(
            Pos2::new(rail_left, rail_y - 34.0),
            Align2::LEFT_BOTTOM,
            "<< PAST",
            FontId::monospace(10.0),
            TEXT_MUTE,
        );

        // LIVE "NOW" Portal Node on far right
        let now_pos = Pos2::new(rail_right, rail_y);
        painter.circle_filled(
            now_pos,
            22.0,
            Color32::from_rgba_unmultiplied(147, 102, 255, 28),
        );
        painter.circle_stroke(now_pos, 14.0, stroke(2.0, VIOLET));
        painter.circle_filled(now_pos, 6.5, TEXT_BRIGHT);
        painter.text(
            Pos2::new(now_pos.x, now_pos.y + 24.0),
            Align2::CENTER_TOP,
            "LIVE NOW",
            FontId::monospace(10.5),
            VIOLET,
        );

        // Build chronological list (oldest on left -> newest nearest NOW on right), up to 10 visible nodes
        let mut chrono_snaps: Vec<&Snapshot> = game.snapshots.iter().take(10).collect();
        chrono_snaps.reverse();

        if chrono_snaps.is_empty() {
            painter.text(
                Pos2::new((rail_left + rail_right) * 0.5, rail_y - 26.0),
                Align2::CENTER_CENTER,
                "TIMELINE EMPTY — DROP YOUR FIRST CHECKPOINT BELOW TO ACTIVATE TIME-WARP",
                FontId::monospace(12.0),
                TEXT_MUTE,
            );
            return;
        }

        let span_left = rail_left + 26.0;
        let span_right = rail_right - 115.0;
        let count = chrono_snaps.len();
        let mut node_positions: Vec<(Pos2, &Snapshot)> = Vec::with_capacity(count);

        for (i, snap) in chrono_snaps.iter().enumerate() {
            let t = if count == 1 {
                0.55
            } else {
                i as f32 / (count - 1) as f32
            };
            let nx = span_left + t * (span_right - span_left);
            node_positions.push((Pos2::new(nx, rail_y), *snap));
        }

        // Handle clicks/hover directly on nodes!
        let pointer = response.hover_pos();
        let mut hovered_snap_id: Option<String> = None;
        for (pos, snap) in &node_positions {
            if let Some(p) = pointer {
                if p.distance(*pos) <= 24.0 {
                    hovered_snap_id = Some(snap.id.clone());
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        self.selected_snap_id = Some(snap.id.clone());
                    }
                }
            }
        }

        // 4. Draw Luminous Quadratic Bezier TIME-WARP ARC from LIVE NOW back to Selected Node!
        if let Some((target_pos, target_snap)) = node_positions
            .iter()
            .find(|(_, s)| self.selected_snap_id.as_deref() == Some(&s.id))
        {
            let mid_x = (target_pos.x + now_pos.x) * 0.5;
            let arc_lift = ((now_pos.x - target_pos.x) * 0.24).clamp(42.0, 82.0);
            let ctrl = Pos2::new(mid_x, rail_y - arc_lift);

            let arc_pts = sample_quad_bezier(now_pos, ctrl, *target_pos, 32);
            painter.add(Shape::line(
                arc_pts.clone(),
                stroke(6.0, Color32::from_rgba_unmultiplied(250, 176, 30, 34)),
            ));
            painter.add(Shape::line(arc_pts, stroke(2.2, AMBER)));

            // Arrowhead landing on target node
            let tip = Pos2::new(target_pos.x + 12.0, target_pos.y - 12.0);
            painter.circle_filled(tip, 3.5, AMBER);

            // Floating warp-jump telemetry badge at apex of arc
            let apex = Pos2::new(mid_x, rail_y - arc_lift * 0.56);
            let jump_text = format!(
                "<< WARP TARGET: {}  ({})",
                truncate_str(&target_snap.label, 28),
                format_relative_time(target_snap.created_at)
            );
            let galley = painter.layout_no_wrap(jump_text, FontId::monospace(11.0), AMBER);
            let pill_rect = Rect::from_center_size(
                apex,
                Vec2::new(galley.size().x + 20.0, galley.size().y + 10.0),
            );
            painter.rect(
                pill_rect,
                CornerRadius::same(10),
                Color32::from_rgb(28, 22, 16),
                stroke(1.2, AMBER),
                egui::StrokeKind::Inside,
            );
            painter.galley(
                Pos2::new(pill_rect.left() + 10.0, pill_rect.top() + 5.0),
                galley,
                AMBER,
            );
        }

        // 5. Render each Orbital Chrono Node along the track
        for (pos, snap) in &node_positions {
            let is_selected = self.selected_snap_id.as_deref() == Some(&snap.id);
            let is_hovered = hovered_snap_id.as_deref() == Some(&snap.id);

            let node_col = if snap.pinned {
                AMBER
            } else {
                match snap.trigger {
                    SnapshotTrigger::AutoWatch => CYAN,
                    SnapshotTrigger::PreRestoreSafety => EMERALD,
                    _ => accent,
                }
            };

            if is_selected || is_hovered {
                painter.circle_filled(
                    *pos,
                    22.0,
                    Color32::from_rgba_unmultiplied(node_col.r(), node_col.g(), node_col.b(), 44),
                );
                painter.circle_stroke(*pos, 16.5, stroke(1.8, node_col));
            }

            // Pinned milestones render as glowing Diamonds; regular snapshots as crisp Rings
            if snap.pinned {
                let r = if is_selected { 11.5 } else { 9.5 };
                let diamond = vec![
                    Pos2::new(pos.x, pos.y - r),
                    Pos2::new(pos.x + r, pos.y),
                    Pos2::new(pos.x, pos.y + r),
                    Pos2::new(pos.x - r, pos.y),
                ];
                painter.add(Shape::convex_polygon(
                    diamond,
                    node_col,
                    stroke(1.5, TEXT_BRIGHT),
                ));
            } else {
                let r = if is_selected { 10.0 } else { 8.0 };
                painter.circle_filled(*pos, r, BG_PANEL);
                painter.circle_stroke(*pos, r, stroke(2.4, node_col));
                painter.circle_filled(*pos, 3.2, node_col);
            }

            // Label underneath each node
            let short_lbl = truncate_str(&snap.label, 18);
            painter.text(
                Pos2::new(pos.x, pos.y + 20.0),
                Align2::CENTER_TOP,
                short_lbl,
                FontId::proportional(if is_selected { 11.5 } else { 10.5 }),
                if is_selected { TEXT_BRIGHT } else { TEXT_SOFT },
            );
            painter.text(
                Pos2::new(pos.x, pos.y + 35.0),
                Align2::CENTER_TOP,
                format_relative_time(snap.created_at),
                FontId::monospace(9.5),
                if is_selected { node_col } else { TEXT_MUTE },
            );
        }
    }

    /// Bottom-Left Console: Selected Warp Target Inspector + Custom Compression Donut Ring + Hero Warp Trigger.
    fn draw_warp_target_console(&mut self, ui: &mut egui::Ui, game: &GameProfile) {
        let selected_snap = self
            .selected_snap_id
            .as_deref()
            .and_then(|sid| game.snapshots.iter().find(|s| s.id == sid))
            .cloned();

        // Optional inline Config drawer when toggled
        if self.show_settings_drawer {
            Frame::new()
                .fill(BG_PANEL)
                .stroke(stroke(1.2, CYAN_DIM))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    let mut auto_watch = game.auto_watch;
                    let mut interval = game.interval_minutes;
                    let mut max_keep = game.max_unpinned;
                    let mut changed = false;

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("GAME CONFIG:")
                                .font(FontId::monospace(11.0))
                                .strong()
                                .color(CYAN),
                        );
                        if ui.checkbox(&mut auto_watch, "Auto-Watch").changed() {
                            changed = true;
                        }
                        ui.label(RichText::new("Every(m):").size(11.5).color(TEXT_SOFT));
                        if ui
                            .add(egui::DragValue::new(&mut interval).range(1..=120))
                            .changed()
                        {
                            changed = true;
                        }
                        ui.label(RichText::new("Max Unpinned:").size(11.5).color(TEXT_SOFT));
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
                });
            ui.add_space(10.0);
        }

        let resp = Frame::new()
            .fill(BG_PANEL)
            .stroke(stroke(1.2, BORDER_HI))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(18, 16))
            .show(ui, |ui| {
                ui.set_min_height(ui.available_height());

                let Some(snap) = selected_snap else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(60.0);
                        ui.label(
                            RichText::new("NO CHECKPOINT SELECTED")
                                .font(FontId::monospace(14.0))
                                .strong()
                                .color(TEXT_MUTE),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Drop your first checkpoint on the right to start building this game's Time-Machine history.",
                            )
                            .size(13.0)
                            .color(TEXT_SOFT),
                        );
                    });
                    return;
                };

                // Header row: Badge + Title
                ui.horizontal(|ui| {
                    let (bg, fg) = trigger_colors(snap.trigger);
                    hud_chip(ui, snap.trigger.badge(), bg, fg);
                    if snap.pinned {
                        hud_chip(ui, "★ PINNED MILESTONE", AMBER_DIM, AMBER);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("SHA #{}", &snap.sha256[..10]))
                                .font(FontId::monospace(11.0))
                                .color(TEXT_MUTE),
                        );
                    });
                });

                ui.add_space(8.0);
                ui.label(
                    RichText::new(&snap.label)
                        .size(22.0)
                        .strong()
                        .color(TEXT_BRIGHT),
                );

                if !snap.note.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(&snap.note).size(13.0).color(TEXT_SOFT));
                }

                ui.add_space(14.0);

                // Visual Telemetry Row: Custom Compression Donut Ring + Metadata Grid
                ui.horizontal(|ui| {
                    // Custom GPU-drawn Compression Donut Ring
                    draw_compression_ring(
                        ui,
                        snap.savings_pct() as f32 / 100.0,
                        format!("{:.0}%", snap.savings_pct()),
                        "SAVED",
                    );

                    ui.add_space(16.0);

                    ui.vertical(|ui| {
                        meta_row(
                            ui,
                            "CAPTURED",
                            &format!(
                                "{}  ({})",
                                format_relative_time(snap.created_at),
                                format_exact_time(snap.created_at)
                            ),
                            TEXT_BRIGHT,
                        );
                        ui.add_space(5.0);
                        meta_row(
                            ui,
                            "PAYLOAD",
                            &format!(
                                "{} files  •  {} -> {}",
                                snap.file_count,
                                format_bytes(snap.original_bytes),
                                format_bytes(snap.compressed_bytes)
                            ),
                            CYAN,
                        );
                        ui.add_space(5.0);
                        meta_row(
                            ui,
                            "SAVE PATH",
                            &truncate_path(&game.save_path.to_string_lossy(), 46),
                            TEXT_SOFT,
                        );
                        ui.add_space(5.0);
                        meta_row(
                            ui,
                            "PROTECTION",
                            "Auto [SAFETY] Backup taken before every restore",
                            EMERALD,
                        );
                    });
                });

                ui.add_space(18.0);

                // HERO TACTICAL ACTION DECK
                ui.horizontal(|ui| {
                    let warp_btn = egui::Button::new(
                        RichText::new("<<  ENGAGE TIME-WARP RESTORE")
                            .font(FontId::monospace(13.0))
                            .strong()
                            .color(Color32::from_rgb(12, 14, 22)),
                    )
                    .fill(AMBER)
                    .corner_radius(CornerRadius::same(8))
                    .min_size(Vec2::new(265.0, 40.0));
                    if ui.add(warp_btn).clicked() {
                        self.confirm_restore =
                            Some((game.id.clone(), snap.id.clone(), snap.label.clone()));
                    }

                    ui.add_space(8.0);

                    let pin_lbl = if snap.pinned { "★ UNPIN" } else { "☆ PIN" };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(pin_lbl)
                                    .font(FontId::monospace(11.5))
                                    .strong()
                                    .color(if snap.pinned { AMBER } else { TEXT_BRIGHT }),
                            )
                            .fill(BG_PANEL_HI)
                            .stroke(stroke(1.0, if snap.pinned { AMBER_DIM } else { BORDER_HI }))
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(82.0, 40.0)),
                        )
                        .clicked()
                    {
                        if let Ok(mut v) = self.vault.lock() {
                            let _ = v.toggle_pin(&game.id, &snap.id);
                        }
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("EXPORT")
                                    .font(FontId::monospace(11.5))
                                    .strong()
                                    .color(CYAN),
                            )
                            .fill(BG_PANEL_HI)
                            .stroke(stroke(1.0, CYAN_DIM))
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(78.0, 40.0)),
                        )
                        .clicked()
                    {
                        if let Some(dest) = rfd::FileDialog::new()
                            .set_file_name(format!("{}-{}.zip", game.id, snap.id))
                            .add_filter("ZIP Archive", &["zip"])
                            .save_file()
                        {
                            let res = self.vault.lock().unwrap().export_snapshot(
                                &game.id,
                                &snap.id,
                                &dest,
                            );
                            match res {
                                Ok(bytes) => self.notify(
                                    format!("Exported {} ({})", dest.display(), format_bytes(bytes)),
                                    EMERALD,
                                ),
                                Err(e) => self.notify(format!("Export failed: {e}"), CORAL),
                            }
                        }
                    }

                    let del_btn = egui::Button::new(
                        RichText::new("DEL")
                            .font(FontId::monospace(11.5))
                            .strong()
                            .color(if snap.pinned { TEXT_MUTE } else { CORAL }),
                    )
                    .fill(BG_PANEL_HI)
                    .stroke(stroke(1.0, BORDER))
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(54.0, 40.0));
                    if ui
                        .add_enabled(!snap.pinned, del_btn)
                        .on_disabled_hover_text("Unpin milestone first to delete")
                        .clicked()
                    {
                        let del_res =
                            self.vault
                                .lock()
                                .unwrap()
                                .delete_snapshot(&game.id, &snap.id);
                        match del_res {
                            Ok(()) => {
                                self.notify(format!("Deleted '{}'", snap.label), TEXT_SOFT);
                            }
                            Err(e) => self.notify(format!("Delete failed: {e}"), CORAL),
                        }
                    }
                });
            })
            .response;

        // Subtle HUD accent corners on Target Warp Console
        draw_hud_corners(ui.painter(), resp.rect.shrink(4.0), 10.0, AMBER_DIM);
    }

    /// Bottom-Right Console: Quick Checkpoint Drop Pod + Compact Synced Node Roster.
    fn draw_drop_pod_and_roster(&mut self, ui: &mut egui::Ui, game: &GameProfile) {
        // 1. Quick Checkpoint Drop Pod
        Frame::new()
            .fill(BG_PANEL)
            .stroke(stroke(1.2, VIOLET_DIM))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("DROP NEW CHECKPOINT")
                            .font(FontId::monospace(11.5))
                            .strong()
                            .color(VIOLET),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.checkbox(
                            &mut self.new_pinned,
                            RichText::new("★ Pin Milestone").size(11.5).color(AMBER),
                        );
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_label)
                            .desired_width((ui.available_width() - 150.0).max(120.0))
                            .hint_text("Label (e.g. Before Final Boss)..."),
                    );
                    let drop_btn = egui::Button::new(
                        RichText::new("+ DROP NOW")
                            .font(FontId::monospace(12.0))
                            .strong()
                            .color(TEXT_BRIGHT),
                    )
                    .fill(VIOLET)
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(132.0, 30.0));
                    if ui.add(drop_btn).clicked() {
                        let res = self.vault.lock().unwrap().create_snapshot(
                            &game.id,
                            self.new_label.clone(),
                            self.new_note.clone(),
                            SnapshotTrigger::Manual,
                            self.new_pinned,
                            false,
                        );
                        match res {
                            Ok(BackupOutcome::Created(s)) => {
                                self.selected_snap_id = Some(s.id.clone());
                                self.new_label.clear();
                                self.new_note.clear();
                                self.new_pinned = false;
                                self.notify(
                                    format!(
                                        "CHECKPOINT DROPPED: '{}' ({:.0}% compressed)",
                                        s.label,
                                        s.savings_pct()
                                    ),
                                    EMERALD,
                                );
                            }
                            Ok(BackupOutcome::SkippedUnchanged) => {
                                self.notify("No changes since last checkpoint.", CYAN);
                            }
                            Err(e) => self.notify(format!("Backup error: {e}"), CORAL),
                        }
                    }
                });
            });

        ui.add_space(10.0);

        // 2. Compact Chronological Node Jump Roster (synced with Orbital Timeline above!)
        Frame::new()
            .fill(BG_PANEL)
            .stroke(stroke(1.0, BORDER))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_min_height(ui.available_height());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("CHECKPOINT LOG")
                            .font(FontId::monospace(11.0))
                            .strong()
                            .color(TEXT_MUTE),
                    );
                    ui.checkbox(
                        &mut self.pinned_only,
                        RichText::new("★").size(12.0).color(AMBER),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.search_filter)
                                .desired_width(145.0)
                                .hint_text("Filter..."),
                        );
                    });
                });
                ui.add_space(6.0);

                let q = self.search_filter.trim().to_ascii_lowercase();
                let list: Vec<&Snapshot> = game
                    .snapshots
                    .iter()
                    .filter(|s| !self.pinned_only || s.pinned)
                    .filter(|s| q.is_empty() || s.label.to_ascii_lowercase().contains(&q))
                    .collect();

                egui::ScrollArea::vertical()
                    .id_salt("checkpoint_roster")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if list.is_empty() {
                            ui.label(
                                RichText::new("No matching checkpoints.")
                                    .size(12.0)
                                    .color(TEXT_MUTE),
                            );
                            return;
                        }

                        for snap in list {
                            let is_sel = self.selected_snap_id.as_deref() == Some(&snap.id);
                            let fill = if is_sel { BG_PANEL_HI } else { BG_WELL };
                            let border_c = if is_sel {
                                if snap.pinned {
                                    AMBER
                                } else {
                                    VIOLET
                                }
                            } else {
                                BORDER
                            };

                            let r = Frame::new()
                                .fill(fill)
                                .stroke(stroke(if is_sel { 1.3 } else { 1.0 }, border_c))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let col = if snap.pinned {
                                            AMBER
                                        } else {
                                            trigger_colors(snap.trigger).1
                                        };
                                        let (drect, _) = ui
                                            .allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                        ui.painter().circle_filled(drect.center(), 3.5, col);

                                        ui.label(
                                            RichText::new(truncate_str(&snap.label, 28))
                                                .size(12.5)
                                                .strong()
                                                .color(if is_sel {
                                                    TEXT_BRIGHT
                                                } else {
                                                    TEXT_SOFT
                                                }),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format_relative_time(
                                                        snap.created_at,
                                                    ))
                                                    .font(FontId::monospace(10.5))
                                                    .color(TEXT_MUTE),
                                                );
                                                if snap.pinned {
                                                    ui.label(
                                                        RichText::new("★").size(11.5).color(AMBER),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click());

                            if r.clicked() {
                                self.selected_snap_id = Some(snap.id.clone());
                            }
                            ui.add_space(5.0);
                        }
                    });
            });
    }

    fn draw_empty_portal(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let painter = ui.painter_at(rect);
        let center = Pos2::new(rect.center().x, rect.top() + 170.0);
        for r in [70.0_f32, 115.0, 165.0] {
            painter.circle_stroke(
                center,
                r,
                stroke(1.0, Color32::from_rgba_unmultiplied(147, 102, 255, 38)),
            );
        }

        ui.vertical_centered(|ui| {
            ui.add_space(105.0);
            if let Some(tex) = &self.logo_tex {
                ui.add(
                    egui::Image::new(tex)
                        .fit_to_exact_size(Vec2::splat(92.0))
                        .corner_radius(CornerRadius::same(18)),
                );
            }
            ui.add_space(28.0);
            ui.label(
                RichText::new("CHRONO-DECK READY")
                    .font(FontId::monospace(13.0))
                    .strong()
                    .color(AMBER),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("Never Lose a Game Save Again")
                    .size(30.0)
                    .strong()
                    .color(TEXT_BRIGHT),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    "Scan your installed PC games, add any custom save folder, or launch the safe 4-game Demo Vault.",
                )
                .size(14.0)
                .color(TEXT_SOFT),
            );
            ui.add_space(28.0);

            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 570.0).max(0.0) * 0.5);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("SCAN INSTALLED GAMES")
                                .font(FontId::monospace(12.5))
                                .strong()
                                .color(Color32::from_rgb(12, 14, 22)),
                        )
                        .fill(AMBER)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(190.0, 44.0)),
                    )
                    .clicked()
                {
                    self.scanned_presets = scan_known_games();
                    self.show_scan_modal = true;
                }
                ui.add_space(12.0);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("+ ADD GAME FOLDER")
                                .font(FontId::monospace(12.5))
                                .strong()
                                .color(TEXT_BRIGHT),
                        )
                        .fill(VIOLET)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(176.0, 44.0)),
                    )
                    .clicked()
                {
                    self.show_add_modal = true;
                }
                ui.add_space(12.0);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("TRY SAFE DEMO VAULT")
                                .font(FontId::monospace(12.5))
                                .strong()
                                .color(CYAN),
                        )
                        .fill(BG_PANEL)
                        .stroke(stroke(1.2, CYAN))
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(180.0, 44.0)),
                    )
                    .clicked()
                {
                    self.trigger_demo_setup();
                }
            });
        });
    }

    fn draw_modals(&mut self, ctx: &egui::Context) {
        // 1. Add Custom Game Modal
        if self.show_add_modal {
            let mut open = self.show_add_modal;
            egui::Window::new("Dock New Game Cartridge")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(480.0, 290.0))
                .show(ctx, |ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Game Name").size(12.5).color(TEXT_SOFT));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.add_name)
                            .desired_width(f32::INFINITY)
                            .hint_text("e.g. Elden Ring, Minecraft World, GTA V..."),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Genre / Category")
                            .size(12.5)
                            .color(TEXT_SOFT),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.add_category)
                            .desired_width(f32::INFINITY)
                            .hint_text("Soulslike RPG, Sandbox, Open World..."),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Save Folder Path")
                            .size(12.5)
                            .color(TEXT_SOFT),
                    );
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.add_path)
                                .desired_width(ui.available_width() - 110.0)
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
                        ui.checkbox(&mut self.add_auto_watch, "Auto-Watch");
                        ui.add_space(10.0);
                        ui.label("Every(m):");
                        ui.add(egui::DragValue::new(&mut self.add_interval_mins).range(1..=120));
                        ui.add_space(10.0);
                        ui.label("Keep:");
                        ui.add(egui::DragValue::new(&mut self.add_max_unpinned).range(3..=100));
                    });

                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ DOCK GAME & BACK UP")
                                        .font(FontId::monospace(12.0))
                                        .strong()
                                        .color(TEXT_BRIGHT),
                                )
                                .fill(VIOLET)
                                .corner_radius(CornerRadius::same(7))
                                .min_size(Vec2::new(210.0, 34.0)),
                            )
                            .clicked()
                        {
                            let path = PathBuf::from(self.add_path.trim());
                            if self.add_name.trim().is_empty() || self.add_path.trim().is_empty() {
                                self.notify("Enter a game name and save folder path.", CORAL);
                            } else {
                                let res = self.vault.lock().unwrap().add_game(
                                    self.add_name.clone(),
                                    path,
                                    self.add_category.clone(),
                                    self.add_auto_watch,
                                    self.add_interval_mins,
                                    self.add_max_unpinned,
                                );
                                match res {
                                    Ok(profile) => {
                                        let gid = profile.id.clone();
                                        let gname = profile.name.clone();
                                        let snap_id =
                                            match self.vault.lock().unwrap().create_snapshot(
                                                &gid,
                                                "Initial Save Backup",
                                                "Captured automatically when docked in SaveWarp.",
                                                SnapshotTrigger::Manual,
                                                true,
                                                false,
                                            ) {
                                                Ok(BackupOutcome::Created(s)) => Some(s.id),
                                                _ => None,
                                            };
                                        self.selected_game_id = Some(gid);
                                        self.selected_snap_id = snap_id;
                                        self.add_name.clear();
                                        self.add_path.clear();
                                        self.show_add_modal = false;
                                        self.notify(format!("Docked '{gname}'!"), EMERALD);
                                    }
                                    Err(e) => self.notify(format!("{e}"), CORAL),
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
            let tracked_paths: Vec<PathBuf> = self
                .vault
                .lock()
                .unwrap()
                .games()
                .iter()
                .map(|g| g.save_path.clone())
                .collect();

            egui::Window::new("PC Game Auto-Scanner")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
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
                                "Detected {detected_count} installed games across {} presets.",
                                self.scanned_presets.len()
                            ))
                            .size(13.0)
                            .color(TEXT_BRIGHT),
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
                                            "No preset games found in default folders.\nUncheck 'Detected only' to browse all 25 presets, or click '+ ADD' for any folder!",
                                        )
                                        .color(TEXT_SOFT),
                                    );
                                });
                                return;
                            }

                            for preset in list {
                                let already = tracked_paths.iter().any(|tp| tp == &preset.path);
                                Frame::new()
                                    .fill(BG_PANEL)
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
                                                            .color(TEXT_BRIGHT),
                                                    );
                                                    hud_chip(
                                                        ui,
                                                        preset.category,
                                                        VIOLET_DIM,
                                                        TEXT_BRIGHT,
                                                    );
                                                    if preset.detected_on_disk {
                                                        hud_chip(
                                                            ui,
                                                            "DETECTED",
                                                            EMERALD_DIM,
                                                            EMERALD,
                                                        );
                                                    }
                                                });
                                                ui.label(
                                                    RichText::new(
                                                        preset.path.to_string_lossy().as_ref(),
                                                    )
                                                    .font(FontId::monospace(10.5))
                                                    .color(TEXT_MUTE),
                                                );
                                            });
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if already {
                                                        ui.label(
                                                            RichText::new("DOCKED")
                                                                .font(FontId::monospace(11.0))
                                                                .color(EMERALD),
                                                        );
                                                    } else if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("+ DOCK")
                                                                    .font(FontId::monospace(11.0))
                                                                    .strong()
                                                                    .color(TEXT_BRIGHT),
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
                        let res = self.vault.lock().unwrap().add_game(
                            preset.name,
                            preset.path,
                            preset.category,
                            true,
                            10,
                            25,
                        );
                        match res {
                            Ok(profile) => {
                                let snap_id = match self.vault.lock().unwrap().create_snapshot(
                                    &profile.id,
                                    "Initial Auto-Detected Backup",
                                    "Captured on first scan.",
                                    SnapshotTrigger::Manual,
                                    true,
                                    false,
                                ) {
                                    Ok(BackupOutcome::Created(s)) => Some(s.id),
                                    _ => None,
                                };
                                self.selected_game_id = Some(profile.id);
                                self.selected_snap_id = snap_id;
                                self.notify(
                                    format!("Docked '{}' with initial backup!", profile.name),
                                    EMERALD,
                                );
                            }
                            Err(e) => self.notify(format!("{e}"), CORAL),
                        }
                    }
                });
            if !open {
                self.show_scan_modal = false;
            }
        }

        // 3. Confirm Time-Warp Restore Modal
        if let Some((game_id, snap_id, label)) = self.confirm_restore.clone() {
            egui::Window::new("Engage Time-Warp Restore")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(450.0, 185.0))
                .show(ctx, |ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("Rewind save to '{}'?", label))
                            .size(16.5)
                            .strong()
                            .color(TEXT_BRIGHT),
                    );
                    ui.add_space(8.0);
                    Frame::new()
                        .fill(EMERALD_DIM)
                        .stroke(stroke(1.0, EMERALD))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(
                                    "SAFETY SHIELD ACTIVE: Your current live save is backed up automatically before restoring — you can always undo!",
                                )
                                .size(12.0)
                                .color(EMERALD),
                            );
                        });
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("<< ENGAGE TIME-WARP")
                                        .font(FontId::monospace(12.5))
                                        .strong()
                                        .color(Color32::from_rgb(12, 14, 22)),
                                )
                                .fill(AMBER)
                                .corner_radius(CornerRadius::same(7))
                                .min_size(Vec2::new(190.0, 34.0)),
                            )
                            .clicked()
                        {
                            let res = self
                                .vault
                                .lock()
                                .unwrap()
                                .restore_snapshot(&game_id, &snap_id);
                            match res {
                                Ok(out) => {
                                    let note = if out.safety_snapshot.is_some() {
                                        " [SAFETY backup saved]"
                                    } else {
                                        ""
                                    };
                                    self.notify(
                                        format!(
                                            "WARP COMPLETE -> '{}' ({} files){note}",
                                            out.restored_label, out.restored_files
                                        ),
                                        EMERALD,
                                    );
                                }
                                Err(e) => self.notify(format!("Restore failed: {e}"), CORAL),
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
            egui::Window::new("Undock Game Cartridge")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(400.0, 150.0))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!("Stop tracking '{}'?", game_name))
                            .size(15.0)
                            .strong()
                            .color(TEXT_BRIGHT),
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
                                egui::Button::new(RichText::new("Remove").color(TEXT_BRIGHT))
                                    .fill(CORAL)
                                    .corner_radius(CornerRadius::same(6)),
                            )
                            .clicked()
                        {
                            let next_game = {
                                let mut v = self.vault.lock().unwrap();
                                let _ = v.remove_game(&game_id, self.remove_delete_archives);
                                v.games().first().cloned()
                            };
                            if let Some(g) = next_game {
                                self.select_game(&g);
                            } else {
                                self.selected_game_id = None;
                                self.selected_snap_id = None;
                            }
                            self.confirm_remove_game = None;
                            self.notify(format!("Undocked '{game_name}'."), TEXT_SOFT);
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_remove_game = None;
                        }
                    });
                });
        }
    }

    fn trigger_demo_setup(&mut self) {
        let res = self.vault.lock().unwrap().setup_demo_showcase();
        match res {
            Ok(first_id) => {
                let first_game = self.vault.lock().unwrap().get_game(&first_id).cloned();
                if let Some(g) = first_game {
                    self.select_game(&g);
                }
                self.notify(
                    "Demo Vault loaded — click any Orbital Node on the timeline to aim the Time-Warp Arc!",
                    EMERALD,
                );
            }
            Err(e) => self.notify(format!("Demo error: {e}"), CORAL),
        }
    }
}

impl eframe::App for SaveWarpApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_watcher_events();
        // Ultra-low CPU idle cadence (0.0% CPU while gaming!)
        ctx.request_repaint_after(Duration::from_secs(2));

        self.draw_command_deck(ctx);
        self.draw_workspace(ctx);
        self.draw_modals(ctx);

        // Optional built-in OpenGL framebuffer screenshot mode (`--screenshot <path>`)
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

/// Draw a sleek game cartridge pill with neon left accent bar and live status dot.
fn draw_game_cartridge(
    ui: &mut egui::Ui,
    game: &GameProfile,
    selected: bool,
    accent: Color32,
) -> bool {
    let fill = if selected { BG_PANEL_HI } else { BG_PANEL };
    let border_col = if selected { accent } else { BORDER };

    let resp = Frame::new()
        .fill(fill)
        .stroke(stroke(if selected { 1.5 } else { 1.0 }, border_col))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin {
            left: 14,
            right: 12,
            top: 6,
            bottom: 6,
        })
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let dot_c = if !game.save_path_exists() {
                        CORAL
                    } else if game.auto_watch {
                        EMERALD
                    } else {
                        TEXT_MUTE
                    };
                    let (dr, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                    ui.painter().circle_filled(dr.center(), 3.2, dot_c);
                    ui.label(
                        RichText::new(truncate_str(&game.name, 24))
                            .size(12.5)
                            .strong()
                            .color(if selected { TEXT_BRIGHT } else { TEXT_SOFT }),
                    );
                });
                ui.label(
                    RichText::new(format!(
                        "{} • {} saves",
                        game.category,
                        game.snapshots.len()
                    ))
                    .font(FontId::monospace(10.0))
                    .color(if selected { accent } else { TEXT_MUTE }),
                );
            });
        })
        .response
        .interact(Sense::click());

    // Paint vertical neon cartridge stripe along the left edge
    let stripe = Rect::from_min_max(
        Pos2::new(resp.rect.left() + 3.0, resp.rect.top() + 5.0),
        Pos2::new(resp.rect.left() + 6.5, resp.rect.bottom() - 5.0),
    );
    ui.painter().rect_filled(stripe, 2.0, accent);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// Custom GPU-painted circular Donut Gauge for Compression Space Saved!
fn draw_compression_ring(ui: &mut egui::Ui, frac: f32, big_label: String, sub_label: &str) {
    let size = 94.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();
    let radius = 38.0;

    // Background ring track
    painter.circle_stroke(center, radius, stroke(7.0, BG_WELL));

    // Active progress arc
    let segments = 40;
    let clamped = frac.clamp(0.02, 1.0);
    let end_angle = -TAU * 0.25 + clamped * TAU;
    let start_angle = -TAU * 0.25;
    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let a = start_angle + t * (end_angle - start_angle);
        pts.push(Pos2::new(
            center.x + radius * a.cos(),
            center.y + radius * a.sin(),
        ));
    }
    painter.add(Shape::line(pts, stroke(7.0, EMERALD)));

    painter.text(
        Pos2::new(center.x, center.y - 6.0),
        Align2::CENTER_CENTER,
        big_label,
        FontId::monospace(18.0),
        TEXT_BRIGHT,
    );
    painter.text(
        Pos2::new(center.x, center.y + 13.0),
        Align2::CENTER_CENTER,
        sub_label,
        FontId::monospace(9.5),
        EMERALD,
    );
}

/// Paint subtle sci-fi / tactical gaming corner brackets around a panel.
fn draw_hud_corners(painter: &egui::Painter, rect: Rect, len: f32, col: Color32) {
    let st = stroke(1.8, col);
    // Top-left
    painter.line_segment(
        [rect.left_top(), Pos2::new(rect.left() + len, rect.top())],
        st,
    );
    painter.line_segment(
        [rect.left_top(), Pos2::new(rect.left(), rect.top() + len)],
        st,
    );
    // Top-right
    painter.line_segment(
        [rect.right_top(), Pos2::new(rect.right() - len, rect.top())],
        st,
    );
    painter.line_segment(
        [rect.right_top(), Pos2::new(rect.right(), rect.top() + len)],
        st,
    );
    // Bottom-left
    painter.line_segment(
        [
            rect.left_bottom(),
            Pos2::new(rect.left() + len, rect.bottom()),
        ],
        st,
    );
    painter.line_segment(
        [
            rect.left_bottom(),
            Pos2::new(rect.left(), rect.bottom() - len),
        ],
        st,
    );
    // Bottom-right
    painter.line_segment(
        [
            rect.right_bottom(),
            Pos2::new(rect.right() - len, rect.bottom()),
        ],
        st,
    );
    painter.line_segment(
        [
            rect.right_bottom(),
            Pos2::new(rect.right(), rect.bottom() - len),
        ],
        st,
    );
}

fn sample_quad_bezier(p0: Pos2, p1: Pos2, p2: Pos2, steps: usize) -> Vec<Pos2> {
    let mut out = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let mt = 1.0 - t;
        let x = mt * mt * p0.x + 2.0 * mt * t * p1.x + t * t * p2.x;
        let y = mt * mt * p0.y + 2.0 * mt * t * p1.y + t * t * p2.y;
        out.push(Pos2::new(x, y));
    }
    out
}

fn meta_row(ui: &mut egui::Ui, key: &str, val: &str, col: Color32) {
    ui.horizontal(|ui| {
        ui.add_sized(
            Vec2::new(82.0, 16.0),
            egui::Label::new(
                RichText::new(key)
                    .font(FontId::monospace(10.5))
                    .color(TEXT_MUTE),
            ),
        );
        ui.label(RichText::new(val).font(FontId::monospace(11.5)).color(col));
    });
}

fn telemetry_badge(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    Frame::new()
        .fill(BG_WELL)
        .stroke(stroke(1.0, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(label)
                        .font(FontId::monospace(9.5))
                        .color(TEXT_MUTE),
                );
                ui.label(
                    RichText::new(value)
                        .font(FontId::monospace(12.0))
                        .strong()
                        .color(accent),
                );
            });
        });
}

fn hud_chip(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .font(FontId::monospace(10.0))
                    .strong()
                    .color(fg),
            );
        });
}

fn genre_accent(category: &str) -> Color32 {
    let lc = category.to_ascii_lowercase();
    if lc.contains("soul") || lc.contains("rogue") {
        VIOLET
    } else if lc.contains("sand") || lc.contains("cozy") || lc.contains("surv") {
        EMERALD
    } else if lc.contains("metro") || lc.contains("sci") || lc.contains("fact") {
        CYAN
    } else {
        AMBER
    }
}

fn trigger_colors(trigger: SnapshotTrigger) -> (Color32, Color32) {
    match trigger {
        SnapshotTrigger::Manual => (VIOLET_DIM, TEXT_BRIGHT),
        SnapshotTrigger::AutoWatch => (CYAN_DIM, CYAN),
        SnapshotTrigger::PreRestoreSafety => (EMERALD_DIM, EMERALD),
        SnapshotTrigger::Demo => (AMBER_DIM, AMBER),
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let mut cut: String = chars
            .into_iter()
            .take(max_chars.saturating_sub(2))
            .collect();
        cut.push_str("..");
        cut
    }
}

fn truncate_path(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let tail: String = chars[chars.len() - (max_chars - 3)..].iter().collect();
        format!("...{tail}")
    }
}

#[inline]
fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

fn load_logo_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let img = image::load_from_memory(ICON_PNG).ok()?.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_img = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("savewarp_logo", color_img, TextureOptions::LINEAR))
}

fn apply_chrono_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_DECK;
    visuals.panel_fill = BG_VOID;
    visuals.extreme_bg_color = BG_WELL;
    visuals.faint_bg_color = BG_PANEL;
    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = stroke(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = stroke(1.0, TEXT_BRIGHT);
    visuals.widgets.inactive.bg_fill = BG_PANEL;
    visuals.widgets.inactive.bg_stroke = stroke(1.0, BORDER);
    visuals.widgets.hovered.bg_fill = BG_PANEL_HI;
    visuals.widgets.hovered.bg_stroke = stroke(1.2, VIOLET);
    visuals.widgets.active.bg_fill = VIOLET_DIM;
    visuals.selection.bg_fill = VIOLET_DIM;
    visuals.selection.stroke = stroke(1.0, VIOLET);
    ctx.set_visuals(visuals);
}
