use crate::models::{FluxEvent, Platform, PlatformStatus, StreamAlert};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use uuid::Uuid;

fn extract_da_token(input: &str) -> String {
    let s = input.trim();
    if let Some(pos) = s.find("token=") {
        let rest = &s[pos + 6..];
        if let Some(end) = rest.find('&') { return rest[..end].to_string(); }
        return rest.to_string();
    }
    s.to_string()
}

pub async fn start_donationalerts_listener(raw_token: String, tx: broadcast::Sender<FluxEvent>) {
    let token = extract_da_token(&raw_token);
    if token.is_empty() { return; }
    let ws_url = "wss://socket.donationalerts.ru:443/socket.io/?EIO=3&transport=websocket";

    loop {
        if let Ok((ws_stream, _)) = connect_async(ws_url).await {
            let (mut write, mut read) = ws_stream.split();
            let auth_packet = format!("42[\"add-user\",{}]", json!({ "token": token, "type": "minor" }));
            let _ = write.send(Message::Text(auth_packet.into())).await;
            let _ = tx.send(FluxEvent::Status(PlatformStatus { platform: Platform::System, connected: true, info: "DonationAlerts подключен".into() }));

            let mut ping = tokio::time::interval(tokio::time::Duration::from_secs(20));
            loop {
                tokio::select! {
                    _ = ping.tick() => { if write.send(Message::Text("2".into())).await.is_err() { break; } }
                    incoming = read.next() => {
                        match incoming {
                            Some(Ok(Message::Text(raw))) => {
                                if let Some(json_part) = raw.strip_prefix("42") {
                                    if let Ok(arr) = serde_json::from_str::<Value>(json_part) {
                                        if arr[0].as_str() == Some("donation") {
                                            if let Some(ps) = arr[1].as_str() {
                                                if let Ok(d) = serde_json::from_str::<Value>(ps) {
                                                    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                                                    let _ = tx.send(FluxEvent::Alert(StreamAlert {
                                                        id: d["id"].as_u64().map(|n| n.to_string()).unwrap_or_else(|| Uuid::new_v4().to_string()),
                                                        service: "DonationAlerts".into(),
                                                        username: d["username"].as_str().filter(|u| !u.is_empty()).unwrap_or("Аноним").to_string(),
                                                        amount: d["amount_formatted"].as_str().map(|s| s.to_string()).unwrap_or_else(|| d["amount"].to_string()),
                                                        currency: d["currency"].as_str().unwrap_or("RUB").to_string(),
                                                        message: d["message"].as_str().unwrap_or("").to_string(),
                                                        timestamp: now,
            video_url: String::new(),
            audio_url: String::new(),
            duration_sec: 6,
            volume: 0.85,
            accent_color: String::new(),
}));
                                                }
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
