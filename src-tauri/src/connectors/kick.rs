use crate::models::{Author, ChatMessage, Emote, FluxEvent, Platform, PlatformStatus, StreamStats};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::process::Command;
use tokio::sync::broadcast;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use uuid::Uuid;

fn parse_kick_text_and_emotes(raw: &str) -> (String, Vec<Emote>) {
    let mut out = String::new();
    let mut emotes = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = raw;

    while let Some(start) = rest.find("[emote:") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 7..];
        if let Some(end) = after.find(']') {
            let inside = &after[..end];
            if let Some((emote_id, emote_name)) = inside.split_once(':') {
                let code = format!(":{}:", emote_name);
                out.push_str(&format!(" {} ", code));
                if seen.insert(code.clone()) {
                    emotes.push(Emote { code, url: format!("https://files.kick.com/emotes/{}/fullsize", emote_id) });
                }
            }
            rest = &after[end + 1..];
        } else { out.push_str(&rest[start..]); return (out, emotes); }
    }
    out.push_str(rest);
    (out.trim().to_string(), emotes)
}

async fn fetch_kick_channel_info(input: &str) -> (Option<String>, Option<u64>) {
    let trimmed = input.trim();
    if trimmed.chars().all(|c| c.is_ascii_digit()) { return (Some(trimmed.to_string()), None); }
    let api_url = format!("https://kick.com/api/v2/channels/{}", trimmed.to_lowercase());
    if let Ok(output) = Command::new("curl")
        .args(["-s", "-L", "-A", "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0", "-H", "Accept: application/json", &api_url])
        .output()
        .await
    {
        if let Ok(v) = serde_json::from_slice::<Value>(&output.stdout) {
            return (v["chatroom"]["id"].as_u64().map(|n| n.to_string()), v["livestream"]["viewer_count"].as_u64());
        }
    }
    (None, None)
}

pub async fn start_kick_listener(channel_input: String, tx: broadcast::Sender<FluxEvent>) {
    let (room_opt, initial_viewers) = fetch_kick_channel_info(&channel_input).await;
    let chatroom_id = match room_opt {
        Some(id) => id,
        None => {
            let _ = tx.send(FluxEvent::Status(PlatformStatus {
                platform: Platform::Kick,
                connected: false,
                info: format!("Kick: введите числовой chatroom_id для {}", channel_input),
            }));
            return;
        }
    };
    if let Some(v) = initial_viewers {
        let _ = tx.send(FluxEvent::Stats(StreamStats { platform: Platform::Kick, channel: channel_input.clone(), viewers: Some(v), likes: None }));
    }

    let pusher_url = "wss://ws-us2.pusher.com/app/32cbd69e4b950bf97679?protocol=7&client=js&version=8.4.0-rc2&flash=false";
    loop {
        if let Ok((ws_stream, _)) = connect_async(pusher_url).await {
            let (mut write, mut read) = ws_stream.split();
            let sub = json!({ "event": "pusher:subscribe", "data": { "auth": "", "channel": format!("chatrooms.{}.v2", chatroom_id) } });
            let _ = write.send(Message::Text(sub.to_string())).await;
            let _ = tx.send(FluxEvent::Status(PlatformStatus { platform: Platform::Kick, connected: true, info: format!("Kick подключен: {}", channel_input) }));

            let mut ping = tokio::time::interval(tokio::time::Duration::from_secs(30));
            loop {
                tokio::select! {
                    _ = ping.tick() => {
                        if write.send(Message::Text(json!({"event": "pusher:ping", "data": {}}).to_string())).await.is_err() { break; }
                    }
                    msg_opt = read.next() => {
                        match msg_opt {
                            Some(Ok(Message::Text(raw))) => {
                                if let Ok(outer) = serde_json::from_str::<Value>(&raw) {
                                    if outer["event"] == "App\\Events\\ChatMessageEvent" {
                                        if let Some(ds) = outer["data"].as_str() {
                                            if let Ok(data) = serde_json::from_str::<Value>(ds) {
                                                let username = data["sender"]["username"].as_str().unwrap_or("KickUser").to_string();
                                                let color = data["sender"]["identity"]["color"].as_str().filter(|s| !s.is_empty()).unwrap_or("#53fc18").to_string();
                                                let (text, emotes) = parse_kick_text_and_emotes(data["content"].as_str().unwrap_or(""));
                                                let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                                                let _ = tx.send(FluxEvent::Chat(ChatMessage {
                                                    id: data["id"].as_str().map(|s| s.to_string()).unwrap_or_else(|| Uuid::new_v4().to_string()),
                                                    platform: Platform::Kick,
                                                    channel: channel_input.clone(),
                                                    author: Author { id: data["sender"]["id"].to_string(), username: username.clone(), display_name: username, color, badges: vec![], is_mod: false, is_vip: false, is_sub: false },
                                                    text, emotes, timestamp: now,
                                                }));
                                            }
                                        }
                                    }
                                }
                            }
                            Some(Ok(_)) => {}
                            _ => break,
                        }
                    }
                }
            }
        }
        tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
    }
}
