use crate::emotes::{extract_twitch_native_emotes, fetch_7tv_global, fetch_7tv_twitch_channel, match_text_emotes};
use crate::models::{Author, ChannelPointsEvent, ChatMessage, FluxEvent, Platform, PlatformStatus};
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, RwLock};
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use uuid::Uuid;

fn fallback_color(username: &str) -> String {
    let colors = ["#FF4A4A", "#38BDF8", "#4ADE80", "#FACC15", "#C084FC", "#FB923C", "#F472B6", "#2DD4BF"];
    let hash: usize = username.bytes().map(|b| b as usize).sum();
    colors[hash % colors.len()].to_string()
}

pub async fn start_twitch_listener(channel: String, tx: broadcast::Sender<FluxEvent>) {
    let clean_channel = channel.trim().trim_start_matches('#').to_lowercase();
    let url = "wss://irc-ws.chat.twitch.tv:443";
    let emote_dict: Arc<RwLock<HashMap<String, String>>> = Arc::new(RwLock::new(HashMap::new()));

    {
        let dict_clone = emote_dict.clone();
        tokio::spawn(async move {
            let global = fetch_7tv_global().await;
            dict_clone.write().await.extend(global);
        });
    }

    let mut room_emotes_loaded = false;

    loop {
        if let Ok((ws_stream, _)) = connect_async(url).await {
            let (mut write, mut read) = ws_stream.split();
            let _ = write.send(Message::Text("CAP REQ :twitch.tv/tags twitch.tv/commands".into())).await;
            let _ = write.send(Message::Text("PASS oauth:justinfan12345".into())).await;
            let _ = write.send(Message::Text("NICK justinfan12345".into())).await;
            let _ = write.send(Message::Text(format!("JOIN #{}", clean_channel))).await;

            let _ = tx.send(FluxEvent::Status(PlatformStatus {
                platform: Platform::Twitch,
                connected: true,
                info: format!("Twitch подключен: #{}", clean_channel),
            }));

            while let Some(Ok(msg)) = read.next().await {
                if let Message::Text(raw) = msg {
                    for line in raw.lines() {
                        if line.starts_with("PING") {
                            let _ = write.send(Message::Text("PONG :tmi.twitch.tv".into())).await;
                            continue;
                        }
                        if !room_emotes_loaded && line.contains(" ROOMSTATE ") {
                            if let Some(room_id) = extract_tag_value(line, "room-id") {
                                room_emotes_loaded = true;
                                let dict_clone = emote_dict.clone();
                                let rid = room_id.to_string();
                                tokio::spawn(async move {
                                    let ch_emotes = fetch_7tv_twitch_channel(&rid).await;
                                    dict_clone.write().await.extend(ch_emotes);
                                });
                            }
                        }
                        if let Some((mut chat_msg, reward_opt)) = parse_twitch_line(line, &clean_channel) {
                            if let Some(cp) = reward_opt {
                                let _ = tx.send(FluxEvent::ChannelPoints(cp));
                            }
                            let dict = emote_dict.read().await;
                            match_text_emotes(&chat_msg.text, &dict, &mut chat_msg.emotes);
                            let _ = tx.send(FluxEvent::Chat(chat_msg));
                        }
                    }
                }
            }
        }
        tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
    }
}

fn extract_tag_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    if !line.starts_with('@') { return None; }
    let tags_part = line[1..].split(' ').next()?;
    for kv in tags_part.split(';') {
        if let Some((k, v)) = kv.split_once('=') {
            if k == key && !v.is_empty() { return Some(v); }
        }
    }
    None
}

fn parse_twitch_line(line: &str, channel: &str) -> Option<(ChatMessage, Option<ChannelPointsEvent>)> {
    let (tags_str, rest) = if let Some(stripped) = line.strip_prefix('@') {
        let mut parts = stripped.splitn(2, ' ');
        (parts.next()?, parts.next()?)
    } else { ("", line) };

    if !rest.contains(" PRIVMSG ") { return None; }

    let mut tags = HashMap::new();
    for tag in tags_str.split(';') {
        if let Some((k, v)) = tag.split_once('=') { tags.insert(k, v.replace("\\s", " ")); }
    }

    let prefix_and_cmd = rest.split(" PRIVMSG ").next()?;
    let username = prefix_and_cmd.split('!').next()?.trim_start_matches(':').to_string();
    let text = rest.split(" PRIVMSG ").nth(1)?.split_once(" :")?.1.to_string();

    let display_name = tags.get("display-name").filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| username.clone());
    let color = tags.get("color").filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| fallback_color(&username));

    let badges_raw = tags.get("badges").cloned().unwrap_or_default();
    let mut badges = Vec::new();
    if badges_raw.contains("broadcaster") { badges.push("STREAMER".to_string()); }
    if badges_raw.contains("moderator") || tags.get("mod").map(|s| s.as_str()) == Some("1") { badges.push("MOD".to_string()); }
    if badges_raw.contains("vip") { badges.push("VIP".to_string()); }
    if badges_raw.contains("subscriber") || tags.get("subscriber").map(|s| s.as_str()) == Some("1") { badges.push("SUB".to_string()); }

    let emotes_raw = tags.get("emotes").cloned().unwrap_or_default();
    let emotes = extract_twitch_native_emotes(&text, &emotes_raw);
    let id = tags.get("id").cloned().unwrap_or_else(|| Uuid::new_v4().to_string());
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();

    let reward_event = if tags.contains_key("custom-reward-id") {
        Some(ChannelPointsEvent {
            id: Uuid::new_v4().to_string(),
            platform: Platform::Twitch,
            channel: channel.to_string(),
            username: display_name.clone(),
            reward_title: tags.get("custom-reward-title").cloned().unwrap_or_else(|| "Награда за баллы".into()),
            cost: 0,
            user_input: text.clone(),
            timestamp: now,
        })
    } else {
        None
    };

    Some((
        ChatMessage {
            id,
            platform: Platform::Twitch,
            channel: channel.to_string(),
            author: Author {
                id: tags.get("user-id").cloned().unwrap_or_else(|| "0".into()),
                username,
                display_name,
                color,
                is_mod: badges.iter().any(|b| b == "MOD" || b == "STREAMER"),
                is_vip: badges.iter().any(|b| b == "VIP"),
                is_sub: badges.iter().any(|b| b == "SUB"),
                badges,
            },
            text,
            emotes,
            timestamp: now,
        },
        reward_event,
    ))
}
