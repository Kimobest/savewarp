use directories::UserDirs;
use std::env;
use std::path::PathBuf;

/// A known popular PC game save location preset.
#[derive(Debug, Clone)]
pub struct GamePreset {
    pub name: &'static str,
    pub category: &'static str,
    pub path: PathBuf,
    pub detected_on_disk: bool,
}

/// Scan standard OS locations (`%APPDATA%`, `%LOCALAPPDATA%`, `Documents`, `Saved Games`)
/// for 25+ popular PC games so gamers can add installed games with a single click.
pub fn scan_known_games() -> Vec<GamePreset> {
    let roaming = env::var_os("APPDATA").map(PathBuf::from);
    let local = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let user_profile = env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| UserDirs::new().map(|u| u.home_dir().to_path_buf()));
    let docs = UserDirs::new()
        .and_then(|u| u.document_dir().map(PathBuf::from))
        .or_else(|| user_profile.as_ref().map(|h| h.join("Documents")));

    let locallow = user_profile
        .as_ref()
        .map(|h| h.join("AppData").join("LocalLow"));
    let saved_games = user_profile.as_ref().map(|h| h.join("Saved Games"));

    #[allow(unused_mut)]
    let mut candidates: Vec<(&'static str, &'static str, Option<PathBuf>)> = vec![
        (
            "Minecraft (Java Edition)",
            "Sandbox",
            roaming.as_ref().map(|p| p.join(".minecraft").join("saves")),
        ),
        (
            "Elden Ring",
            "Soulslike RPG",
            roaming.as_ref().map(|p| p.join("EldenRing")),
        ),
        (
            "Dark Souls III",
            "Soulslike RPG",
            roaming.as_ref().map(|p| p.join("DarkSoulsIII")),
        ),
        (
            "Sekiro: Shadows Die Twice",
            "Action RPG",
            roaming.as_ref().map(|p| p.join("Sekiro")),
        ),
        (
            "Cyberpunk 2077",
            "Open World RPG",
            saved_games
                .as_ref()
                .map(|p| p.join("CD Projekt Red").join("Cyberpunk 2077")),
        ),
        (
            "The Witcher 3",
            "Open World RPG",
            docs.as_ref()
                .map(|p| p.join("The Witcher 3").join("gamesaves")),
        ),
        (
            "Baldur's Gate 3",
            "CRPG",
            local.as_ref().map(|p| {
                p.join("Larian Studios")
                    .join("Baldur's Gate 3")
                    .join("PlayerProfiles")
            }),
        ),
        (
            "Grand Theft Auto V",
            "Open World",
            docs.as_ref()
                .map(|p| p.join("Rockstar Games").join("GTA V").join("Profiles")),
        ),
        (
            "Red Dead Redemption 2",
            "Open World",
            docs.as_ref().map(|p| {
                p.join("Rockstar Games")
                    .join("Red Dead Redemption 2")
                    .join("Profiles")
            }),
        ),
        (
            "Hollow Knight",
            "Metroidvania",
            locallow
                .as_ref()
                .map(|p| p.join("Team Cherry").join("Hollow Knight")),
        ),
        (
            "Stardew Valley",
            "Cozy Sim",
            roaming
                .as_ref()
                .map(|p| p.join("StardewValley").join("Saves")),
        ),
        (
            "Terraria",
            "Sandbox",
            docs.as_ref().map(|p| p.join("My Games").join("Terraria")),
        ),
        (
            "Skyrim Special Edition",
            "Open World RPG",
            docs.as_ref().map(|p| {
                p.join("My Games")
                    .join("Skyrim Special Edition")
                    .join("Saves")
            }),
        ),
        (
            "Fallout 4",
            "Open World RPG",
            docs.as_ref()
                .map(|p| p.join("My Games").join("Fallout4").join("Saves")),
        ),
        (
            "Hades",
            "Roguelike",
            saved_games.as_ref().map(|p| p.join("Hades")),
        ),
        (
            "Hades II",
            "Roguelike",
            saved_games.as_ref().map(|p| p.join("Hades II")),
        ),
        (
            "Valheim",
            "Survival",
            locallow
                .as_ref()
                .map(|p| p.join("IronGate").join("Valheim")),
        ),
        (
            "Palworld",
            "Survival",
            local
                .as_ref()
                .map(|p| p.join("Pal").join("Saved").join("SaveGames")),
        ),
        (
            "Factorio",
            "Factory Sim",
            roaming.as_ref().map(|p| p.join("Factorio").join("saves")),
        ),
        (
            "RimWorld",
            "Colony Sim",
            locallow.as_ref().map(|p| {
                p.join("Ludeon Studios")
                    .join("RimWorld by Ludeon Studios")
                    .join("Saves")
            }),
        ),
        (
            "Satisfactory",
            "Factory Sim",
            local
                .as_ref()
                .map(|p| p.join("FactoryGame").join("Saved").join("SaveGames")),
        ),
        (
            "Subnautica",
            "Survival",
            locallow.as_ref().map(|p| {
                p.join("Unknown Worlds")
                    .join("Subnautica")
                    .join("Subnautica")
                    .join("SavedGames")
            }),
        ),
        (
            "No Man's Sky",
            "Sci-Fi Exploration",
            roaming.as_ref().map(|p| p.join("HelloGames").join("NMS")),
        ),
        (
            "Cuphead",
            "Platformer",
            roaming.as_ref().map(|p| p.join("Cuphead")),
        ),
        (
            "Lies of P",
            "Soulslike RPG",
            local
                .as_ref()
                .map(|p| p.join("LiesofP").join("Saved").join("SaveGames")),
        ),
    ];

    // On Linux / macOS, also check standard Steam/home locations for Minecraft & Stardew
    #[cfg(not(target_os = "windows"))]
    if let Some(home) = &user_profile {
        candidates.push((
            "Minecraft (Unix/macOS)",
            "Sandbox",
            Some(home.join(".minecraft").join("saves")),
        ));
        candidates.push((
            "Stardew Valley (Unix/macOS)",
            "Cozy Sim",
            Some(home.join(".config").join("StardewValley").join("Saves")),
        ));
    }

    let mut presets: Vec<GamePreset> = candidates
        .into_iter()
        .filter_map(|(name, category, opt_path)| {
            let path = opt_path?;
            let detected = path.exists();
            Some(GamePreset {
                name,
                category,
                path,
                detected_on_disk: detected,
            })
        })
        .collect();

    // Sort detected games first, then alphabetically
    presets.sort_by(|a, b| {
        b.detected_on_disk
            .cmp(&a.detected_on_disk)
            .then_with(|| a.name.cmp(b.name))
    });
    presets
}
