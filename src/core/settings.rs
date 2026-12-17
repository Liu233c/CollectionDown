use crate::core::{app_data_dir, default_download_dir};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: String, // "Default" | "Light" | "Dark"
    pub save_dir: String,
    pub create_subfolder: bool,
    pub download_video_default: bool,
    pub display_emoji_default: bool,
    pub max_concurrent_downloads: u8,
    pub recent_searches: Vec<String>,
    pub window_width: i32,
    pub window_height: i32,
    pub has_saved_window_size: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "Default".to_string(),
            save_dir: default_download_dir(),
            create_subfolder: true,
            download_video_default: true,
            display_emoji_default: false,
            max_concurrent_downloads: 4,
            recent_searches: Vec::new(),
            window_width: 880,
            window_height: 620,
            has_saved_window_size: false,
        }
    }
}

static SETTINGS: OnceLock<RwLock<AppSettings>> = OnceLock::new();

fn settings_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

fn store() -> &'static RwLock<AppSettings> {
    SETTINGS.get_or_init(|| {
        let loaded = std::fs::read_to_string(settings_path())
            .ok()
            .and_then(|s| serde_json::from_str::<AppSettings>(&s).ok())
            .unwrap_or_default();
        RwLock::new(loaded)
    })
}

pub fn init() {
    let _ = store();
}

pub fn get() -> AppSettings {
    store().read().map(|g| g.clone()).unwrap_or_default()
}

pub fn update<F: FnOnce(&mut AppSettings)>(f: F) {
    if let Ok(mut g) = store().write() {
        f(&mut g);
        if let Ok(json) = serde_json::to_string_pretty(&*g) {
            let _ = std::fs::write(settings_path(), json);
        }
    }
}

pub fn save_window_size(w: i32, h: i32) {
    if w >= 720 && h >= 540 {
        update(|s| {
            s.window_width = w;
            s.window_height = h;
            s.has_saved_window_size = true;
        });
    }
}

pub fn add_recent_search(keyword: &str) {
    let kw = keyword.trim();
    if kw.is_empty() {
        return;
    }
    update(|s| {
        s.recent_searches.retain(|x| x != kw);
        s.recent_searches.insert(0, kw.to_string());
        if s.recent_searches.len() > 8 {
            s.recent_searches.truncate(8);
        }
    });
}

pub fn clear_recent_searches() {
    update(|s| s.recent_searches.clear());
}
