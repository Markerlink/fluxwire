pub mod config;
pub mod connectors;
pub mod emotes;
pub mod filter;
pub mod models;
pub mod server;
pub mod tts;
pub mod media;

use config::{load_config, save_config, SavedChannel};
use filter::ChatFilter;
use models::{
    Author, ChannelPointsEvent, ChatMessage, CustomAlertRule, Emote, FluxEvent,
    OverlayTheme, Platform, StreamAlert, StreamStats,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::{broadcast, Mutex, RwLock};
use uuid::Uuid;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct DonationsConfig {
    pub da_token: String,
    pub donatty_token: String,
    pub streamelements_jwt: String,
    pub streamlabs_token: String,
    pub boosty_slug: String,
}

pub struct AppState {
    pub event_tx: broadcast::Sender<FluxEvent>,
    pub workers: Arc<Mutex<HashMap<String, JoinHandle<()>>>>,
    pub donation_workers: Arc<Mutex<Vec<JoinHandle<()>>>>,
    pub stats_cache: Arc<RwLock<HashMap<String, StreamStats>>>,
    pub theme: Arc<RwLock<OverlayTheme>>,
    pub chat_theme: Arc<RwLock<OverlayTheme>>,
    pub donations: Arc<RwLock<DonationsConfig>>,
    pub custom_alerts: Arc<RwLock<Vec<CustomAlertRule>>>,
    pub filter: Arc<RwLock<ChatFilter>>,
    pub stop_words: Arc<RwLock<Vec<String>>>,
    pub tts_enabled: Arc<RwLock<bool>>,
    pub tts_donations_only: Arc<RwLock<bool>>,
    pub tts_voice: Arc<RwLock<String>>,
    pub tts_engine: Arc<tts::TtsEngine>,
    pub media_player: Arc<media::MediaPlayer>,
    pub chat_always_on_top: Arc<RwLock<bool>>,
    pub chat_width: Arc<RwLock<u32>>,
    pub chat_height: Arc<RwLock<u32>>,
    pub chat_compact: Arc<RwLock<bool>>,
    pub auto_open_chat: Arc<RwLock<bool>>,
    pub window_opacity: Arc<RwLock<f32>>,
}

#[allow(clippy::type_complexity)]
type PlatformRunner = fn(String, broadcast::Sender<FluxEvent>) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;

fn spawn_platform_worker(
    platform: &str,
    channel: &str,
    tx: broadcast::Sender<FluxEvent>,
    filter: Arc<RwLock<ChatFilter>>,
    custom_alerts: Arc<RwLock<Vec<CustomAlertRule>>>,
) -> JoinHandle<()> {
    let p_lower = platform.to_lowercase();
    let ch_clone = channel.to_string();

    tauri::async_runtime::spawn(async move {
        let filtering_tx = {
            let (inner_tx, mut inner_rx) = broadcast::channel::<FluxEvent>(256);
            let outer_tx = tx.clone();
            let f_ref = filter.clone();
            let alerts_ref = custom_alerts.clone();

            tauri::async_runtime::spawn(async move {
                while let Ok(event) = inner_rx.recv().await {
                    match event {
                        FluxEvent::Chat(mut msg) => {
                            let clean_text = f_ref.read().await.sanitize(&msg.text);
                            msg.text = clean_text.clone();

                            // Проверяем кастомные алерты по команде или любому сообщению
                            let rules = alerts_ref.read().await.clone();
                            let plat_name = format!("{:?}", msg.platform);
                            for rule in rules {
                                if !rule.enabled { continue; }
                                let matched = (rule.trigger_type == "command"
                                    && !rule.match_value.trim().is_empty()
                                    && clean_text.trim().starts_with(rule.match_value.trim()))
                                    || rule.trigger_type == "any_chat";

                                if matched {
                                    let title = rule.title_template
                                        .replace("{user}", &msg.author.display_name)
                                        .replace("{platform}", &plat_name)
                                        .replace("{text}", &clean_text);
                                    let body = rule.message_template
                                        .replace("{user}", &msg.author.display_name)
                                        .replace("{platform}", &plat_name)
                                        .replace("{text}", &clean_text);
                                    let _ = outer_tx.send(FluxEvent::Alert(StreamAlert {
                                        id: Uuid::new_v4().to_string(),
                                        service: rule.name,
                                        username: title,
                                        amount: "ALERT".into(),
                                        currency: "".into(),
                                        message: body,
                                        timestamp: msg.timestamp,
            video_url: String::new(),
            audio_url: String::new(),
            duration_sec: 6,
            volume: 0.85,
            accent_color: String::new(),
}));
                                }
                            }

                            let _ = outer_tx.send(FluxEvent::Chat(msg));
                        }
                        FluxEvent::ChannelPoints(cp) => {
                            let rules = alerts_ref.read().await.clone();
                            for rule in rules {
                                if !rule.enabled || rule.trigger_type != "points" { continue; }
                                if rule.match_value.trim().is_empty()
                                    || cp.reward_title.to_lowercase().contains(&rule.match_value.trim().to_lowercase())
                                {
                                    let title = rule.title_template
                                        .replace("{user}", &cp.username)
                                        .replace("{reward}", &cp.reward_title)
                                        .replace("{input}", &cp.user_input);
                                    let body = rule.message_template
                                        .replace("{user}", &cp.username)
                                        .replace("{reward}", &cp.reward_title)
                                        .replace("{input}", &cp.user_input);
                                    let _ = outer_tx.send(FluxEvent::Alert(StreamAlert {
                                        id: Uuid::new_v4().to_string(),
                                        service: "Баллы канала".into(),
                                        username: title,
                                        amount: format!("{} бал.", cp.cost),
                                        currency: "".into(),
                                        message: body,
                                        timestamp: cp.timestamp,
            video_url: String::new(),
            audio_url: String::new(),
            duration_sec: 6,
            volume: 0.85,
            accent_color: String::new(),
}));
                                }
                            }
                            let _ = outer_tx.send(FluxEvent::ChannelPoints(cp));
                        }
                        other => {
                            let _ = outer_tx.send(other);
                        }
                    }
                }
            });
            inner_tx
        };

        match p_lower.as_str() {
            "twitch" => connectors::twitch::start_twitch_listener(ch_clone, filtering_tx).await,
            "youtube" => connectors::youtube::start_youtube_listener(ch_clone, filtering_tx).await,
            "vkvideo" => connectors::vkvideo::start_vkvideo_listener(ch_clone, filtering_tx).await,
            "kick" => connectors::kick::start_kick_listener(ch_clone, filtering_tx).await,
            "trovo" => connectors::trovo::start_trovo_listener(ch_clone, filtering_tx).await,
            "goodgame" => connectors::goodgame::start_goodgame_listener(ch_clone, filtering_tx).await,
            "dlive" => connectors::extra_platforms::start_dlive_listener(ch_clone, filtering_tx).await,
            "odysee" => connectors::extra_platforms::start_odysee_listener(ch_clone, filtering_tx).await,
            "bigolive" => connectors::extra_platforms::start_generic_ws_platform(Platform::BigoLive, ch_clone, "wss://chat.bigo.tv/ws", filtering_tx).await,
            "nimotv" => connectors::extra_platforms::start_generic_ws_platform(Platform::NimoTv, ch_clone, "wss://chat.nimo.tv/ws", filtering_tx).await,
            _ => {}
        }
    })
}

fn spawn_donation_workers(
    don: &DonationsConfig,
    tx: broadcast::Sender<FluxEvent>,
    filter: Arc<RwLock<ChatFilter>>,
) -> Vec<JoinHandle<()>> {
    let mut handles = Vec::new();
    let wrap_and_run = |fut_fn: PlatformRunner, token: String| -> JoinHandle<()> {
        let outer_tx = tx.clone();
        let f_ref = filter.clone();
        tauri::async_runtime::spawn(async move {
            let (inner_tx, mut inner_rx) = broadcast::channel::<FluxEvent>(256);
            let tx_fwd = outer_tx.clone();
            tauri::async_runtime::spawn(async move {
                while let Ok(event) = inner_rx.recv().await {
                    match event {
                        FluxEvent::Alert(mut alert) => {
                            alert.message = f_ref.read().await.sanitize(&alert.message);
                            let _ = tx_fwd.send(FluxEvent::Alert(alert));
                        }
                        other => { let _ = tx_fwd.send(other); }
                    }
                }
            });
            fut_fn(token, inner_tx).await;
        })
    };

    if !don.da_token.trim().is_empty() {
        handles.push(wrap_and_run(|t, s| Box::pin(connectors::donationalerts::start_donationalerts_listener(t, s)), don.da_token.clone()));
    }
    if !don.donatty_token.trim().is_empty() {
        handles.push(wrap_and_run(|t, s| Box::pin(connectors::extra_platforms::start_donatty_listener(t, s)), don.donatty_token.clone()));
    }
    if !don.streamelements_jwt.trim().is_empty() {
        handles.push(wrap_and_run(|t, s| Box::pin(connectors::extra_platforms::start_streamelements_listener(t, s)), don.streamelements_jwt.clone()));
    }
    if !don.streamlabs_token.trim().is_empty() {
        handles.push(wrap_and_run(|t, s| Box::pin(connectors::extra_platforms::start_streamlabs_listener(t, s)), don.streamlabs_token.clone()));
    }
    if !don.boosty_slug.trim().is_empty() {
        handles.push(wrap_and_run(|t, s| Box::pin(connectors::extra_platforms::start_boosty_poller(t, s)), don.boosty_slug.clone()));
    }
    handles
}

async fn persist_full_state(state: &AppState) {
    let workers = state.workers.lock().await;
    let theme = state.theme.read().await.clone();
    let chat_theme = state.chat_theme.read().await.clone();
    let don = state.donations.read().await.clone();
    let custom_alerts = state.custom_alerts.read().await.clone();
    let stop_words = state.stop_words.read().await.clone();
    let tts_enabled = *state.tts_enabled.read().await;
    let tts_donations_only = *state.tts_donations_only.read().await;
    let tts_voice = state.tts_voice.read().await.clone();
    let chat_always_on_top = *state.chat_always_on_top.read().await;
    let chat_width = *state.chat_width.read().await;
    let chat_height = *state.chat_height.read().await;
    let chat_compact = *state.chat_compact.read().await;
    let auto_open_chat = *state.auto_open_chat.read().await;
    let window_opacity = *state.window_opacity.read().await;

    let mut channels = Vec::new();
    for k in workers.keys() {
        if let Some((platform, channel)) = k.split_once(':') {
            channels.push(SavedChannel { platform: platform.to_string(), channel: channel.to_string() });
        }
    }

    save_config(&config::AppConfig {
        channels,
        theme,
        chat_theme,
        da_token: don.da_token,
        donatty_token: don.donatty_token,
        streamelements_jwt: don.streamelements_jwt,
        streamlabs_token: don.streamlabs_token,
        boosty_slug: don.boosty_slug,
        stop_words,
        tts_enabled,
        tts_donations_only,
        tts_voice,
        chat_always_on_top,
        chat_width,
        chat_height,
        chat_compact,
        auto_open_chat,
        window_opacity,
        custom_alerts,
    });
}

#[tauri::command]
async fn get_initial_state(state: State<'_, AppState>) -> Result<(Vec<String>, HashMap<String, StreamStats>), String> {
    let channels = state.workers.lock().await.keys().cloned().collect();
    let stats = state.stats_cache.read().await.clone();
    Ok((channels, stats))
}

#[tauri::command]
async fn connect_channel(state: State<'_, AppState>, platform: String, channel: String) -> Result<Vec<String>, String> {
    let clean_channel = channel.trim().to_string();
    if clean_channel.is_empty() { return Err("Имя канала не может быть пустым".into()); }

    let key = format!("{}:{}", platform.to_lowercase(), clean_channel.to_lowercase());
    let active_list: Vec<String> = {
        let mut workers = state.workers.lock().await;
        if let Some(old_handle) = workers.remove(&key) { old_handle.abort(); }
        let handle = spawn_platform_worker(
            &platform, &clean_channel, state.event_tx.clone(),
            state.filter.clone(), state.custom_alerts.clone(),
        );
        workers.insert(key, handle);
        workers.keys().cloned().collect()
    };

    let _ = state.event_tx.send(FluxEvent::ChannelsUpdated(active_list.clone()));
    persist_full_state(&state).await;
    Ok(active_list)
}

#[tauri::command]
async fn disconnect_channel(state: State<'_, AppState>, key: String) -> Result<Vec<String>, String> {
    let active_list: Vec<String> = {
        let mut workers = state.workers.lock().await;
        if let Some(handle) = workers.remove(&key) { handle.abort(); }
        workers.keys().cloned().collect()
    };
    state.stats_cache.write().await.remove(&key);
    let _ = state.event_tx.send(FluxEvent::ChannelsUpdated(active_list.clone()));
    persist_full_state(&state).await;
    Ok(active_list)
}

#[tauri::command]
async fn get_themes(state: State<'_, AppState>) -> Result<(OverlayTheme, OverlayTheme), String> {
    Ok((state.theme.read().await.clone(), state.chat_theme.read().await.clone()))
}

#[tauri::command]
async fn update_overlay_theme(state: State<'_, AppState>, theme: OverlayTheme) -> Result<(), String> {
    *state.theme.write().await = theme.clone();
    let _ = state.event_tx.send(FluxEvent::Theme(theme));
    persist_full_state(&state).await;
    Ok(())
}

#[tauri::command]
async fn update_chat_theme(state: State<'_, AppState>, theme: OverlayTheme) -> Result<(), String> {
    *state.chat_theme.write().await = theme.clone();
    let _ = state.event_tx.send(FluxEvent::ChatTheme(theme));
    persist_full_state(&state).await;
    Ok(())
}

#[tauri::command]
async fn get_donations_config(state: State<'_, AppState>) -> Result<DonationsConfig, String> {
    Ok(state.donations.read().await.clone())
}

#[tauri::command]
async fn save_donations_config(state: State<'_, AppState>, don: DonationsConfig) -> Result<(), String> {
    *state.donations.write().await = don.clone();
    let mut list = state.donation_workers.lock().await;
    for h in list.drain(..) { h.abort(); }
    let new_handles = spawn_donation_workers(&don, state.event_tx.clone(), state.filter.clone());
    *list = new_handles;
    drop(list);
    persist_full_state(&state).await;
    Ok(())
}

#[tauri::command]
async fn get_custom_alerts(state: State<'_, AppState>) -> Result<Vec<CustomAlertRule>, String> {
    Ok(state.custom_alerts.read().await.clone())
}

#[tauri::command]
async fn save_custom_alerts(state: State<'_, AppState>, alerts: Vec<CustomAlertRule>) -> Result<(), String> {
    *state.custom_alerts.write().await = alerts;
    persist_full_state(&state).await;
    Ok(())
}

#[tauri::command]
async fn trigger_custom_alert_preview(state: State<'_, AppState>, rule: CustomAlertRule) -> Result<(), String> {
    let alerts = media::evaluate_custom_alerts(
        &[models::CustomAlertRule {
            trigger_type: "any_chat".into(),
            enabled: true,
            ..rule
        }],
        "chat",
        "Зритель",
        "preview",
        "Тестовое срабатывание алерта",
        "Тестовая награда",
    );
    for a in alerts {
        let _ = state.event_tx.send(models::FluxEvent::Alert(a));
    }
    Ok(())
}

#[tauri::command]
async fn send_test_channel_points(state: State<'_, AppState>, reward_title: String, cost: u64, user_input: String) -> Result<(), String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let cp = ChannelPointsEvent {
        id: Uuid::new_v4().to_string(),
        platform: Platform::Twitch,
        channel: "test_channel".into(),
        username: "Viewer_Pro".into(),
        reward_title: if reward_title.trim().is_empty() { "Озвучить сообщение".into() } else { reward_title },
        cost,
        user_input,
        timestamp: now,
    };
    let _ = state.event_tx.send(FluxEvent::ChannelPoints(cp));
    Ok(())
}

#[tauri::command]
async fn play_alert_media(
    state: State<'_, AppState>,
    audio_url: String,
    video_url: String,
    volume: Option<f32>,
) -> Result<(), String> {
    state
        .media_player
        .play(audio_url, video_url, volume.unwrap_or(0.85))
        .await;
    Ok(())
}

#[tauri::command]
async fn evaluate_alert_event(
    state: State<'_, AppState>,
    event_kind: String,
    username: String,
    platform: String,
    text: String,
    reward_title: String,
) -> Result<usize, String> {
    let rules = state.custom_alerts.read().await.clone();
    let alerts = media::evaluate_custom_alerts(
        &rules,
        &event_kind,
        &username,
        &platform,
        &text,
        &reward_title,
    );
    let count = alerts.len();
    for a in alerts {
        let _ = state.event_tx.send(models::FluxEvent::Alert(a));
    }
    Ok(count)
}

#[tauri::command]
async fn speak_tts(state: State<'_, AppState>, text: String, voice: Option<String>) -> Result<String, String> {
    let chosen_voice = match voice {
        Some(v) if !v.is_empty() => v,
        _ => state.tts_voice.read().await.clone(),
    };
    state.tts_engine.speak(text, chosen_voice).await
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FullSettingsPayload {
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
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> Result<FullSettingsPayload, String> {
    Ok(FullSettingsPayload {
        stop_words: state.stop_words.read().await.clone(),
        tts_enabled: *state.tts_enabled.read().await,
        tts_donations_only: *state.tts_donations_only.read().await,
        tts_voice: state.tts_voice.read().await.clone(),
        chat_always_on_top: *state.chat_always_on_top.read().await,
        chat_width: *state.chat_width.read().await,
        chat_height: *state.chat_height.read().await,
        chat_compact: *state.chat_compact.read().await,
        auto_open_chat: *state.auto_open_chat.read().await,
        window_opacity: *state.window_opacity.read().await,
    })
}

#[tauri::command]
async fn save_settings(state: State<'_, AppState>, payload: FullSettingsPayload) -> Result<(), String> {
    *state.stop_words.write().await = payload.stop_words.clone();
    *state.tts_enabled.write().await = payload.tts_enabled;
    *state.tts_donations_only.write().await = payload.tts_donations_only;
    *state.tts_voice.write().await = payload.tts_voice.clone();
    *state.chat_always_on_top.write().await = payload.chat_always_on_top;
    *state.chat_width.write().await = payload.chat_width;
    *state.chat_height.write().await = payload.chat_height;
    *state.chat_compact.write().await = payload.chat_compact;
    *state.auto_open_chat.write().await = payload.auto_open_chat;
    *state.window_opacity.write().await = payload.window_opacity;

    let mut cfg = config::load_config();
    cfg.stop_words = payload.stop_words;
    cfg.tts_enabled = payload.tts_enabled;
    cfg.tts_donations_only = payload.tts_donations_only;
    cfg.tts_voice = payload.tts_voice.clone();
    cfg.chat_always_on_top = payload.chat_always_on_top;
    cfg.chat_width = payload.chat_width;
    cfg.chat_height = payload.chat_height;
    cfg.chat_compact = payload.chat_compact;
    cfg.auto_open_chat = payload.auto_open_chat;
    cfg.window_opacity = payload.window_opacity;
    config::save_config(&cfg);

    let _ = state.event_tx.send(models::FluxEvent::Settings(models::AppSettingsEvent {
        tts_enabled: cfg.tts_enabled,
        tts_donations_only: cfg.tts_donations_only,
        tts_voice: cfg.tts_voice,
        chat_always_on_top: cfg.chat_always_on_top,
        chat_width: cfg.chat_width,
        chat_height: cfg.chat_height,
        chat_compact: cfg.chat_compact,
        auto_open_chat: cfg.auto_open_chat,
        window_opacity: cfg.window_opacity,
    }));

    Ok(())
}

#[tauri::command]
async fn send_test_stats(state: State<'_, AppState>) -> Result<(), String> {
    let keys: Vec<String> = state.workers.lock().await.keys().cloned().collect();
    if keys.is_empty() {
        let _ = state.event_tx.send(FluxEvent::Stats(StreamStats {
            platform: Platform::YouTube, channel: "demo_yt".into(), viewers: Some(1240), likes: Some(385),
        }));
        let _ = state.event_tx.send(FluxEvent::Stats(StreamStats {
            platform: Platform::VkVideo, channel: "demo_vk".into(), viewers: Some(430), likes: Some(112),
        }));
    } else {
        for (idx, k) in keys.iter().enumerate() {
            if let Some((plat_str, ch_str)) = k.split_once(':') {
                let plat = match plat_str {
                    "twitch" => Platform::Twitch,
                    "youtube" => Platform::YouTube,
                    "vkvideo" => Platform::VkVideo,
                    "kick" => Platform::Kick,
                    "trovo" => Platform::Trovo,
                    "goodgame" => Platform::GoodGame,
                    "dlive" => Platform::DLive,
                    "odysee" => Platform::Odysee,
                    "bigolive" => Platform::BigoLive,
                    "nimotv" => Platform::NimoTv,
                    _ => Platform::System,
                };
                let _ = state.event_tx.send(FluxEvent::Stats(StreamStats {
                    platform: plat, channel: ch_str.to_string(),
                    viewers: Some(350 + (idx as u64 * 210)), likes: Some(85 + (idx as u64 * 45)),
                }));
            }
        }
    }
    Ok(())
}

#[tauri::command]
async fn send_test_donation(state: State<'_, AppState>) -> Result<(), String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let sanitized_msg = state.filter.read().await.sanitize("Тестовый донат на 500 рублей!");
    let _ = state.event_tx.send(FluxEvent::Alert(StreamAlert {
        id: Uuid::new_v4().to_string(), service: "DonationAlerts".into(), username: "Bazzite_Streamer".into(),
        amount: "500".into(), currency: "RUB".into(), message: sanitized_msg, timestamp: now,
            video_url: String::new(),
            audio_url: String::new(),
            duration_sec: 6,
            volume: 0.85,
            accent_color: String::new(),
}));
    Ok(())
}

#[tauri::command]
async fn send_test_message(state: State<'_, AppState>, text: String) -> Result<(), String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let sanitized_text = state.filter.read().await.sanitize(&text);
    let _ = state.event_tx.send(FluxEvent::Chat(ChatMessage {
        id: Uuid::new_v4().to_string(), platform: Platform::System, channel: "local".into(),
        author: Author {
            id: "0".into(), username: "fluxwire".into(), display_name: "FluxWire Core".into(),
            color: "#38bdf8".into(), badges: vec!["CORE".into()], is_mod: true, is_vip: false, is_sub: true,
        },
        text: format!("{} Kappa", sanitized_text),
        emotes: vec![Emote { code: "Kappa".into(), url: "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/2.0".into() }],
        timestamp: now,
    }));
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
use tauri::Manager;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Default)]
struct ClickthroughState {
    enabled: bool,
    current_shortcut: Option<String>,
}

fn apply_chat_clickthrough(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let window = app
        .get_webview_window("chat-window")

        .ok_or_else(|| "Окно чата не найдено".to_string())?;

    window
        .set_ignore_cursor_events(enabled)
        .map_err(|e| format!("set_ignore_cursor_events error: {e}"))?;

    let _ = app.emit("clickthrough-changed", enabled);
    Ok(())
}

#[tauri::command]
fn set_chat_clickthrough(
    app: AppHandle,
    state: State<'_, Arc<std::sync::Mutex<ClickthroughState>>>,
    enabled: bool,
) -> Result<bool, String> {
    apply_chat_clickthrough(&app, enabled)?;
    if let Ok(mut guard) = state.lock() {
        guard.enabled = enabled;
    }
    Ok(enabled)
}

#[tauri::command]
fn get_chat_clickthrough(state: State<'_, Arc<std::sync::Mutex<ClickthroughState>>>) -> bool {
    state.lock().map(|g| g.enabled).unwrap_or(false)
}

#[tauri::command]
fn register_clickthrough_shortcut(
    app: AppHandle,
    state: State<'_, Arc<std::sync::Mutex<ClickthroughState>>>,
    shortcut_str: String,
) -> Result<(), String> {
    let parsed: Shortcut = shortcut_str
        .trim()
        .parse()
        .map_err(|e| format!("Неверный формат хоткея '{shortcut_str}': {e}"))?;

    let mut guard = state.lock().map_err(|_| "Mutex poison".to_string())?;

    if let Some(prev) = guard.current_shortcut.take() {
        if let Ok(prev_sc) = prev.trim().parse::<Shortcut>() {
            let _ = app.global_shortcut().unregister(prev_sc);
        }
    }

    let state_arc = Arc::clone(&state);
    app.global_shortcut()
        .on_shortcut(parsed, move |app_handle, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let next_enabled = {
                    let mut st = match state_arc.lock() {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                    st.enabled = !st.enabled;
                    st.enabled
                };
                let _ = apply_chat_clickthrough(app_handle, next_enabled);
            }
        })
        .map_err(|e| format!("Не удалось зарегистрировать хоткей: {e}"))?;

    guard.current_shortcut = Some(shortcut_str);
    Ok(())
}


#[tauri::command]
fn set_window_opacity(app: tauri::AppHandle, label: String, opacity: f64) -> Result<(), String> {
    let clamped = opacity.clamp(0.0, 1.0);
    let win = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("Окно {label} не найдено"))?;

    let alpha = (clamped * 255.0).round() as u8;
    win.set_background_color(Some(tauri::webview::Color(0, 0, 0, alpha)))
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn run() {
    let saved_cfg = load_config();
    let (event_tx, _) = broadcast::channel::<FluxEvent>(512);
    let tx_for_obs = event_tx.clone();
    let tx_for_gui = event_tx.clone();
    let tx_for_cache = event_tx.clone();

    let stop_words_state = Arc::new(RwLock::new(saved_cfg.stop_words.clone()));
    let filter_state = Arc::new(RwLock::new(ChatFilter::new(&saved_cfg.stop_words)));
    let custom_alerts_state = Arc::new(RwLock::new(saved_cfg.custom_alerts.clone()));
    let stats_cache_state = Arc::new(RwLock::new(HashMap::new()));

    let mut initial_workers = HashMap::new();
    for item in &saved_cfg.channels {
        let key = format!("{}:{}", item.platform.to_lowercase(), item.channel.to_lowercase());
        let handle = spawn_platform_worker(
            &item.platform, &item.channel, event_tx.clone(),
            filter_state.clone(), custom_alerts_state.clone(),
        );
        initial_workers.insert(key, handle);
    }

    let don_cfg = DonationsConfig {
        da_token: saved_cfg.da_token.clone(),
        donatty_token: saved_cfg.donatty_token.clone(),
        streamelements_jwt: saved_cfg.streamelements_jwt.clone(),
        streamlabs_token: saved_cfg.streamlabs_token.clone(),
        boosty_slug: saved_cfg.boosty_slug.clone(),
    };
    let initial_don_workers = spawn_donation_workers(&don_cfg, event_tx.clone(), filter_state.clone());

    let theme_state = Arc::new(RwLock::new(saved_cfg.theme.clone()));
    let chat_theme_state = Arc::new(RwLock::new(saved_cfg.chat_theme.clone()));
    let theme_for_server = theme_state.clone();
    let cache_for_bg = stats_cache_state.clone();

    tauri::async_runtime::spawn(async { media::start_media_server().await; });
    tauri::Builder::default()
        .manage(Arc::new(std::sync::Mutex::new(ClickthroughState::default())))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            event_tx: event_tx.clone(),
            workers: Arc::new(Mutex::new(initial_workers)),
            donation_workers: Arc::new(Mutex::new(initial_don_workers)),
            stats_cache: stats_cache_state,
            theme: theme_state,
            chat_theme: chat_theme_state,
            donations: Arc::new(RwLock::new(don_cfg)),
            custom_alerts: custom_alerts_state,
            filter: filter_state,
            stop_words: stop_words_state,
            tts_enabled: Arc::new(RwLock::new(saved_cfg.tts_enabled)),
            tts_donations_only: Arc::new(RwLock::new(saved_cfg.tts_donations_only)),
            tts_voice: Arc::new(RwLock::new(saved_cfg.tts_voice.clone())),
            tts_engine: Arc::new(tts::TtsEngine::new()),
            media_player: Arc::new(media::MediaPlayer::new()),
            chat_always_on_top: Arc::new(RwLock::new(saved_cfg.chat_always_on_top)),
            chat_width: Arc::new(RwLock::new(saved_cfg.chat_width)),
            chat_height: Arc::new(RwLock::new(saved_cfg.chat_height)),
            chat_compact: Arc::new(RwLock::new(saved_cfg.chat_compact)),
            auto_open_chat: Arc::new(RwLock::new(saved_cfg.auto_open_chat)),
            window_opacity: Arc::new(RwLock::new(saved_cfg.window_opacity)),
        })
        .setup(move |app| {
            let app_handle: AppHandle = app.handle().clone();

            tauri::async_runtime::spawn(async move {
                server::start_obs_server(tx_for_obs, theme_for_server, 9450).await;
            });

            tauri::async_runtime::spawn(async move {
                let mut rx = tx_for_cache.subscribe();
                while let Ok(event) = rx.recv().await {
                    if let FluxEvent::Stats(st) = event {
                        let plat_str = serde_json::to_value(&st.platform)
                            .ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_else(|| "stream".into());
                        let key = format!("{}:{}", plat_str.to_lowercase(), st.channel.to_lowercase());
                        let mut cache = cache_for_bg.write().await;
                        let prev = cache.get(&key).cloned().unwrap_or(StreamStats {
                            platform: st.platform.clone(), channel: st.channel.clone(), viewers: None, likes: None,
                        });
                        cache.insert(key, StreamStats {
                            platform: st.platform, channel: st.channel,
                            viewers: st.viewers.or(prev.viewers), likes: st.likes.or(prev.likes),
                        });
                    }
                }
            });

            tauri::async_runtime::spawn(async move {
                let mut rx = tx_for_gui.subscribe();
                while let Ok(event) = rx.recv().await {
                    let _ = app_handle.emit("flux-event", &event);
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            set_window_opacity,
            set_chat_clickthrough,
            get_chat_clickthrough,
            register_clickthrough_shortcut,
            get_initial_state, connect_channel, disconnect_channel,
            get_themes, update_overlay_theme, update_chat_theme,
            get_donations_config, save_donations_config,
            get_custom_alerts, save_custom_alerts, trigger_custom_alert_preview,
            send_test_channel_points,
            speak_tts, play_alert_media, evaluate_alert_event, get_settings, save_settings,
            send_test_stats, send_test_donation, send_test_message
        ])
        .run(tauri::generate_context!())
        .expect("Ошибка запуска FluxWire");
}
