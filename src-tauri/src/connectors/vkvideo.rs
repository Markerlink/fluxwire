use crate::models::{Author, ChatMessage, Emote, FluxEvent, Platform, PlatformStatus, StreamStats};
use serde_json::Value;
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;

fn clean_vk_slug(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    if let Some(pos) = s.rfind('/') { s[pos + 1..].to_lowercase() } else { s.to_lowercase() }
}

fn parse_vk_message_blocks(data_arr: &Value) -> (String, Vec<Emote>) {
    let mut result = String::new();
    let mut emotes = Vec::new();
    let mut seen = HashSet::new();

    if let Some(blocks) = data_arr.as_array() {
        for block in blocks {
            let b_type = block["type"].as_str().unwrap_or("");
            if b_type == "text" {
                if let Some(raw_content) = block["content"].as_str() {
                    if !raw_content.is_empty() {
                        if let Ok(parsed) = serde_json::from_str::<Value>(raw_content) {
                            if let Some(txt) = parsed[0].as_str() { result.push_str(txt); }
                        } else { result.push_str(raw_content); }
                    }
                }
            } else if b_type == "mention" {
                if let Some(nick) = block["displayName"].as_str() { result.push_str(&format!(" @{} ", nick)); }
            } else if b_type == "smile" {
                let name = block["name"].as_str().unwrap_or("vk_smile");
                let url = block["mediumUrl"].as_str().or_else(|| block["smallUrl"].as_str()).unwrap_or("");
                if !url.is_empty() {
                    let code = format!(":{}:", name);
                    result.push_str(&format!(" {} ", code));
                    if seen.insert(code.clone()) { emotes.push(Emote { code, url: url.to_string() }); }
                }
            }
        }
    }
    (result.trim().to_string(), emotes)
}

async fn poll_vk_stream_stats(client: &reqwest::Client, slug: &str, tx: &broadcast::Sender<FluxEvent>) {
    let primary = format!("https://api.live.vkvideo.ru/v1/blog/{}/public_video_stream", slug);
    let fallback = format!("https://api.vkplay.live/v1/blog/{}/public_video_stream", slug);
    let resp = match client.get(&primary).send().await {
        Ok(r) if r.status().is_success() => Some(r),
        _ => client.get(&fallback).send().await.ok(),
    };
    if let Some(r) = resp {
        if let Ok(v) = r.json::<Value>().await {
            let stream_node = if v["data"].is_object() { &v["data"] } else { &v };
            let viewers = stream_node["count"]["viewers"].as_u64().or_else(|| stream_node["viewersCount"].as_u64());
            let likes = stream_node["count"]["likes"].as_u64().or_else(|| stream_node["likesCount"].as_u64());
            if viewers.is_some() || likes.is_some() {
                let _ = tx.send(FluxEvent::Stats(StreamStats {
                    platform: Platform::VkVideo,
                    channel: slug.to_string(),
                    viewers,
                    likes,
                }));
            }
        }
    }
}

pub async fn start_vkvideo_listener(channel_input: String, tx: broadcast::Sender<FluxEvent>) {
    let slug = clean_vk_slug(&channel_input);
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/128.0.0.0 Safari/537.36")
        .build()
        .unwrap_or_default();

    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut first_batch = true;
    let mut tick: u32 = 0;

    let _ = tx.send(FluxEvent::Status(PlatformStatus {
        platform: Platform::VkVideo,
        connected: true,
        info: format!("VK Video Live подключен: {}", slug),
    }));

    loop {
        if tick.is_multiple_of(5) { poll_vk_stream_stats(&client, &slug, &tx).await; }
        tick += 1;

        let url_primary = format!("https://api.live.vkvideo.ru/v1/blog/{}/public_video_stream/chat?limit=25", slug);
        let url_fallback = format!("https://api.vkplay.live/v1/blog/{}/public_video_stream/chat?limit=25", slug);
        let resp_opt = match client.get(&url_primary).send().await {
            Ok(r) if r.status().is_success() => Some(r),
            _ => client.get(&url_fallback).send().await.ok(),
        };

        if let Some(resp) = resp_opt {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(items) = json["data"].as_array() {
                    for item in items.iter().rev() {
                        let msg_id = item["id"].to_string();
                        if msg_id.is_empty() || seen_ids.contains(&msg_id) { continue; }
                        seen_ids.insert(msg_id.clone());
                        if first_batch { continue; }

                        let (text, emotes) = parse_vk_message_blocks(&item["data"]);
                        if text.is_empty() && emotes.is_empty() { continue; }

                        let author_obj = &item["author"];
                        let display_name = author_obj["displayName"].as_str().or_else(|| author_obj["nick"].as_str()).unwrap_or("VK Зритель").to_string();
                        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();

                        let _ = tx.send(FluxEvent::Chat(ChatMessage {
                            id: msg_id,
                            platform: Platform::VkVideo,
                            channel: slug.clone(),
                            author: Author {
                                id: author_obj["id"].to_string(),
                                username: display_name.clone(),
                                display_name,
                                color: "#0077ff".into(),
                                badges: vec![],
                                is_mod: false,
                                is_vip: false,
                                is_sub: false,
                            },
                            text,
                            emotes,
                            timestamp: now,
                        }));
                    }
                    first_batch = false;
                }
            }
        }
        if seen_ids.len() > 1000 { seen_ids.clear(); }
        tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
    }
}
