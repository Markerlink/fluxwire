use crate::models::{Author, ChatMessage, FluxEvent, Platform, PlatformStatus};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use uuid::Uuid;

pub async fn start_trovo_listener(channel_input: String, tx: broadcast::Sender<FluxEvent>) {
    let clean_name = channel_input.trim().to_string();
    let ws_url = "wss://open-chat.trovo.live/chat";
    loop {
        if let Ok((ws_stream, _)) = connect_async(ws_url).await {
            let (mut write, mut read) = ws_stream.split();
            let auth_msg = json!({ "type": "AUTH", "nonce": "fluxwire", "data": { "token": clean_name } });
            let _ = write.send(Message::Text(auth_msg.to_string())).await;
            let _ = tx.send(FluxEvent::Status(PlatformStatus { platform: Platform::Trovo, connected: true, info: format!("Trovo подключен: {}", clean_name) }));
            let mut ping = tokio::time::interval(tokio::time::Duration::from_secs(25));
            loop {
                tokio::select! {
                    _ = ping.tick() => {
                        if write.send(Message::Text(json!({"type": "PING", "nonce": "fw"}).to_string())).await.is_err() { break; }
                    }
                    incoming = read.next() => {
                        match incoming {
                            Some(Ok(Message::Text(raw))) => {
                                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                                    if v["type"] == "CHAT" {
                                        if let Some(chats) = v["data"]["chats"].as_array() {
                                            for c in chats {
                                                let nick = c["nick_name"].as_str().unwrap_or("TrovoUser").to_string();
                                                let content = c["content"].as_str().unwrap_or("").to_string();
                                                if content.is_empty() { continue; }
                                                let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                                                let _ = tx.send(FluxEvent::Chat(ChatMessage {
                                                    id: c["message_id"].as_str().map(|s| s.to_string()).unwrap_or_else(|| Uuid::new_v4().to_string()),
                                                    platform: Platform::Trovo, channel: clean_name.clone(),
                                                    author: Author { id: c["sender_id"].to_string(), username: nick.clone(), display_name: nick, color: "#19d66b".into(), badges: vec![], is_mod: false, is_vip: false, is_sub: false },
                                                    text: content, emotes: vec![], timestamp: now,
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
