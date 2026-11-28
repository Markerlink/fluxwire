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
