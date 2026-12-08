//! Monopoli Nusantara — server Rust (axum) pengganti backend Python.
//! Protokol websocket & skema DB identik dengan versi Python:
//! akun dari /var/lib/slots-web/slots.sqlite3 (scrypt), sesi mono_sessions,
//! cookie mono_session, pesan monopoly_*.
mod engine;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use engine::Game;
use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use rusqlite::Connection;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use tokio::sync::{mpsc, Mutex};

const SESSION_SECONDS: i64 = 12 * 60 * 60;

struct Client {
    id: u64,
    user: String,
    tx: mpsc::UnboundedSender<String>,
}

struct AppState {
    db_path: String,
    index_html: String,
    game: Mutex<Game>,
    clients: Mutex<Vec<Client>>,
    next_id: AtomicU64,
}

fn db_path() -> String {
    std::env::var("MONO_DB").unwrap_or_else(|_| "/var/lib/slots-web/slots.sqlite3".into())
}
fn open_db(path: &str) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS mono_sessions (
            token_hash TEXT PRIMARY KEY, username TEXT NOT NULL,
            expires_at INTEGER NOT NULL)",
    )?;
    Ok(conn)
}
fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|b| format!("{:02x}", b)).collect()
}
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
fn scrypt_hash(password: &str, salt: &[u8]) -> Vec<u8> {
    let params = scrypt::Params::new(14, 8, 1, 32).expect("params");
    let mut out = vec![0u8; 32];
    let _ = scrypt::scrypt(password.as_bytes(), salt, &params, &mut out);
    out
}
fn verify_password(password: &str, salt: &[u8], expected: &[u8]) -> bool {
    let candidate = scrypt_hash(password, salt);
    if candidate.len() != expected.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..candidate.len() {
        diff |= candidate[i] ^ expected[i];
    }
    diff == 0
}
fn make_session(db: &str, username: &str) -> String {
    let mut rng = rand::thread_rng();
    let raw_bytes: Vec<u8> = (0..32).map(|_| rng.gen()).collect();
    let raw: String = raw_bytes.iter().map(|b| format!("{:02x}", b)).collect();
    if let Ok(conn) = open_db(db) {
        let _ = conn.execute("DELETE FROM mono_sessions WHERE expires_at<=?1", [now()]);
        let _ = conn.execute(
            "INSERT INTO mono_sessions(token_hash,username,expires_at) VALUES(?1,?2,?3)",
            rusqlite::params![sha256_hex(raw.as_bytes()), username, now() + SESSION_SECONDS],
        );
    }
    raw
}
fn session_user(db: &str, headers: &HeaderMap) -> Option<String> {
    let cookie = headers.get(header::COOKIE)?.to_str().ok()?;
    let mut token = None;
    for part in cookie.split(';') {
        let part = part.trim();
        if let Some(v) = part.strip_prefix("mono_session=") {
            token = Some(v.to_string());
        }
    }
    let token = token?;
    let conn = open_db(db).ok()?;
    conn.query_row(
        "SELECT username, expires_at FROM mono_sessions WHERE token_hash=?1",
        [sha256_hex(token.as_bytes())],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
    )
    .ok()
    .filter(|(_, exp)| *exp > now())
    .map(|(user, _)| user)
}
fn set_cookie_header(token: &str) -> String {
    format!(
        "mono_session={}; Max-Age={}; HttpOnly; Secure; SameSite=Strict; Path=/",
        token, SESSION_SECONDS
    )
}
fn json_error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"error": message}))).into_response()
}
fn valid_username(name: &str) -> bool {
    (3..=16).contains(&name.len())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

async fn register(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> Response {
    let username = body
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let password = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
    if !valid_username(&username) {
        return json_error(
            StatusCode::BAD_REQUEST,
            "Username 3–16 karakter: huruf kecil, angka, atau garis bawah.",
        );
    }
    if password.len() < 6 || password.len() > 256 {
        return json_error(StatusCode::BAD_REQUEST, "Password minimal 6 karakter.");
    }
    let mut rng = rand::thread_rng();
    let salt: Vec<u8> = (0..16).map(|_| rng.gen()).collect();
    let digest = scrypt_hash(password, &salt);
    let result = (|| -> rusqlite::Result<bool> {
        let conn = open_db(&state.db_path)?;
        let exists: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM accounts WHERE username=?1 COLLATE NOCASE",
                [&username],
                |row| row.get::<_, i64>(0),
            )
            .map(|n| n > 0)?;
        if exists {
            return Ok(false);
        }
        conn.execute(
            "INSERT INTO accounts (username,password_salt,password_hash,must_change,phone,coins,xp)
             VALUES(?1,?2,?3,0,NULL,0,0)",
            rusqlite::params![username, salt, digest],
        )?;
        Ok(true)
    })();
    match result {
        Ok(true) => {
            let token = make_session(&state.db_path, &username);
            let mut resp = Json(json!({"account": {"username": username}})).into_response();
            resp.headers_mut()
                .insert(header::SET_COOKIE, set_cookie_header(&token).parse().unwrap());
            resp
        }
        Ok(false) => json_error(
            StatusCode::CONFLICT,
            "Username sudah dipakai. Coba nama lain atau masuk.",
        ),
        Err(_) => json_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Gagal membuat akun. Coba lagi.",
        ),
    }
}

async fn login(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> Response {
    let username = body
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let password = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
    let row = (|| -> Option<(String, Vec<u8>, Vec<u8>)> {
        let conn = open_db(&state.db_path).ok()?;
        conn.query_row(
            "SELECT username, password_salt, password_hash FROM accounts WHERE username=?1 COLLATE NOCASE",
            [&username],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Vec<u8>>(1)?,
                    row.get::<_, Vec<u8>>(2)?,
                ))
            },
        )
        .ok()
    })();
    match row {
        Some((canonical, salt, digest)) if verify_password(password, &salt, &digest) => {
            let token = make_session(&state.db_path, &canonical);
            let mut resp = Json(json!({"account": {"username": canonical}})).into_response();
            resp.headers_mut()
                .insert(header::SET_COOKIE, set_cookie_header(&token).parse().unwrap());
            resp
        }
        _ => json_error(StatusCode::UNAUTHORIZED, "Username atau password salah."),
    }
}

async fn logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(cookie) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie.split(';') {
            if let Some(v) = part.trim().strip_prefix("mono_session=") {
                if let Ok(conn) = open_db(&state.db_path) {
                    let _ = conn.execute(
                        "DELETE FROM mono_sessions WHERE token_hash=?1",
                        [sha256_hex(v.as_bytes())],
                    );
                }
            }
        }
    }
    let mut resp = Json(json!({"ok": true})).into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        "mono_session=; Max-Age=0; HttpOnly; Secure; SameSite=Strict; Path=/"
            .parse()
            .unwrap(),
    );
    resp
}

async fn whoami(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    match session_user(&state.db_path, &headers) {
        Some(user) => Json(json!({"account": {"username": user}})).into_response(),
        None => json_error(StatusCode::UNAUTHORIZED, "login_required"),
    }
}

async fn index(State(state): State<Arc<AppState>>) -> Html<String> {
    Html(state.index_html.clone())
}

async fn broadcast(state: &Arc<AppState>) {
    let game = state.game.lock().await;
    let clients = state.clients.lock().await;
    for client in clients.iter() {
        let view = game.view(&client.user);
        let _ = client
            .tx
            .send(json!({"type": "monopoly_state", "state": view}).to_string());
    }
}
async fn broadcast_presence(state: &Arc<AppState>) {
    let clients = state.clients.lock().await;
    let msg = json!({"type": "presence", "online": clients.len()}).to_string();
    for client in clients.iter() {
        let _ = client.tx.send(msg.clone());
    }
}

const ACTIONS: [&str; 9] = [
    "monopoly_join",
    "monopoly_leave",
    "monopoly_start",
    "monopoly_roll",
    "monopoly_buy",
    "monopoly_pass",
    "monopoly_build",
    "monopoly_end_turn",
    "monopoly_jail_pay",
];

async fn handle_socket(socket: WebSocket, state: Arc<AppState>, user: String) {
    let (mut sender, mut receiver) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let id = state.next_id.fetch_add(1, Ordering::SeqCst);
    state.clients.lock().await.push(Client { id, user: user.clone(), tx });
    broadcast_presence(&state).await;
    let mut send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sender.send(Message::Text(msg)).await.is_err() {
                break;
            }
        }
    });
    let state2 = state.clone();
    let user2 = user.clone();
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = receiver.next().await {
            let text = match msg {
                Message::Text(t) => t,
                Message::Close(_) => break,
                _ => continue,
            };
            let data: Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let kind = data.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if kind == "monopoly_sync" {
                let view = state2.game.lock().await.view(&user2);
                let clients = state2.clients.lock().await;
                if let Some(client) = clients.iter().find(|c| c.user == user2) {
                    let _ = client
                        .tx
                        .send(json!({"type": "monopoly_state", "state": view}).to_string());
                }
                continue;
            }
            if ACTIONS.contains(&kind) {
                let action = kind.strip_prefix("monopoly_").unwrap_or("");
                let error = {
                    let mut game = state2.game.lock().await;
                    let mut rng = rand::thread_rng();
                    game.action(&user2, action, &data, &mut rng)
                };
                match error {
                    Some(message) => {
                        let clients = state2.clients.lock().await;
                        if let Some(client) = clients.iter().find(|c| c.user == user2) {
                            let _ = client
                                .tx
                                .send(json!({"type": "monopoly_error", "message": message}).to_string());
                        }
                    }
                    None => broadcast(&state2).await,
                }
            }
        }
    });
    tokio::select! {
        _ = &mut send_task => { recv_task.abort(); }
        _ = &mut recv_task => { send_task.abort(); }
    }
    let mut clients = state.clients.lock().await;
    clients.retain(|c| c.id != id);
    drop(clients);
    broadcast_presence(&state).await;
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response {
    match session_user(&state.db_path, &headers) {
        Some(user) => ws.on_upgrade(move |socket| handle_socket(socket, state, user)),
        None => json_error(StatusCode::UNAUTHORIZED, "login_required"),
    }
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8770);
    let index_html = std::fs::read_to_string("index.html")
        .or_else(|_| std::fs::read_to_string("/home/ubuntu/projects/monopoli-web/index.html"))
        .expect("index.html tidak ditemukan");
    let state = Arc::new(AppState {
        db_path: db_path(),
        index_html,
        game: Mutex::new(Game::new("")),
        clients: Mutex::new(Vec::new()),
        next_id: AtomicU64::new(1),
    });
    let _ = open_db(&state.db_path);
    let app = Router::new()
        .route("/", get(index))
        .route("/ws", get(ws_handler))
        .route("/api/register", post(register))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/me", get(whoami))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .expect("bind gagal");
    println!("Monopoli Nusantara (Rust) listening on 127.0.0.1:{}", port);
    axum::serve(listener, app).await.expect("server error");
}
