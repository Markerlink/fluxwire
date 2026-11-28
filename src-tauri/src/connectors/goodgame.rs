use crate::models::{Author, ChatMessage, FluxEvent, Platform, PlatformStatus};
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use uuid::Uuid;

async fn resolve_goodgame_channel_id(slug_or_id: &str) -> String {
    let trimmed = slug_or_id.trim();
    if trimmed.chars().all(|c| c.is_ascii_digit()) { return trimmed.to_string(); }
    let api_url = format!("https://goodgame.ru/api/getchannelstatus?id={}&fmt=json", trimmed);
    if let Ok(resp) = reqwest::get(&api_url).await {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(obj) = json.as_object() {
                if let Some((first_key, _)) = obj.iter().next() { return first_key.clone(); }
            }
        }
    }
    trimmed.to_string()
}

pub async fn start_goodgame_listener(channel_input: String, tx: broadcast::Sender<FluxEvent>) {
    let channel_id = resolve_goodgame_channel_id(&channel_input).await;
    let ws_url = "wss://chat.goodgame.ru/chat/websocket";
    loop {
        if let Ok((ws_stream, _)) = connect_async(ws_url).await {
            let (mut write, mut read) = ws_stream.split();
            let join_cmd = serde_json::json!({ "type": "join", "data": { "channel_id": channel_id, "hidden": false } });
            let _ = write.send(Message::Text(join_cmd.to_string())).await;
            let _ = tx.send(FluxEvent::Status(PlatformStatus { platform: Platform::GoodGame, connected: true, info: format!("GoodGame подключен: {}", channel_input) }));

            while let Some(Ok(msg)) = read.next().await {
                if let Message::Text(raw) = msg {
                    if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                        if v["type"] == "message" {
                            let data = &v["data"];
                            let user_name = data["user_name"].as_str().unwrap_or("Гость").to_string();
                            let text = data["text"].as_str().unwrap_or("").to_string();
                            let color = data["color"].as_str().filter(|c| !c.is_empty()).unwrap_or("#60a5fa").to_string();
                            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                            let _ = tx.send(FluxEvent::Chat(ChatMessage {
                                id: Uuid::new_v4().to_string(),
                                platform: Platform::GoodGame,
                                channel: channel_input.clone(),
                                author: Author { id: data["user_id"].to_string(), username: user_name.clone(), display_name: user_name, color, badges: vec![], is_mod: false, is_vip: false, is_sub: false },
                                text, emotes: vec![], timestamp: now,
                            }));
                        }
                    }
                }
            }
        }
        tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
    }
}
