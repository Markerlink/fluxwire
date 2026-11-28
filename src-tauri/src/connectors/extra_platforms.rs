use crate::models::{Author, ChannelPointsEvent, ChatMessage, FluxEvent, Platform, PlatformStatus, StreamAlert};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use uuid::Uuid;

fn now_ts() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub async fn start_dlive_listener(channel: String, tx: broadcast::Sender<FluxEvent>) {
    let clean = channel.trim().to_lowercase();
    let _ = tx.send(FluxEvent::Status(PlatformStatus {
        platform: Platform::DLive,
        connected: true,
        info: format!("DLive подключен: {}", clean),
    }));

    let client = reqwest::Client::new();
    let mut seen: HashSet<String> = HashSet::new();

    loop {
        let query = json!({
            "query": format!("query {{ stream(streamer: \"{}\") {{ id title watchingCount chat {{ id content createdAt sender {{ username displayname avatar }} }} }} }}", clean)
        });

        if let Ok(resp) = client.post("https://graphigpq.dlive.tv/").json(&query).send().await {
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(list) = v["data"]["stream"]["chat"].as_array() {
                    for item in list {
                        let id = item["id"].as_str().unwrap_or("").to_string();
                        if id.is_empty() || !seen.insert(id.clone()) { continue; }
                        let user = item["sender"]["displayname"].as_str().or_else(|| item["sender"]["username"].as_str()).unwrap_or("DLiveUser").to_string();
                        let text = item["content"].as_str().unwrap_or("").to_string();
                        if text.is_empty() { continue; }
                        let _ = tx.send(FluxEvent::Chat(ChatMessage {
                            id, platform: Platform::DLive, channel: clean.clone(),
                            author: Author { id: user.clone(), username: user.clone(), display_name: user, color: "#ffd300".into(), badges: vec![], is_mod: false, is_vip: false, is_sub: false },
                            text, emotes: vec![], timestamp: now_ts(),
                        }));
                    }
                }
            }
        }
        tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
    }
}

pub async fn start_odysee_listener(channel: String, tx: broadcast::Sender<FluxEvent>) {
    let clean = channel.trim().to_string();
    let _ = tx.send(FluxEvent::Status(PlatformStatus {
        platform: Platform::Odysee,
        connected: true,
        info: format!("Odysee подключен: {}", clean),
    }));

    let client = reqwest::Client::new();
    let mut seen: HashSet<String> = HashSet::new();

    loop {
        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "comment_list",
            "params": { "channel_url": clean, "page": 1, "page_size": 20, "is_livestream": true }
        });

        if let Ok(resp) = client.post("https://commentron.odysee.com/api/v2").json(&body).send().await {
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(items) = v["result"]["items"].as_array() {
                    for item in items.iter().rev() {
                        let id = item["comment_id"].as_str().unwrap_or("").to_string();
                        if id.is_empty() || !seen.insert(id.clone()) { continue; }
                        let user = item["channel_name"].as_str().unwrap_or("OdyseeUser").to_string();
                        let text = item["comment"].as_str().unwrap_or("").to_string();
                        if text.is_empty() { continue; }
                        let _ = tx.send(FluxEvent::Chat(ChatMessage {
                            id, platform: Platform::Odysee, channel: clean.clone(),
                            author: Author { id: user.clone(), username: user.clone(), display_name: user, color: "#f97316".into(), badges: vec![], is_mod: false, is_vip: false, is_sub: false },
                            text, emotes: vec![], timestamp: now_ts(),
                        }));
                    }
                }
            }
        }
        tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
    }
}

pub async fn start_generic_ws_platform(platform: Platform, channel: String, ws_url: &str, tx: broadcast::Sender<FluxEvent>) {
    let clean = channel.trim().to_string();
    loop {
        if let Ok((ws_stream, _)) = connect_async(ws_url).await {
            let (mut write, mut read) = ws_stream.split();
            let join_msg = json!({ "type": "join", "channel": clean, "room": clean });
            let _ = write.send(Message::Text(join_msg.to_string())).await;
            let _ = tx.send(FluxEvent::Status(PlatformStatus {
                platform: platform.clone(),
                connected: true,
                info: format!("{:?} подключен: {}", platform, clean),
            }));

            while let Some(Ok(msg)) = read.next().await {
                if let Message::Text(raw) = msg {
                    if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                        if let Some(text) = v["text"].as_str().or_else(|| v["message"].as_str()) {
                            let user = v["user"].as_str().or_else(|| v["username"].as_str()).unwrap_or("Viewer").to_string();
                            if let Some(pts) = v["points"].as_u64() {
                                let _ = tx.send(FluxEvent::ChannelPoints(ChannelPointsEvent {
                                    id: Uuid::new_v4().to_string(),
                                    platform: platform.clone(),
                                    channel: clean.clone(),
                                    username: user.clone(),
                                    reward_title: v["reward"].as_str().unwrap_or("Награда за баллы").into(),
                                    cost: pts,
                                    user_input: text.to_string(),
                                    timestamp: now_ts(),
                                }));
                            }
                            let _ = tx.send(FluxEvent::Chat(ChatMessage {
                                id: Uuid::new_v4().to_string(),
                                platform: platform.clone(),
                                channel: clean.clone(),
                                author: Author { id: user.clone(), username: user.clone(), display_name: user, color: "#38bdf8".into(), badges: vec![], is_mod: false, is_vip: false, is_sub: false },
                                text: text.to_string(),
                                emotes: vec![],
                                timestamp: now_ts(),
                            }));
                        }
                    }
                }
            }
        }
        tokio::time::sleep(tokio::time::Duration::from_secs(6)).await;
    }
}

pub async fn start_donatty_listener(token: String, tx: broadcast::Sender<FluxEvent>) {
    let t = token.trim();
    if t.is_empty() { return; }
    let ws_url = format!("wss://widget.donatty.com/socket.io/?EIO=3&transport=websocket&token={}", t);
    loop {
        if let Ok((ws_stream, _)) = connect_async(&ws_url).await {
            let (mut write, mut read) = ws_stream.split();
            let _ = tx.send(FluxEvent::Status(PlatformStatus { platform: Platform::System, connected: true, info: "Donatty подключен".into() }));
            let mut ping = tokio::time::interval(tokio::time::Duration::from_secs(20));
            loop {
                tokio::select! {
                    _ = ping.tick() => { if write.send(Message::Text("2".into())).await.is_err() { break; } }
                    incoming = read.next() => {
                        match incoming {
                            Some(Ok(Message::Text(raw))) => {
                                if let Some(rest) = raw.strip_prefix("42") {
                                    if let Ok(arr) = serde_json::from_str::<Value>(rest) {
                                        if arr[0].as_str() == Some("donation") {
                                            let d = &arr[1];
                                            let _ = tx.send(FluxEvent::Alert(StreamAlert {
                                                id: Uuid::new_v4().to_string(),
                                                service: "Donatty".into(),
                                                username: d["username"].as_str().unwrap_or("Гость").into(),
                                                amount: d["amount"].to_string(),
                                                currency: d["currency"].as_str().unwrap_or("RUB").into(),
                                                message: d["message"].as_str().unwrap_or("").into(),
                                                timestamp: now_ts(),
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
                            Some(Ok(_)) => {}
                            _ => break,
                        }
                    }
                }
            }
        }
        tokio::time::sleep(tokio::time::Duration::from_secs(6)).await;
    }
}

pub async fn start_streamelements_listener(jwt: String, tx: broadcast::Sender<FluxEvent>) {
    let token = jwt.trim();
    if token.is_empty() { return; }
    let ws_url = "wss://realtime.streamelements.com/socket.io/?EIO=3&transport=websocket";
    loop {
        if let Ok((ws_stream, _)) = connect_async(ws_url).await {
            let (mut write, mut read) = ws_stream.split();
            let auth = format!("42[\"authenticate\",{}]", json!({ "method": "jwt", "token": token }));
            let _ = write.send(Message::Text(auth.into())).await;
            let _ = tx.send(FluxEvent::Status(PlatformStatus { platform: Platform::System, connected: true, info: "StreamElements подключен".into() }));

            while let Some(Ok(Message::Text(raw))) = read.next().await {
                if let Some(rest) = raw.strip_prefix("42") {
                    if let Ok(arr) = serde_json::from_str::<Value>(rest) {
                        if arr[0].as_str() == Some("event") && arr[1]["type"].as_str() == Some("tip") {
                            let data = &arr[1]["data"];
                            let _ = tx.send(FluxEvent::Alert(StreamAlert {
                                id: Uuid::new_v4().to_string(),
                                service: "StreamElements".into(),
                                username: data["username"].as_str().unwrap_or("Supporter").into(),
                                amount: data["amount"].to_string(),
                                currency: data["currency"].as_str().unwrap_or("USD").into(),
                                message: data["message"].as_str().unwrap_or("").into(),
                                timestamp: now_ts(),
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
        tokio::time::sleep(tokio::time::Duration::from_secs(6)).await;
    }
}

pub async fn start_streamlabs_listener(token: String, tx: broadcast::Sender<FluxEvent>) {
    let tok = token.trim();
    if tok.is_empty() { return; }
    let ws_url = format!("wss://sockets.streamlabs.com?token={}", tok);
    loop {
        if let Ok((ws_stream, _)) = connect_async(&ws_url).await {
            let (_, mut read) = ws_stream.split();
            let _ = tx.send(FluxEvent::Status(PlatformStatus { platform: Platform::System, connected: true, info: "Streamlabs подключен".into() }));
            while let Some(Ok(Message::Text(raw))) = read.next().await {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if v["type"].as_str() == Some("donation") {
                        if let Some(msg_arr) = v["message"].as_array() {
                            for m in msg_arr {
                                let _ = tx.send(FluxEvent::Alert(StreamAlert {
                                    id: Uuid::new_v4().to_string(),
                                    service: "Streamlabs".into(),
                                    username: m["from"].as_str().unwrap_or("Donor").into(),
                                    amount: m["amount"].to_string(),
                                    currency: m["currency"].as_str().unwrap_or("USD").into(),
                                    message: m["message"].as_str().unwrap_or("").into(),
                                    timestamp: now_ts(),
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
        tokio::time::sleep(tokio::time::Duration::from_secs(6)).await;
    }
}

pub async fn start_boosty_poller(slug: String, tx: broadcast::Sender<FluxEvent>) {
    let clean = slug.trim().to_lowercase();
    if clean.is_empty() { return; }
    let _ = tx.send(FluxEvent::Status(PlatformStatus { platform: Platform::System, connected: true, info: format!("Boosty активен: {}", clean) }));
    let client = reqwest::Client::new();
    let mut seen_posts: HashSet<String> = HashSet::new();

    loop {
        let url = format!("https://api.boosty.to/v1/blog/{}/post/?limit=5", clean);
        if let Ok(resp) = client.get(&url).send().await {
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(data) = v["data"].as_array() {
                    for p in data {
                        let id = p["id"].as_str().unwrap_or("").to_string();
                        if id.is_empty() || !seen_posts.insert(id) { continue; }
                        let title = p["title"].as_str().unwrap_or("Новый пост/поддержка на Boosty");
                        let _ = tx.send(FluxEvent::Alert(StreamAlert {
                            id: Uuid::new_v4().to_string(),
                            service: "Boosty".into(),
                            username: clean.clone(),
                            amount: "Boost".into(),
                            currency: "".into(),
                            message: title.to_string(),
                            timestamp: now_ts(),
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
        tokio::time::sleep(tokio::time::Duration::from_secs(20)).await;
    }
}
