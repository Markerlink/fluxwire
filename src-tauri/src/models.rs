use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event_type", content = "payload")]
pub enum FluxEvent {
    Chat(ChatMessage),
    Alert(StreamAlert),
    ChannelPoints(ChannelPointsEvent),
    Status(PlatformStatus),
    Theme(OverlayTheme),
    ChatTheme(OverlayTheme),
    Settings(AppSettingsEvent),
    Stats(StreamStats),
    ChannelsUpdated(Vec<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamStats {
    pub platform: Platform,
    pub channel: String,
    pub viewers: Option<u64>,
    pub likes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelPointsEvent {
    pub id: String,
    pub platform: Platform,
    pub channel: String,
    pub username: String,
    pub reward_title: String,
    pub cost: u64,
    pub user_input: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomAlertRule {
    pub id: String,
    pub name: String,
    pub trigger_type: String,
    pub match_value: String,
    pub title_template: String,
    pub message_template: String,
    pub accent_color: String,
    pub enabled: bool,

    #[serde(default)]
    pub trigger_words: Vec<String>,
    #[serde(default)]
    pub video_url: String,
    #[serde(default)]
    pub audio_url: String,
    #[serde(default = "default_alert_duration")]
    pub duration_sec: u32,
    #[serde(default = "default_alert_volume")]
    pub volume: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettingsEvent {
    pub tts_enabled: bool,
    pub tts_donations_only: bool,
    pub tts_voice: String,
    pub chat_always_on_top: bool,
    pub chat_width: u32,
    pub chat_height: u32,
    pub chat_compact: bool,
    pub auto_open_chat: bool,
    pub window_opacity: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayTheme {
    pub theme_id: String,
    pub font_family: String,
    pub font_size: u32,
    pub bg_opacity: f32,
    pub card_bg: String,
    pub text_color: String,
    pub accent_color: String,
    pub border_radius: u32,
    pub hide_after_sec: u32,
    pub show_platform: bool,
    pub show_badges: bool,
    pub emote_size: u32,
    pub badge_scale: f32,
}

impl Default for OverlayTheme {
    fn default() -> Self {
        Self {
            theme_id: "obsidian-slate".to_string(),
            font_family: "'Inter', 'Segoe UI', sans-serif".to_string(),
            font_size: 16,
            bg_opacity: 0.88,
            card_bg: "#0f1117".to_string(),
            text_color: "#f1f5f9".to_string(),
            accent_color: "#38bdf8".to_string(),
            border_radius: 10,
            hide_after_sec: 0,
            show_platform: true,
            show_badges: true,
            emote_size: 26,
            badge_scale: 1.0,
        }
    }
}

impl OverlayTheme {
    pub fn default_chat_window() -> Self {
        Self {
            theme_id: "obsidian-slate".to_string(),
            font_family: "'Inter', 'Segoe UI', sans-serif".to_string(),
            font_size: 13,
            bg_opacity: 0.94,
            card_bg: "#131620".to_string(),
            text_color: "#e2e8f0".to_string(),
            accent_color: "#38bdf8".to_string(),
            border_radius: 8,
            hide_after_sec: 0,
            show_platform: true,
            show_badges: true,
            emote_size: 22,
            badge_scale: 0.95,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub platform: Platform,
    pub channel: String,
    pub author: Author,
    pub text: String,
    pub emotes: Vec<Emote>,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Twitch,
    YouTube,
    VkVideo,
    GoodGame,
    Trovo,
    Kick,
    DLive,
    Odysee,
    BigoLive,
    NimoTv,
    Telegram,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Author {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub color: String,
    pub badges: Vec<String>,
    pub is_mod: bool,
    pub is_vip: bool,
    pub is_sub: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Emote {
    pub code: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamAlert {
    pub id: String,
    pub service: String,
    pub username: String,
    pub amount: String,
    pub currency: String,
    pub message: String,
    pub timestamp: u64,

    #[serde(default)]
    pub video_url: String,
    #[serde(default)]
    pub audio_url: String,
    #[serde(default = "default_alert_duration")]
    pub duration_sec: u32,
    #[serde(default = "default_alert_volume")]
    pub volume: f32,
    #[serde(default)]
    pub accent_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformStatus {
    pub platform: Platform,
    pub connected: bool,
    pub info: String,
}

pub fn default_alert_duration() -> u32 { 6 }
pub fn default_alert_volume() -> f32 { 0.85 }
