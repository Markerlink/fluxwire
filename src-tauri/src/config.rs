use crate::models::{CustomAlertRule, OverlayTheme};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedChannel {
    pub platform: String,
    pub channel: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub channels: Vec<SavedChannel>,
    pub theme: OverlayTheme,
    pub chat_theme: OverlayTheme,
    pub da_token: String,
    pub donatty_token: String,
    pub streamelements_jwt: String,
    pub streamlabs_token: String,
    pub boosty_slug: String,
    pub stop_words: Vec<String>,
    pub tts_enabled: bool,
    pub tts_donations_only: bool,
    pub tts_voice: String,
    pub chat_always_on_top: bool,
    pub chat_width: u32,
    pub chat_height: u32,
    pub chat_compact: bool,
    pub auto_open_chat: bool,
    pub window_opacity: f32,
    pub custom_alerts: Vec<CustomAlertRule>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            channels: Vec::new(),
            theme: OverlayTheme::default(),
            chat_theme: OverlayTheme::default_chat_window(),
            da_token: String::new(),
            donatty_token: String::new(),
            streamelements_jwt: String::new(),
            streamlabs_token: String::new(),
            boosty_slug: String::new(),
            stop_words: vec!["спам".into(), "реклама".into()],
            tts_enabled: true,
            tts_donations_only: false,
            tts_voice: "male_maxim".into(),
            chat_always_on_top: true,
            chat_width: 420,
            chat_height: 620,
            chat_compact: false,
            auto_open_chat: false,
            window_opacity: 1.0,
            custom_alerts: vec![CustomAlertRule {
                id: "default-1".into(),
                name: "Команда !привет".into(),
                trigger_type: "command".into(),
                match_value: "!привет".into(),
                title_template: "Приветствие от {user}".into(),
                message_template: "{user} передаёт привет на {platform}!".into(),
                accent_color: "#38bdf8".into(),
                enabled: true,
            trigger_words: Vec::new(),
            video_url: String::new(),
            audio_url: String::new(),
            duration_sec: 6,
            volume: 0.85,
}],
        }
    }
}

fn get_config_path() -> PathBuf {
    if let Some(proj_dirs) = ProjectDirs::from("io", "fluxwire", "client") {
        let dir = proj_dirs.config_dir();
        let _ = fs::create_dir_all(dir);
        dir.join("config.json")
    } else {
        PathBuf::from("config.json")
    }
}

pub fn load_config() -> AppConfig {
    let path = get_config_path();
    if let Ok(data) = fs::read_to_string(path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&data) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config(cfg: &AppConfig) {
    let path = get_config_path();
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, json);
    }
}
