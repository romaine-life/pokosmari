//! The game's page, its files, and the errors the game reports.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use pokemon_generator::go_json;

/// The game's files by their path under web/static: index.html, src/, data/, style.css,
/// favicon.svg.
pub type Files = HashMap<&'static str, &'static [u8]>;

/// What the server needs from its environment.
pub struct Config {
    pub files: Files,
    /// The site's origin, for share-card links.
    pub public_url: String,
    /// The release this build is.
    pub version: String,
    /// The service's log: stdout, which the cluster keeps.
    pub log: Log,
}

/// Where the service's lines go.
pub type Log = Arc<dyn Fn(logline::Level, &str, &[(&str, &dyn std::fmt::Display)]) + Send + Sync>;

/// A log on stdout, one line each, in the house's format.
pub fn stdout_log() -> Log {
    Arc::new(|level, msg, fields| {
        use std::io::Write;
        let line = logline::format(
            chrono::Local::now().fixed_offset(),
            std::process::id(),
            level,
            msg,
            fields,
        ) + "\n";
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(line.as_bytes());
        let _ = out.flush();
    })
}

/// A log that keeps nothing.
pub fn no_log() -> Log {
    Arc::new(|_, _, _| {})
}

struct Server {
    c: Config,
    page: String,
}

type Shared = State<Arc<Server>>;

/// The site's handler. The game's files are served under /v/<version>/, so each release is a
/// new address: browsers keep them for a year and never mix two releases' scripts. The page
/// itself is revalidated on each load, so a release shows at once.
pub fn router(c: Config) -> Result<Router, String> {
    let index = c
        .files
        .get("index.html")
        .ok_or("index.html isn't among the game's files")?;
    let index = std::str::from_utf8(index).map_err(|e| format!("index.html: {e}"))?;
    let rendered = index
        .replace("{{.Base}}", &escape_html(&format!("/v/{}/", c.version)))
        .replace("{{.PublicURL}}", &escape_html(&c.public_url))
        .replace("{{.Version}}", &escape_html(&c.version));
    let s = Arc::new(Server { c, page: rendered });
    Ok(Router::new()
        .route("/healthz", get(health))
        .route("/", get(page))
        .route("/api/errors", post(client_error))
        .route("/v/{version}/{*file}", get(file))
        .fallback(not_found)
        .layer(middleware::from_fn_with_state(s.clone(), logged))
        .with_state(s))
}

async fn health(State(s): Shared) -> Response {
    #[derive(serde::Serialize)]
    struct Health<'a> {
        status: &'a str,
        version: &'a str,
    }
    let body = go_json(&Health {
        status: "ok",
        version: &s.c.version,
    }) + "\n";
    with_type(body.into_response(), "application/json")
}

async fn page(State(s): Shared) -> Response {
    let mut res = with_type(s.page.clone().into_response(), "text/html; charset=utf-8");
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    res
}

/// Serves /v/<version>/<file>. Another release's address is a 404, not this release's file
/// under the old name, so an old page never runs new scripts.
async fn file(State(s): Shared, Path((version, name)): Path<(String, String)>) -> Response {
    if version != s.c.version || name == "index.html" || name.is_empty() || name.ends_with('/') {
        return not_found().await;
    }
    let Some(body) = s.c.files.get(name.as_str()) else {
        return not_found().await;
    };
    let mut res = with_type(Body::from(*body).into_response(), content_type(&name));
    let cache = if s.c.version == "dev" {
        "no-cache"
    } else {
        "public, max-age=31536000, immutable"
    };
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    res
}

/// A file's type by its extension, as the Go server's file server named them.
fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map_or("", |(_, ext)| ext) {
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "html" => "text/html; charset=utf-8",
        "png" => "image/png",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// How much of a report is read.
const REPORT_LIMIT: usize = 8 << 10;

/// Logs a script error the game reports, so a crash in someone's browser is in the server's
/// log rather than only on their screen. The body is the game's JSON report, kept to 8 KB;
/// each of its fields is a field of the line.
async fn client_error(State(s): Shared, req: Request) -> Response {
    let body = axum::body::to_bytes(req.into_body(), REPORT_LIMIT)
        .await
        .unwrap_or_default();
    let Ok(report) =
        serde_json::from_slice::<Option<serde_json::Map<String, serde_json::Value>>>(&body)
    else {
        return text(StatusCode::BAD_REQUEST, "the report must be JSON");
    };
    let fields = report_fields(&report.unwrap_or_default());
    let refs: Vec<(&str, &dyn std::fmt::Display)> = fields
        .iter()
        .map(|(k, v)| (k.as_str(), v as &dyn std::fmt::Display))
        .collect();
    (s.c.log)(logline::Level::Error, "client error", &refs);
    StatusCode::NO_CONTENT.into_response()
}

/// A report as a line's key, value pairs, in key order. A key is made a log key (lower case,
/// [a-z0-9_.-], starting with a letter); a value that isn't a string or number is written as
/// its JSON.
fn report_fields(report: &serde_json::Map<String, serde_json::Value>) -> Vec<(String, String)> {
    let mut keys: Vec<&String> = report.keys().collect();
    keys.sort();
    keys.into_iter()
        .map(|k| {
            let value = match &report[k] {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Number(n) => n.to_string(),
                v => go_json(v),
            };
            (log_key(k), value)
        })
        .collect()
}

/// k as a log line's key.
fn log_key(k: &str) -> String {
    let b: String = k
        .to_lowercase()
        .bytes()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'.' || c == b'-' {
                c as char
            } else {
                '_'
            }
        })
        .collect();
    if b.starts_with(|c: char| c.is_ascii_lowercase()) {
        b
    } else {
        format!("x_{b}")
    }
}

async fn not_found() -> Response {
    text(StatusCode::NOT_FOUND, "404 page not found")
}

fn with_type(mut res: Response, ctype: &'static str) -> Response {
    res.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(ctype));
    res
}

fn text(status: StatusCode, msg: &str) -> Response {
    let mut res = with_type(
        (status, format!("{msg}\n")).into_response(),
        "text/plain; charset=utf-8",
    );
    res.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    res
}

/// Writes one line per request, except health checks.
async fn logged(State(s): Shared, req: Request, next: Next) -> Response {
    let start = Instant::now();
    let method = req.method().to_string();
    let path = req.uri().path().to_string();
    let res = next.run(req).await;
    if path != "/healthz" {
        let status = res.status().as_u16();
        let ms = start.elapsed().as_millis();
        (s.c.log)(
            logline::Level::Info,
            "request",
            &[
                ("method", &method),
                ("path", &path),
                ("status", &status),
                ("ms", &ms),
            ],
        );
    }
    res
}

/// Text for an HTML attribute or element, escaped as the page's template always escaped it.
fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\0' => out.push('\u{fffd}'),
            '"' => out.push_str("&#34;"),
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&#39;"),
            '+' => out.push_str("&#43;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// One request through the router, without a network: its status, headers and body.
pub async fn send(
    r: &Router,
    method: &str,
    path: &str,
    body: &str,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    use tower::ServiceExt;
    let req = axum::http::Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = r.clone().oneshot(req).await.unwrap();
    let (parts, body) = res.into_parts();
    let bytes = axum::body::to_bytes(body, usize::MAX)
        .await
        .unwrap_or_default();
    (parts.status, parts.headers, bytes.to_vec())
}

#[cfg(test)]
mod tests;
