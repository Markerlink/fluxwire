use crate::models::{CustomAlertRule, StreamAlert};
use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::sync::Mutex;

pub const MEDIA_PORT: u16 = 9451;

pub fn media_dir() -> PathBuf {
    let base = std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join(".local/share/fluxwire/media");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub struct MediaPlayer {
    active_pid: Arc<Mutex<Option<u32>>>,
}

impl MediaPlayer {
    pub fn new() -> Self {
        Self {
            active_pid: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn play(&self, audio_url: String, video_url: String, volume: f32) {
        let raw_source = if !audio_url.trim().is_empty() {
            audio_url.trim().to_string()
        } else if !video_url.trim().is_empty() && !is_image_file(video_url.trim()) {
            video_url.trim().to_string()
        } else {
            return;
        };

        // Если это локальный URL нашего медиасервера — берём путь напрямую с диска
        let source = resolve_local_or_url(&raw_source);
        let vol_pct = (volume.clamp(0.0, 1.0) * 100.0).round() as u32;

        if let Some(pid) = self.active_pid.lock().await.take() {
            let _ = Command::new("kill")
                .args(["-9", &pid.to_string()])
                .output()
                .await;
        }

        let pid_holder = self.active_pid.clone();
        let vol_arg = format!("--volume={}", vol_pct);
        let ff_vol = vol_pct.to_string();

        let child = Command::new("mpv")
            .args(["--no-video", "--really-quiet", &vol_arg, &source])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .or_else(|_| {
                Command::new("ffplay")
                    .args(["-nodisp", "-autoexit", "-loglevel", "quiet", "-volume", &ff_vol, &source])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
            })
            .or_else(|_| {
                Command::new("gst-play-1.0")
                    .args(["--quiet", &source])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
            })
            .or_else(|_| {
                Command::new("pw-play")
                    .arg(&source)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
            });

        if let Ok(mut proc) = child {
            *pid_holder.lock().await = proc.id();
            tokio::spawn(async move {
                let _ = proc.wait().await;
                *pid_holder.lock().await = None;
            });
        }
    }
}

fn resolve_local_or_url(raw: &str) -> String {
    let prefix = format!("http://127.0.0.1:{}/file?name=", MEDIA_PORT);
    if let Some(rest) = raw.strip_prefix(&prefix) {
        let name = url_decode(rest.split('&').next().unwrap_or(rest));
        if let Some(safe) = safe_basename(&name) {
            let path = media_dir().join(safe);
            if path.exists() {
                return path.to_string_lossy().to_string();
            }
        }
    }
    raw.to_string()
}

pub fn evaluate_custom_alerts(
    rules: &[CustomAlertRule],
    event_kind: &str,
    username: &str,
    platform: &str,
    text: &str,
    reward_title: &str,
) -> Vec<StreamAlert> {
    let mut matched = Vec::new();
    let text_lc = text.trim().to_lowercase();
    let reward_lc = reward_title.trim().to_lowercase();

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);

    for (idx, rule) in rules.iter().enumerate() {
        if !rule.enabled {
            continue;
        }

        let match_lc = rule.match_value.trim().to_lowercase();
        let keywords: Vec<String> = rule
            .trigger_words
            .iter()
            .map(|w| w.trim().to_lowercase())
            .filter(|w| !w.is_empty())
            .collect();

        let is_hit = match rule.trigger_type.as_str() {
            "command" if event_kind == "chat" => {
                let cmd_ok = !match_lc.is_empty() && text_lc.starts_with(&match_lc);
                let kw_ok = !keywords.is_empty() && keywords.iter().any(|k| text_lc.contains(k));
                cmd_ok || kw_ok
            }
            "keyword" if event_kind == "chat" => {
                let kw_ok = keywords.iter().any(|k| text_lc.contains(k));
                let mv_ok = !match_lc.is_empty() && text_lc.contains(&match_lc);
                kw_ok || mv_ok
            }
            "points" if event_kind == "points" => {
                let title_ok = match_lc.is_empty() || reward_lc.contains(&match_lc);
                let words_ok = keywords.is_empty()
                    || keywords
                        .iter()
                        .any(|k| text_lc.contains(k) || reward_lc.contains(k));
                title_ok && words_ok
            }
            "any_chat" if event_kind == "chat" => true,
            _ => false,
        };

        if is_hit {
            let render = |tpl: &str| {
                tpl.replace("{user}", username)
                    .replace("{platform}", platform)
                    .replace("{text}", text)
                    .replace("{reward}", reward_title)
            };

            let title = if rule.title_template.trim().is_empty() {
                username.to_string()
            } else {
                render(&rule.title_template)
            };

            let msg = if rule.message_template.trim().is_empty() {
                if !text.trim().is_empty() {
                    text.to_string()
                } else {
                    reward_title.to_string()
                }
            } else {
                render(&rule.message_template)
            };

            matched.push(StreamAlert {
                id: format!("custom-{}-{}", now_ms, idx),
                service: format!("Алерт: {}", rule.name),
                username: title,
                amount: if event_kind == "points" {
                    reward_title.to_string()
                } else {
                    rule.name.clone()
                },
                currency: String::new(),
                message: msg,
                video_url: rule.video_url.clone(),
                audio_url: rule.audio_url.clone(),
                duration_sec: if rule.duration_sec == 0 { 6 } else { rule.duration_sec },
                volume: rule.volume.clamp(0.0, 1.0),
                accent_color: rule.accent_color.clone(),
                timestamp: now_ms as u64,
            });
        }
    }

    matched
}

pub async fn start_media_server() {
    let addr = format!("127.0.0.1:{}", MEDIA_PORT);
    let listener = match TcpListener::bind(&addr).await {
        Ok(l) => {
            println!("[FluxWire] Медиасервер алертов запущен: http://{}", addr);
            l
        }
        Err(e) => {
            eprintln!("[FluxWire] Не удалось запустить медиасервер на {}: {}", addr, e);
            return;
        }
    };

    loop {
        if let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let _ = handle_connection(stream).await;
            });
        }
    }
}

async fn handle_connection(mut stream: TcpStream) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(8192);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            let _ = stream.flush().await;
        return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 65536 {
            let _ = stream.flush().await;
        return Ok(());
        }
    };

    let header_str = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = header_str.lines();
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");

    let mut content_length: usize = 0;
    let mut range_header: Option<String> = None;

    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "content-length" {
                content_length = val.parse().unwrap_or(0);
            } else if key == "range" {
                range_header = Some(val.to_string());
            }
        }
    }

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: *\r\nContent-Length: 0\r\n\r\n";
        stream.write_all(resp.as_bytes()).await?;
        let _ = stream.flush().await;
        return Ok(());
    }

    let (path, query) = raw_target.split_once('?').unwrap_or((raw_target, ""));

    if method == "POST" && path == "/upload" {
        const MAX_SIZE: usize = 150 * 1024 * 1024;
        if content_length == 0 || content_length > MAX_SIZE {
            let resp = "HTTP/1.1 400 Bad Request\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
            stream.write_all(resp.as_bytes()).await?;
            let _ = stream.flush().await;
        return Ok(());
        }

        let mut body = buf[header_end + 4..].to_vec();
        let mut chunk = vec![0u8; 65536];
        while body.len() < content_length {
            let n = stream.read(&mut chunk).await?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..n]);
        }
        body.truncate(content_length);

        let orig_name = query_param(query, "name").unwrap_or_else(|| "media.bin".into());
        let clean = sanitize_upload_name(&orig_name);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let saved_name = format!("{}_{}", ts, clean);
        let dest = media_dir().join(&saved_name);

        if tokio::fs::write(&dest, &body).await.is_ok() {
            let url = format!("http://127.0.0.1:{}/file?name={}", MEDIA_PORT, saved_name);
            let json = format!(r#"{{"url":"{}","filename":"{}"}}"#, url, saved_name);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                json.len(),
                json
            );
            stream.write_all(resp.as_bytes()).await?;
        } else {
            let resp = "HTTP/1.1 500 Internal Server Error\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
            stream.write_all(resp.as_bytes()).await?;
        }
        let _ = stream.flush().await;
        return Ok(());
    }

    if method == "GET" && path == "/file" {
        let name = match query_param(query, "name").and_then(|n| safe_basename(&n)) {
            Some(n) => n,
            None => {
                let resp = "HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
                stream.write_all(resp.as_bytes()).await?;
                let _ = stream.flush().await;
        return Ok(());
            }
        };

        let file_path = media_dir().join(&name);
        let mut file = match tokio::fs::File::open(&file_path).await {
            Ok(f) => f,
            Err(_) => {
                let resp = "HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
                stream.write_all(resp.as_bytes()).await?;
                let _ = stream.flush().await;
        return Ok(());
            }
        };

        let file_len = file.metadata().await?.len();
        let mime = guess_mime(&name);

        let (status_line, start, end) = if let Some(rh) = range_header.filter(|_| !is_image_file(&name)) {
            if let Some((s, e)) = parse_byte_range(&rh, file_len) {
                ("HTTP/1.1 206 Partial Content", s, e)
            } else {
                ("HTTP/1.1 200 OK", 0, file_len.saturating_sub(1))
            }
        } else {
            ("HTTP/1.1 200 OK", 0, file_len.saturating_sub(1))
        };

        let send_len = if file_len == 0 { 0 } else { end - start + 1 };
        let mut resp_hdr = format!(
            "{}\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: {}\r\n",
            status_line, mime, send_len
        );
        if status_line.contains("206") {
            resp_hdr.push_str(&format!("Content-Range: bytes {}-{}/{}\r\n", start, end, file_len));
        }
        resp_hdr.push_str("\r\n");
        stream.write_all(resp_hdr.as_bytes()).await?;

        if send_len > 0 {
            file.seek(std::io::SeekFrom::Start(start)).await?;
            let mut remaining = send_len;
            let mut buf_io = vec![0u8; 65536];
            while remaining > 0 {
                let to_read = (remaining as usize).min(buf_io.len());
                let n = file.read(&mut buf_io[..to_read]).await?;
                if n == 0 {
                    break;
                }
                stream.write_all(&buf_io[..n]).await?;
                remaining -= n as u64;
            }
        }
        let _ = stream.flush().await;
        return Ok(());
    }

    let resp = "HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
    stream.write_all(resp.as_bytes()).await?;
    Ok(())
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(url_decode(v));
            }
        }
    }
    None
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn safe_basename(name: &str) -> Option<String> {
    if name.contains('/') || name.contains('\\') || name.contains("..") || name.is_empty() {
        return None;
    }
    Some(name.to_string())
}

fn sanitize_upload_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        return "alert_media.bin".into();
    }
    if trimmed.len() <= 80 {
        return trimmed.to_string();
    }
    if let Some((stem, ext)) = trimmed.rsplit_once('.') {
        let ext_clean: String = ext.chars().take(12).collect();
        let stem_limit = 80usize.saturating_sub(ext_clean.len() + 1);
        let stem_clean: String = stem.chars().take(stem_limit).collect();
        format!("{}.{}", stem_clean, ext_clean)
    } else {
        trimmed.chars().take(80).collect()
    }
}

fn parse_byte_range(header: &str, file_len: u64) -> Option<(u64, u64)> {
    let spec = header.strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (s_str, e_str) = first.split_once('-')?;
    if file_len == 0 {
        return None;
    }
    let start: u64 = if s_str.is_empty() { 0 } else { s_str.parse().ok()? };
    let end: u64 = if e_str.is_empty() {
        file_len - 1
    } else {
        e_str.parse::<u64>().ok()?.min(file_len - 1)
    };
    if start <= end && start < file_len {
        Some((start, end))
    } else {
        None
    }
}

fn is_image_file(url: &str) -> bool {
    let target = url
        .split("name=")
        .nth(1)
        .and_then(|s| s.split('&').next())
        .unwrap_or_else(|| url.split('?').next().unwrap_or(url));
    let lower = target.to_ascii_lowercase();
    lower.ends_with(".gif")
        || lower.ends_with(".webp")
        || lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".avif")
        || lower.ends_with(".bmp")
}

fn guess_mime(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".mp4") || lower.ends_with(".m4v") {
        "video/mp4"
    } else if lower.ends_with(".webm") {
        "video/webm"
    } else if lower.ends_with(".mov") {
        "video/quicktime"
    } else if lower.ends_with(".ogv") {
        "video/ogg"
    } else if lower.ends_with(".mp3") {
        "audio/mpeg"
    } else if lower.ends_with(".wav") {
        "audio/wav"
    } else if lower.ends_with(".ogg") || lower.ends_with(".opus") {
        "audio/ogg"
    } else if lower.ends_with(".flac") {
        "audio/flac"
    } else if lower.ends_with(".m4a") {
        "audio/mp4"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".avif") {
        "image/avif"
    } else {
        "application/octet-stream"
    }
}

impl Default for MediaPlayer {
    fn default() -> Self {
        Self::new()
    }
}
