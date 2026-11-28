use crate::models::Emote;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub async fn fetch_7tv_global() -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(resp) = reqwest::get("https://7tv.io/v3/emote-sets/global").await {
        if let Ok(v) = resp.json::<Value>().await {
            parse_7tv_emote_array(&v["emotes"], &mut map);
        }
    }
    map
}

pub async fn fetch_7tv_twitch_channel(room_id: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let url = format!("https://7tv.io/v3/users/twitch/{}", room_id);
    if let Ok(resp) = reqwest::get(&url).await {
        if let Ok(v) = resp.json::<Value>().await {
            parse_7tv_emote_array(&v["emote_set"]["emotes"], &mut map);
        }
    }
    map
}

fn parse_7tv_emote_array(arr_val: &Value, map: &mut HashMap<String, String>) {
    if let Some(arr) = arr_val.as_array() {
        for item in arr {
            let name = item["name"].as_str().unwrap_or("");
            let host_url = item["data"]["host"]["url"].as_str().unwrap_or("");
            if !name.is_empty() && !host_url.is_empty() {
                let full_url = if host_url.starts_with("//") {
                    format!("https:{}/2x.webp", host_url)
                } else {
                    format!("{}/2x.webp", host_url)
                };
                map.insert(name.to_string(), full_url);
            }
        }
    }
}

pub fn extract_twitch_native_emotes(text: &str, emotes_tag: &str) -> Vec<Emote> {
    let mut result = Vec::new();
    if emotes_tag.is_empty() {
        return result;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut seen = HashSet::new();

    for group in emotes_tag.split('/') {
        if let Some((emote_id, ranges)) = group.split_once(':') {
            if let Some(first_range) = ranges.split(',').next() {
                if let Some((start_s, end_s)) = first_range.split_once('-') {
                    if let (Ok(start), Ok(end)) = (start_s.parse::<usize>(), end_s.parse::<usize>()) {
                        if start <= end && end < chars.len() {
                            let code: String = chars[start..=end].iter().collect();
                            if seen.insert(code.clone()) {
                                result.push(Emote {
                                    code,
                                    url: format!(
                                        "https://static-cdn.jtvnw.net/emoticons/v2/{}/default/dark/2.0",
                                        emote_id
                                    ),
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    result
}

pub fn match_text_emotes(text: &str, dict: &HashMap<String, String>, existing: &mut Vec<Emote>) {
    let mut seen: HashSet<String> = existing.iter().map(|e| e.code.clone()).collect();
    for word in text.split_whitespace() {
        if let Some(url) = dict.get(word) {
            if seen.insert(word.to_string()) {
                existing.push(Emote {
                    code: word.to_string(),
                    url: url.clone(),
                });
            }
        }
    }
}
