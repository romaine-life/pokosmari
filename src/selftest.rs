//! `--self-test`: the built image serves its own files and each route the game loads answers
//! as the game expects (the web-app suite's image check).

use crate::server::{self, Config};

pub async fn run(version: &str) -> Result<(), String> {
    let r = server::router(Config {
        files: crate::web::files(),
        public_url: "https://example.test".to_string(),
        version: version.to_string(),
        log: server::no_log(),
    })?;

    let base = format!("/v/{version}/");
    let checks = [
        (
            "/healthz".to_string(),
            "application/json",
            r#""status":"ok""#.to_string(),
        ),
        ("/".to_string(), "text/html", format!("{base}src/main.js")),
        (
            format!("{base}src/main.js"),
            "text/javascript",
            "titleScreen".to_string(),
        ),
        (
            format!("{base}src/world/overworld.js"),
            "text/javascript",
            "class Overworld".to_string(),
        ),
        (
            format!("{base}src/data/maps/fernhollow-home.js"),
            "text/javascript",
            "fernhollow-home".to_string(),
        ),
        (
            format!("{base}data/species.json"),
            "application/json",
            r#""sproufawn""#.to_string(),
        ),
        (
            format!("{base}style.css"),
            "text/css",
            "#screen".to_string(),
        ),
        (
            format!("{base}favicon.svg"),
            "image/svg+xml",
            "<svg".to_string(),
        ),
    ];
    for (path, ctype, contains) in checks {
        let (status, headers, body) = server::send(&r, "GET", &path, "").await;
        if status != 200 {
            return Err(format!("GET {path}: status {}", status.as_u16()));
        }
        let ct = headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !ct.starts_with(ctype) {
            return Err(format!("GET {path}: content type {ct:?}, want {ctype}"));
        }
        if !String::from_utf8_lossy(&body).contains(&contains) {
            return Err(format!("GET {path}: body lacks {contains:?}"));
        }
    }
    let (status, _, _) = server::send(
        &r,
        "POST",
        "/api/errors",
        r#"{"where":"self-test","message":"ok"}"#,
    )
    .await;
    if status != 204 {
        return Err(format!("POST /api/errors: status {}", status.as_u16()));
    }
    Ok(())
}
