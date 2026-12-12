use super::*;
use axum::{
    extract::{DefaultBodyLimit, Query, State as Shared},
    http::{header, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Form, Json, Router,
};
use serde::Deserialize;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

// Lock only one game while parsing, seeking or reading files.
type Slot = Arc<Mutex<Option<Replay>>>;
#[derive(Clone, Default)]
struct Sessions(Arc<Mutex<BTreeMap<String, Slot>>>);
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct Request {
    game_id: String,
    restart: bool,
    log_text: String,
    html: String,
    format: String,
    index: usize,
    info: Value,
}
enum Operation {
    Start,
    ImportText,
    ImportHtml,
    ImportForm,
    Next,
    Jump,
    State,
    Snapshot,
    Provide,
}
fn path(id: &str) -> Result<PathBuf, String> {
    if id.is_empty()
        || matches!(id, "." | "..")
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err("invalid gameId".into());
    }
    let dir = std::env::var_os("SCRIPTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("scripts"));
    Ok(dir.join(format!("game_{id}.txt")))
}
fn write_log(path: &std::path::Path, text: &str) -> Result<(), String> {
    let temp = path.with_extension("txt.tmp");
    fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| fs::write(&temp, text))
        .and_then(|_| fs::rename(temp, path))
        .map_err(|e| e.to_string())
}
fn handle(store: Sessions, op: Operation, r: Request) -> Result<Response, String> {
    use Operation::*;
    let id = &r.game_id;
    let file = path(id)?;
    let entry = {
        let mut map = store.0.lock().map_err(|_| "replay sessions unavailable")?;
        if !map.contains_key(id) && !matches!(op, Start | ImportText | ImportHtml | ImportForm) {
            return Ok((StatusCode::NOT_FOUND, "session not found").into_response());
        }
        map.entry(id.clone()).or_default().clone()
    };
    let result = with_session(&entry, op, &r, &file);
    if result.is_err() {
        if let Ok(mut map) = store.0.lock() {
            if Arc::strong_count(&entry) == 2 && entry.lock().is_ok_and(|s| s.is_none()) {
                map.remove(id);
            }
        }
    }
    result
}
fn with_session(
    entry: &Slot,
    op: Operation,
    r: &Request,
    file: &std::path::Path,
) -> Result<Response, String> {
    use Operation::*;
    let id = &r.game_id;
    let mut session = entry.lock().map_err(|_| "replay unavailable")?;
    if matches!(op, ImportText | ImportHtml | ImportForm) {
        let text = if matches!(op, ImportText) {
            r.log_text.clone()
        } else {
            html_text(&r.html)?
        };
        let replay = Replay::new(id, Log::parse(&text, &r.format)?)?;
        write_log(file, &text)?;
        *session = Some(replay);
        if matches!(op, ImportForm) {
            return Ok(Redirect::to(&format!("https://kezilu.com/tm/replay/{id}")).into_response());
        }
        return Ok(Json(json!({"status":"ok"})).into_response());
    }
    if matches!(op, Start) && session.is_none() {
        let (text, fetched) = match fs::read_to_string(file) {
            Ok(text) => (text, false),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (fetch_bga(id, default_profile().as_deref())?, true)
            }
            Err(e) => return Err(e.to_string()),
        };
        let mut log = Log::parse(&text, "auto")?;
        if let Ok(yaml) = fs::read_to_string(file.with_file_name(format!("game_{id}_config.yaml")))
        {
            log.provide(&serde_yaml::from_str(&yaml).map_err(|e| e.to_string())?);
        }
        let replay = Replay::new(id, log)?;
        if fetched {
            write_log(file, &text)?
        }
        *session = Some(replay)
    }
    let Some(replay) = session.as_mut() else {
        return Ok((StatusCode::NOT_FOUND, "session not found").into_response());
    };
    match op {
        Start => {
            if r.restart {
                replay.seek(0).map_err(|e| e.to_string())?
            }
            Ok(Json(replay.metadata()).into_response())
        }
        State => Ok(Json(&replay.state).into_response()),
        Next | Jump => {
            let index = if matches!(op, Next) {
                replay.index + 1
            } else {
                r.index
            };
            match replay.seek(index) {
                Ok(()) => Ok(Json(&replay.state).into_response()),
                Err(err) => Ok((
                    if err["type"].is_string() {
                        StatusCode::CONFLICT
                    } else {
                        StatusCode::BAD_REQUEST
                    },
                    Json(err),
                )
                    .into_response()),
            }
        }
        Snapshot => {
            let text = snapshot::generate(&replay.state)?;
            let name = format!(
                "attachment; filename=\"snapshot_{id}_{}.yaml\"",
                replay.index
            );
            Ok(([(header::CONTENT_DISPOSITION, name)], text).into_response())
        }
        Provide => {
            replay.provide(&r.info)?;
            Ok(Json(json!({"status":"ok"})).into_response())
        }
        _ => unreachable!(),
    }
}
async fn run(store: Sessions, op: Operation, r: Request) -> Response {
    match tokio::task::spawn_blocking(move || handle(store, op, r)).await {
        Ok(Ok(response)) => response,
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({"error":e}))).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "replay failed").into_response(),
    }
}
pub fn router() -> Router {
    use Operation::*;
    let routes = Router::new()
        .route("/start", post(|Shared(s), Json(r)| run(s, Start, r)))
        .route("/import", post(|Shared(s), Json(r)| run(s, ImportHtml, r)))
        .route(
            "/import_form",
            post(|Shared(s), Form(r)| run(s, ImportForm, r)),
        )
        .route(
            "/import_text",
            post(|Shared(s), Json(r)| run(s, ImportText, r)),
        )
        .route(
            "/provide_info",
            post(|Shared(s), Json(r)| run(s, Provide, r)),
        )
        .route("/next", post(|Shared(s), Json(r)| run(s, Next, r)))
        .route("/jump", post(|Shared(s), Json(r)| run(s, Jump, r)))
        .route("/state", get(|Shared(s), Query(r)| run(s, State, r)))
        .route("/snapshot", get(|Shared(s), Query(r)| run(s, Snapshot, r)))
        .layer(DefaultBodyLimit::max(10 * 1024 * 1024))
        .with_state(Sessions::default());
    Router::new().nest("/api/replay", routes)
}
