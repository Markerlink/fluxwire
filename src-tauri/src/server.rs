use crate::models::{FluxEvent, OverlayTheme};
use axum::{
    extract::{ws::{Message, WebSocket, WebSocketUpgrade}, State},
    response::{Html, IntoResponse},
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};

pub struct ServerState {
    pub tx: broadcast::Sender<FluxEvent>,
    pub theme: Arc<RwLock<OverlayTheme>>,
}

pub async fn start_obs_server(tx: broadcast::Sender<FluxEvent>, theme: Arc<RwLock<OverlayTheme>>, port: u16) {
    let state = Arc::new(ServerState { tx, theme });
    let app = Router::new()
        .route("/overlay", get(overlay_page))
        .route("/chat", axum::routing::get(flux_chat_overlay_handler))
        .route("/alerts", axum::routing::get(flux_alerts_overlay_handler))
        .route("/ws", get(ws_handler))
        .with_state(state);

    let bind_addr = format!("127.0.0.1:{}", port);
    println!("[FluxWire] OBS Overlay запущен: http://{}/overlay", bind_addr);

    if let Ok(listener) = tokio::net::TcpListener::bind(&bind_addr).await {
        let _ = axum::serve(listener, app).await;
    }
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<Arc<ServerState>>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: Arc<ServerState>) {
    let (mut sender, mut _receiver) = socket.split();
    let mut rx = state.tx.subscribe();
    {
        let current_theme = state.theme.read().await.clone();
        if let Ok(init_json) = serde_json::to_string(&FluxEvent::Theme(current_theme)) {
            let _ = sender.send(Message::Text(init_json)).await;
        }
    }
    while let Ok(event) = rx.recv().await {
        if let Ok(json_text) = serde_json::to_string(&event) {
            if sender.send(Message::Text(json_text)).await.is_err() {
                break;
            }
        }
    }
}

async fn overlay_page() -> Html<&'static str> {
    Html(include_str!("overlay_default.html"))
}

// === FLUX_SPLIT_OVERLAYS_START ===
async fn flux_chat_overlay_handler() -> axum::response::Html<&'static str> {
    axum::response::Html(FLUX_CHAT_OVERLAY_HTML)
}

async fn flux_alerts_overlay_handler() -> axum::response::Html<&'static str> {
    axum::response::Html(FLUX_ALERTS_OVERLAY_HTML)
}

const FLUX_CHAT_OVERLAY_HTML: &str = r####"<!DOCTYPE html>
<html lang="ru">
<head>
  <meta charset="UTF-8">
  <title>FluxWire — Чат OBS</title>
  <style>
    :root {
      --font-family: 'Inter', 'Segoe UI', sans-serif;
      --font-size: 16px;
      --card-rgba: rgba(15, 17, 23, 0.88);
      --text-color: #f1f5f9;
      --accent-color: #38bdf8;
      --border-radius: 10px;
    }
    * { box-sizing: border-box; }
    html, body {
      margin: 0; padding: 0; width: 100%; height: 100%;
      overflow: hidden; background: transparent;
      font-family: var(--font-family);
      font-size: var(--font-size);
      color: var(--text-color);
    }
    #status-pill {
      position: fixed; top: 10px; left: 10px; z-index: 100;
      padding: 5px 11px; border-radius: 8px;
      background: rgba(11, 13, 19, 0.9);
      border: 1px solid #38bdf8; color: #f8fafc;
      font-size: 12px; font-weight: 700;
      transition: opacity 0.4s ease;
    }
    #chat {
      display: flex; flex-direction: column; justify-content: flex-end;
      height: 100vh; padding: 14px; gap: 8px; overflow: hidden;
    }
    .msg {
      background: var(--card-rgba);
      color: var(--text-color);
      padding: 10px 14px;
      border-radius: var(--border-radius);
      border-left: 3px solid var(--accent-color);
      box-shadow: 0 4px 16px rgba(0, 0, 0, 0.35);
      line-height: 1.4;
      word-break: break-word;
      animation: fadeUp 0.22s ease-out;
    }
    .msg.points {
      border-left-color: #a855f7;
      background: rgba(46, 16, 101, 0.88);
    }
    .meta { display: inline-flex; align-items: center; gap: 6px; margin-right: 6px; }
    .plat {
      font-size: 0.7em; font-weight: 800; text-transform: uppercase;
      padding: 2px 6px; border-radius: 4px;
      background: rgba(56, 189, 248, 0.22); color: #7dd3fc;
    }
    .author { font-weight: 800; color: var(--accent-color); }
    .text { opacity: 0.96; }
    .emote { height: 1.55em; vertical-align: middle; margin: 0 2px; }
    @keyframes fadeUp {
      from { opacity: 0; transform: translateY(10px); }
      to { opacity: 1; transform: translateY(0); }
    }
  </style>
</head>
<body>
  <div id="status-pill">⚡ OBS Чат: подключение...</div>
  <div id="chat"></div>
  <script>
    const WS_PATH = "/ws";
    const chatEl = document.getElementById("chat");
    const statusEl = document.getElementById("status-pill");
    let statusTimer = null;

    function showStatus(text, color, hideMs) {
      if (statusTimer) clearTimeout(statusTimer);
      statusEl.textContent = text;
      statusEl.style.borderColor = color;
      statusEl.style.opacity = "1";
      if (hideMs > 0) {
        statusTimer = setTimeout(() => { statusEl.style.opacity = "0"; }, hideMs);
      }
    }

    function hexToRgba(hex, alpha) {
      if (!hex || typeof hex !== "string") return `rgba(15, 17, 23, ${alpha})`;
      const clean = hex.replace("#", "").trim();
      if (clean.length === 6) {
        const r = parseInt(clean.slice(0, 2), 16);
        const g = parseInt(clean.slice(2, 4), 16);
        const b = parseInt(clean.slice(4, 6), 16);
        if (!Number.isNaN(r)) return `rgba(${r}, ${g}, ${b}, ${alpha})`;
      }
      return hex;
    }

    function applyTheme(t) {
      if (!t || typeof t !== "object") return;
      const root = document.documentElement.style;
      if (t.font_family) root.setProperty("--font-family", t.font_family);
      if (t.font_size) root.setProperty("--font-size", t.font_size + "px");
      if (t.text_color) root.setProperty("--text-color", t.text_color);
      if (t.accent_color) root.setProperty("--accent-color", t.accent_color);
      if (typeof t.border_radius === "number") root.setProperty("--border-radius", t.border_radius + "px");
      const op = typeof t.bg_opacity === "number" ? t.bg_opacity : 0.88;
      if (t.card_bg) root.setProperty("--card-rgba", hexToRgba(t.card_bg, op));
    }

    function unwrapEvent(raw) {
      if (!raw || typeof raw !== "object") return { kind: "", data: null };
      if (raw.event_type) return { kind: String(raw.event_type), data: raw.payload || raw.data || raw };
      if (raw.type) return { kind: String(raw.type), data: raw.payload || raw.data || raw };
      const keys = Object.keys(raw);
      if (keys.length === 1) return { kind: keys[0], data: raw[keys[0]] };
      return { kind: "", data: raw };
    }

    function trimChat() {
      while (chatEl.children.length > 40) {
        chatEl.removeChild(chatEl.firstChild);
      }
    }

    function renderChat(msg) {
      if (!msg) return;
      const row = document.createElement("div");
      row.className = "msg";

      const meta = document.createElement("span");
      meta.className = "meta";

      const plat = document.createElement("span");
      plat.className = "plat";
      plat.textContent = msg.platform || "chat";
      meta.appendChild(plat);

      const author = document.createElement("span");
      author.className = "author";
      author.textContent = (msg.author && (msg.author.display_name || msg.author.username)) || msg.username || "Зритель";
      if (msg.author && msg.author.color) author.style.color = msg.author.color;
      meta.appendChild(author);

      row.appendChild(meta);

      const textSpan = document.createElement("span");
      textSpan.className = "text";
      if (Array.isArray(msg.parts) && msg.parts.length > 0) {
        msg.parts.forEach((p) => {
          if (p.url || p.emote_url) {
            const img = document.createElement("img");
            img.className = "emote";
            img.src = p.url || p.emote_url;
            img.alt = p.text || "";
            textSpan.appendChild(img);
          } else {
            textSpan.appendChild(document.createTextNode(p.text || ""));
          }
        });
      } else {
        textSpan.textContent = msg.text || msg.message || "";
      }

      row.appendChild(textSpan);
      chatEl.appendChild(row);
      trimChat();
    }

    function renderPoints(cp) {
      if (!cp) return;
      const row = document.createElement("div");
      row.className = "msg points";
      row.textContent = `✨ ${cp.username || "Зритель"} → ${cp.reward_title || "Награда"} (${cp.cost || 0})${cp.user_input ? ": " + cp.user_input : ""}`;
      chatEl.appendChild(row);
      trimChat();
    }

    function connect() {
      const host = location.host || "127.0.0.1:9450";
      const ws = new WebSocket(`ws://${host}${WS_PATH}`);
      ws.onopen = () => showStatus("⚡ OBS Чат подключён", "#22c55e", 4000);
      ws.onclose = () => {
        showStatus("⚠ OBS Чат: переподключение...", "#f59e0b", 0);
        setTimeout(connect, 2000);
      };
      ws.onmessage = (ev) => {
        try {
          const parsed = JSON.parse(ev.data);
          const { kind, data } = unwrapEvent(parsed);
          const k = kind.toLowerCase();
          if (k === "chat") renderChat(data);
          else if (k === "channelpoints" || k === "channel_points") renderPoints(data);
          else if (k.includes("theme")) applyTheme(data);
        } catch (e) {
          console.error("[FluxWire Chat]", e);
        }
      };
    }
    connect();
  </script>
</body>
</html>
"####;

const FLUX_ALERTS_OVERLAY_HTML: &str = r####"<!DOCTYPE html>
<html lang="ru">
<head>
  <meta charset="UTF-8">
  <title>FluxWire — Алерты OBS</title>
  <style>
    * { box-sizing: border-box; }
    html, body {
      margin: 0; padding: 0; width: 100%; height: 100%;
      overflow: hidden; background: transparent;
      font-family: 'Inter', 'Segoe UI', sans-serif;
      color: #f8fafc;
    }
    #status-pill {
      position: fixed; top: 10px; left: 10px; z-index: 100;
      padding: 5px 11px; border-radius: 8px;
      background: rgba(11, 13, 19, 0.9);
      border: 1px solid #f59e0b; color: #f8fafc;
      font-size: 12px; font-weight: 700;
      transition: opacity 0.4s ease;
    }
    #stage {
      position: fixed; inset: 0;
      display: flex; align-items: center; justify-content: center;
      flex-direction: column; padding: 24px;
      pointer-events: none;
    }
    .alert-wrap {
      display: flex; flex-direction: column; align-items: center;
      max-width: 90vw; max-height: 90vh;
      animation: popIn 0.3s cubic-bezier(0.16, 1, 0.3, 1);
    }
    .alert-media {
      max-width: 82vw; max-height: 62vh;
      object-fit: contain;
      border-radius: 14px;
      box-shadow: 0 16px 42px rgba(0, 0, 0, 0.72);
      background: rgba(0, 0, 0, 0.25);
    }
    .alert-card {
      margin-top: 14px;
      min-width: 300px; max-width: 78vw;
      padding: 14px 24px;
      border-radius: 14px;
      background: rgba(11, 13, 19, 0.92);
      box-shadow: 0 14px 36px rgba(0, 0, 0, 0.65);
      text-align: center;
    }
    .alert-badge {
      display: inline-block;
      font-size: 13px; font-weight: 800; letter-spacing: 0.03em;
      padding: 3px 10px; border-radius: 999px;
      background: rgba(245, 158, 11, 0.2);
      color: #fde68a; margin-bottom: 8px;
    }
    .alert-title {
      font-size: 26px; font-weight: 900; line-height: 1.2;
      word-break: break-word;
    }
    .alert-msg {
      margin-top: 8px; font-size: 19px; line-height: 1.35;
      color: #f1f5f9; word-break: break-word;
    }
    @keyframes popIn {
      from { opacity: 0; transform: scale(0.92) translateY(14px); }
      to { opacity: 1; transform: scale(1) translateY(0); }
    }
  </style>
</head>
<body>
  <div id="status-pill">⚡ OBS Алерты: подключение...</div>
  <div id="stage"></div>
  <script>
    const WS_PATH = "/ws";
    const stageEl = document.getElementById("stage");
    const statusEl = document.getElementById("status-pill");
    const queue = [];
    let busy = false;
    let statusTimer = null;

    function showStatus(text, color, hideMs) {
      if (statusTimer) clearTimeout(statusTimer);
      statusEl.textContent = text;
      statusEl.style.borderColor = color;
      statusEl.style.opacity = "1";
      if (hideMs > 0) {
        statusTimer = setTimeout(() => { statusEl.style.opacity = "0"; }, hideMs);
      }
    }

    function isImageUrl(url) {
      if (!url) return false;
      return /\.(gif|webp|png|jpe?g|avif|bmp)(\?|&|$)/i.test(url);
    }

    function unwrapEvent(raw) {
      if (!raw || typeof raw !== "object") return { kind: "", data: null };
      if (raw.event_type) return { kind: String(raw.event_type), data: raw.payload || raw.data || raw };
      if (raw.type) return { kind: String(raw.type), data: raw.payload || raw.data || raw };
      const keys = Object.keys(raw);
      if (keys.length === 1) return { kind: keys[0], data: raw[keys[0]] };
      return { kind: "", data: raw };
    }

    function nextAlert() {
      if (busy || queue.length === 0) return;
      busy = true;
      const a = queue.shift();
      stageEl.innerHTML = "";

      const accent = a.accent_color || "#f59e0b";
      const vol = typeof a.volume === "number" ? Math.max(0, Math.min(1, a.volume)) : 0.85;
      const durMs = Math.max(2, Number(a.duration_sec) || 6) * 1000;

      const wrap = document.createElement("div");
      wrap.className = "alert-wrap";

      if (a.video_url) {
        if (isImageUrl(a.video_url)) {
          const img = document.createElement("img");
          const sep = a.video_url.includes("?") ? "&" : "?";
          img.src = a.video_url + sep + "_t=" + Date.now();
          img.className = "alert-media";
          img.style.border = "2px solid " + accent;
          wrap.appendChild(img);
        } else {
          const vid = document.createElement("video");
          vid.src = a.video_url;
          vid.className = "alert-media";
          vid.style.border = "2px solid " + accent;
          vid.autoplay = true;
          vid.playsInline = true;
          vid.muted = Boolean(a.audio_url);
          vid.volume = a.audio_url ? 0 : vol;
          wrap.appendChild(vid);
          vid.play().catch(() => {
            vid.muted = true;
            vid.play().catch(() => {});
          });
        }
      }

      if (a.audio_url) {
        const aud = document.createElement("audio");
        aud.src = a.audio_url;
        aud.autoplay = true;
        aud.volume = vol;
        wrap.appendChild(aud);
        aud.play().catch(() => {});
      }

      const card = document.createElement("div");
      card.className = "alert-card";
      card.style.border = "2px solid " + accent;

      const badgeText = [a.service, a.amount, a.currency].filter(Boolean).join(" • ");
      if (badgeText) {
        const badge = document.createElement("div");
        badge.className = "alert-badge";
        badge.textContent = badgeText;
        card.appendChild(badge);
      }

      const title = document.createElement("div");
      title.className = "alert-title";
      title.style.color = accent;
      title.textContent = a.username || "Алерт";
      card.appendChild(title);

      if (a.message) {
        const msg = document.createElement("div");
        msg.className = "alert-msg";
        msg.textContent = a.message;
        card.appendChild(msg);
      }

      wrap.appendChild(card);
      stageEl.appendChild(wrap);

      setTimeout(() => {
        stageEl.innerHTML = "";
        busy = false;
        nextAlert();
      }, durMs);
    }

    function connect() {
      const host = location.host || "127.0.0.1:9450";
      const ws = new WebSocket(`ws://${host}${WS_PATH}`);
      ws.onopen = () => showStatus("⚡ OBS Алерты подключены", "#22c55e", 4000);
      ws.onclose = () => {
        showStatus("⚠ OBS Алерты: переподключение...", "#f59e0b", 0);
        setTimeout(connect, 2000);
      };
      ws.onmessage = (ev) => {
        try {
          const parsed = JSON.parse(ev.data);
          const { kind, data } = unwrapEvent(parsed);
          if (kind.toLowerCase() === "alert" && data) {
            queue.push(data);
            nextAlert();
          }
        } catch (e) {
          console.error("[FluxWire Alerts]", e);
        }
      };
    }
    connect();
  </script>
</body>
</html>
"####;
// === FLUX_SPLIT_OVERLAYS_END ===
