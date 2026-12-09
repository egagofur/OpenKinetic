//! Local server for the OBS Browser Source (Requirement 12): serves the page and streams events over a
//! WebSocket. Bound to 127.0.0.1 only.

pub mod assets;
pub mod ws;

use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::Arc;
use std::thread::JoinHandle;

use axum::extract::{Path, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;

use crate::error::AppError;
use crate::events::hub::EventHub;
use assets::{AssetSource, OBS_PAGE};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ServerError {
    #[error("port {port} is already in use")]
    PortInUse { port: u16 },
    #[error("server failed: {0}")]
    Io(String),
}

impl From<ServerError> for AppError {
    fn from(e: ServerError) -> Self {
        match e {
            ServerError::PortInUse { port } => AppError::PortInUse { port },
            ServerError::Io(d) => AppError::OverlayFailed { detail: d },
        }
    }
}

#[derive(Clone)]
struct AppState {
    hub: Arc<EventHub>,
    assets: Arc<dyn AssetSource>,
    port: u16,
    inlet: Arc<crate::webspeech::SpeechInlet>,
}

pub struct LocalServer {
    addr: SocketAddr,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

/// D11: only the loopback names on our own port. A page on another site can open `ws://127.0.0.1`, and
/// DNS rebinding can point a hostile name at it, so both `Origin` and `Host` are checked.
fn host_allowed(host: &str, port: u16) -> bool {
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

fn origin_allowed(origin: &str, port: u16) -> bool {
    origin == format!("http://127.0.0.1:{port}") || origin == format!("http://localhost:{port}")
}

fn check_headers(h: &HeaderMap, port: u16) -> Result<(), Response> {
    let deny = |why: &'static str| Err((StatusCode::FORBIDDEN, why).into_response());
    match h.get(header::HOST).and_then(|v| v.to_str().ok()) {
        Some(host) if host_allowed(host, port) => {}
        _ => return deny("host not allowed"),
    }
    // Non-browser clients send no Origin and cannot be driven by a web page; browsers always send one.
    if let Some(origin) = h.get(header::ORIGIN) {
        if !origin.to_str().is_ok_and(|o| origin_allowed(o, port)) {
            return deny("origin not allowed");
        }
    }
    Ok(())
}

fn file(state: &AppState, path: &str) -> Response {
    match state.assets.get(path) {
        Some((bytes, ct)) => ([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, "no-store")], bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn index(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(r) = check_headers(&headers, s.port) {
        return r;
    }
    file(&s, OBS_PAGE)
}

async fn static_file(State(s): State<AppState>, headers: HeaderMap, Path(path): Path<String>) -> Response {
    if let Err(r) = check_headers(&headers, s.port) {
        return r;
    }
    if path.contains("..") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    file(&s, &path)
}

/// The Chrome page posts recognition results here. Needs the session token from the page URL, and, because it
/// writes captions, a browser `Origin` from our own page: a local process without one cannot inject text.
async fn speech_route(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
    upgrade: WebSocketUpgrade,
) -> Response {
    if let Err(r) = check_headers(&headers, s.port) {
        return r;
    }
    if headers.get(header::ORIGIN).is_none() {
        return (StatusCode::FORBIDDEN, "origin required").into_response();
    }
    let Some(conn) = q.get("token").and_then(|t| s.inlet.connect(t)) else {
        return (StatusCode::FORBIDDEN, "unknown session").into_response();
    };
    let inlet = s.inlet.clone();
    upgrade.on_upgrade(move |socket| ws::serve_speech(socket, inlet, conn))
}

async fn ws_route(State(s): State<AppState>, headers: HeaderMap, upgrade: WebSocketUpgrade) -> Response {
    if let Err(r) = check_headers(&headers, s.port) {
        return r;
    }
    let hub = s.hub.clone();
    upgrade.on_upgrade(move |socket| ws::serve_client(socket, hub))
}

impl LocalServer {
    /// Binds `127.0.0.1:port` (0 picks a free port) and starts serving. Fails with `PortInUse` before any
    /// thread is started, so a session that cannot get its port never begins (Requirement 12.6).
    pub fn start(port: u16, hub: Arc<EventHub>, assets: Arc<dyn AssetSource>) -> Result<Self, ServerError> {
        Self::start_with_inlet(port, hub, assets, crate::webspeech::SpeechInlet::new())
    }

    /// Like `start`, and also accepts Web Speech results for the session attached to `inlet`.
    pub fn start_with_inlet(port: u16, hub: Arc<EventHub>, assets: Arc<dyn AssetSource>, inlet: Arc<crate::webspeech::SpeechInlet>) -> Result<Self, ServerError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| match e.kind() {
            std::io::ErrorKind::AddrInUse => ServerError::PortInUse { port },
            _ => ServerError::Io(e.to_string()),
        })?;
        listener.set_nonblocking(true).map_err(|e| ServerError::Io(e.to_string()))?;
        let addr = listener.local_addr().map_err(|e| ServerError::Io(e.to_string()))?;
        let state = AppState { hub, assets, port: addr.port(), inlet };
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();

        let thread = std::thread::Builder::new()
            .name("openkinetic-server".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("tokio runtime");
                rt.block_on(async move {
                    let app = Router::new()
                        .route("/", get(index))
                        .route("/ws", get(ws_route))
                        .route("/ws/speech", get(speech_route))
                        .route("/{*path}", get(static_file))
                        .with_state(state);
                    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
                    let _ = axum::serve(listener, app).with_graceful_shutdown(async move { let _ = rx.await; }).await;
                });
                // Open WebSocket tasks are dropped with the runtime, which closes their sockets.
                rt.shutdown_timeout(std::time::Duration::from_millis(500));
            })
            .map_err(|e| ServerError::Io(e.to_string()))?;
        Ok(Self { addr, shutdown: Some(tx), thread: Some(thread) })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Starts the real server on the configured port for each session.
pub struct RealServerStarter {
    pub port: u16,
    pub assets: Arc<dyn AssetSource>,
    pub inlet: Arc<crate::webspeech::SpeechInlet>,
}

impl crate::session::ServerGuard for LocalServer {
    fn addr(&self) -> Option<SocketAddr> {
        Some(self.addr)
    }
}

impl crate::session::ServerStarter for RealServerStarter {
    fn start(&self, hub: Arc<EventHub>) -> Result<Box<dyn crate::session::ServerGuard>, AppError> {
        Ok(Box::new(LocalServer::start_with_inlet(self.port, hub, self.assets.clone(), self.inlet.clone())?))
    }
}
