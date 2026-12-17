#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use savewarp::app::{load_window_icon, SaveWarpApp};
use savewarp::vault::Vault;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let demo_mode = args.iter().any(|a| a == "--demo");

    let custom_vault: Option<PathBuf> = args
        .windows(2)
        .find(|w| w[0] == "--vault")
        .map(|w| PathBuf::from(&w[1]));

    let screenshot_out: Option<PathBuf> = args
        .windows(2)
        .find(|w| w[0] == "--screenshot")
        .map(|w| PathBuf::from(&w[1]));

    let vault_dir = custom_vault.unwrap_or_else(|| {
        if demo_mode {
            std::env::temp_dir().join("savewarp-demo-vault")
        } else {
            Vault::default_root_dir()
        }
    });

    let mut vault = Vault::open(&vault_dir).expect("failed to initialize SaveWarp vault");
    if demo_mode && vault.games().is_empty() {
        let _ = vault.setup_demo_showcase();
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("SaveWarp — Game Save Time Machine")
        .with_inner_size([1160.0, 740.0])
        .with_min_inner_size([880.0, 560.0]);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "SaveWarp",
        options,
        Box::new(move |cc| Ok(Box::new(SaveWarpApp::new(cc, vault, screenshot_out)))),
    )
}
