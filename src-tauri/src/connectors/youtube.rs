use crate::models::{Author, ChatMessage, FluxEvent, Platform, PlatformStatus, StreamStats};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;

fn extract_after<'a>(text: &'a str, anchor: &str, start_pat: &str, end_pat: &str) -> Option<&'a str> {
    let anchor_pos = text.find(anchor)?;
    let sub = &text[anchor_pos..];
    let start = sub.find(start_pat)? + start_pat.len();
    let rest = &sub[start..];
    let end = rest.find(end_pat)?;
    Some(&rest[..end])
}

fn parse_digits_from_text(s: &str) -> Option<u64> {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() { None } else { digits.parse::<u64>().ok() }
}

fn extract_youtube_stats_from_html(html: &str) -> (Option<u64>, Option<u64>) {
    let viewers = extract_after(html, "\"viewCount\"", "\"runs\":[{\"text\":\"", "\"")
        .and_then(parse_digits_from_text)
        .or_else(|| extract_after(html, "\"watchingText\"", "\"simpleText\":\"", "\"").and_then(parse_digits_from_text));

    let likes = extract_after(html, "\"likeCount\"", "\"simpleText\":\"", "\"")
        .and_then(parse_digits_from_text)
        .or_else(|| extract_after(html, "like this video along with", "\"label\":\"", " ").and_then(parse_digits_from_text));

    (viewers, likes)
}

fn build_youtube_url(input: &str) -> String {
    let s = input.trim();
    if s.starts_with("http://") || s.starts_with("https://") { s.to_string() }
    else if s.starts_with('@') { format!("https://www.youtube.com/{}/live", s) }
    else if s.len() == 11 && !s.contains('/') { format!("https://www.youtube.com/watch?v={}", s) }
    else { format!("https://www.youtube.com/@{}/live", s) }
}

pub async fn start_youtube_listener(channel_input: String, tx: broadcast::Sender<FluxEvent>) {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36")
        .build()
        .unwrap_or_default();

    let target_url = build_youtube_url(&channel_input);
    let mut seen_ids: HashSet<String> = HashSet::new();

    loop {
        if let Ok(resp) = client
            .get(&target_url)
            .header("Cookie", "CONSENT=YES+cb.20210328-17-p0.en+FX+471")
            .header("Accept-Language", "ru-RU,ru;q=0.9,en-US;q=0.8")
            .send()
            .await
        {
            if let Ok(html) = resp.text().await {
                let (viewers, likes) = extract_youtube_stats_from_html(&html);
                if viewers.is_some() || likes.is_some() {
                    let _ = tx.send(FluxEvent::Stats(StreamStats {
                        platform: Platform::YouTube,
                        channel: channel_input.clone(),
                        viewers,
                        likes,
                    }));
                }

                let api_key = extract_after(&html, "INNERTUBE_API_KEY", "\":\"", "\"").map(|s| s.to_string());
                let continuation = extract_after(&html, "liveChatRenderer", "\"continuation\":\"", "\"")
                    .or_else(|| extract_after(&html, "reloadContinuationData", "\"continuation\":\"", "\""))
                    .map(|s| s.to_string());

                if let (Some(key), Some(mut cont_token)) = (api_key, continuation) {
                    let _ = tx.send(FluxEvent::Status(PlatformStatus {
                        platform: Platform::YouTube,
                        connected: true,
                        info: format!("YouTube подключен: {}", channel_input),
                    }));

                    let chat_endpoint = format!("https://www.youtube.com/youtubei/v1/live_chat/get_live_chat?key={}", key);
                    let mut ticks: u32 = 0;

                    loop {
                        if ticks % 15 == 1 {
                            if let Ok(r2) = client.get(&target_url).header("Cookie", "CONSENT=YES+cb.20210328-17-p0.en+FX+471").send().await {
                                if let Ok(h2) = r2.text().await {
                                    let (v2, l2) = extract_youtube_stats_from_html(&h2);
                                    if v2.is_some() || l2.is_some() {
                                        let _ = tx.send(FluxEvent::Stats(StreamStats {
                                            platform: Platform::YouTube,
                                            channel: channel_input.clone(),
                                            viewers: v2,
                                            likes: l2,
                                        }));
                                    }
                                }
                            }
                        }
                        ticks += 1;

                        let body = json!({
                            "context": { "client": { "clientName": "WEB", "clientVersion": "2.20240726.00.00" } },
                            "continuation": cont_token
                        });

                        if let Ok(chat_resp) = client.post(&chat_endpoint).json(&body).send().await {
                            if let Ok(v) = chat_resp.json::<Value>().await {
                                let cont_node = &v["continuationContents"]["liveChatContinuation"];
                                if let Some(actions) = cont_node["actions"].as_array() {
                                    for action in actions {
                                        let renderer = &action["addChatItemAction"]["item"]["liveChatTextMessageRenderer"];
                                        if !renderer.is_null() {
                                            let msg_id = renderer["id"].as_str().unwrap_or("").to_string();
                                            if msg_id.is_empty() || seen_ids.contains(&msg_id) { continue; }
                                            seen_ids.insert(msg_id.clone());
                                            if seen_ids.len() > 1000 { seen_ids.clear(); }

                                            let author_name = renderer["authorName"]["simpleText"].as_str().unwrap_or("YouTube User").to_string();
                                            let mut text = String::new();
                                            if let Some(runs) = renderer["message"]["runs"].as_array() {
                                                for r in runs {
                                                    if let Some(t) = r["text"].as_str() { text.push_str(t); }
                                                    else if let Some(sh) = r["emoji"]["shortcuts"][0].as_str() { text.push_str(sh); }
                                                }
                                            }
                                            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                                            let _ = tx.send(FluxEvent::Chat(ChatMessage {
                                                id: msg_id,
                                                platform: Platform::YouTube,
                                                channel: channel_input.clone(),
                                                author: Author {
                                                    id: renderer["authorExternalChannelId"].as_str().unwrap_or("0").to_string(),
                                                    username: author_name.clone(),
                                                    display_name: author_name,
                                                    color: "#ef4444".into(),
                                                    badges: vec![],
                                                    is_mod: false,
                                                    is_vip: false,
                                                    is_sub: false,
                                                },
                                                text,
                                                emotes: vec![],
                                                timestamp: now,
                                            }));
                                        }
                                    }
                                }

                                let next_cont = cont_node["continuations"][0]["invalidationContinuationData"]["continuation"]
                                    .as_str()
                                    .or_else(|| cont_node["continuations"][0]["timedContinuationData"]["continuation"].as_str())
                                    .or_else(|| cont_node["continuations"][0]["reloadContinuationData"]["continuation"].as_str());

                                if let Some(nc) = next_cont { cont_token = nc.to_string(); } else { break; }
                            } else { break; }
                        } else { break; }

                        tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                    }
                }
            }
        }
        tokio::time::sleep(tokio::time::Duration::from_secs(10)).await;
    }
}
