use std::sync::Mutex;

use super::*;

fn new_test(version: &str) -> (Router, Arc<Mutex<Vec<String>>>) {
    let files: Files = HashMap::from([
        (
            "index.html",
            br#"<html data-base="{{.Base}}"><script src="{{.Base}}src/main.js"></script></html>"#
                .as_slice(),
        ),
        ("src/main.js", b"export const x = 1;".as_slice()),
    ]);
    let lines = Arc::new(Mutex::new(Vec::new()));
    let kept = lines.clone();
    let log: Log = Arc::new(move |level, msg, fields| {
        kept.lock().unwrap().push(logline::format(
            chrono::Local::now().fixed_offset(),
            std::process::id(),
            level,
            msg,
            fields,
        ));
    });
    let r = router(Config {
        files,
        public_url: "https://example.test".to_string(),
        version: version.to_string(),
        log,
    })
    .unwrap();
    (r, lines)
}

fn header<'a>(h: &'a axum::http::HeaderMap, name: &str) -> &'a str {
    h.get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
}

/// Every line the server wrote, each read back as the standard line.
fn parsed(lines: &Mutex<Vec<String>>) -> Vec<logline::Entry> {
    lines
        .lock()
        .unwrap()
        .iter()
        .map(|l| logline::parse(l).unwrap_or_else(|e| panic!("not the standard line ({e}): {l:?}")))
        .collect()
}

fn field<'a>(e: &'a logline::Entry, key: &str) -> &'a str {
    e.fields
        .iter()
        .find(|(k, _)| k == key)
        .map_or("", |(_, v)| v.as_str())
}

#[tokio::test]
async fn page_names_this_release() {
    let (r, _) = new_test("v1.2.3");
    let (status, h, body) = send(&r, "GET", "/", "").await;
    assert_eq!(status, 200);
    assert!(String::from_utf8_lossy(&body).contains("/v/v1.2.3/src/main.js"));
    assert_eq!(
        header(&h, "cache-control"),
        "no-cache",
        "the page must be revalidated"
    );
}

#[tokio::test]
async fn files_are_served_under_their_release() {
    let (r, _) = new_test("v1.2.3");
    let (status, h, _) = send(&r, "GET", "/v/v1.2.3/src/main.js", "").await;
    assert_eq!(status, 200);
    assert!(header(&h, "cache-control").contains("immutable"));
    assert_eq!(header(&h, "content-type"), "text/javascript; charset=utf-8");
    let (status, _, _) = send(&r, "GET", "/v/v1.2.2/src/main.js", "").await;
    assert_eq!(status, 404, "another release's address must be a 404");
    let (status, _, _) = send(&r, "GET", "/v/v1.2.3/index.html", "").await;
    assert_eq!(status, 404, "the raw template must not be served");
    let (status, _, _) = send(&r, "GET", "/v/v1.2.3/src/", "").await;
    assert_eq!(status, 404, "no folder listing");
}

#[tokio::test]
async fn client_errors_are_logged() {
    let (r, logs) = new_test("dev");
    let (status, _, _) = send(
        &r,
        "POST",
        "/api/errors",
        r#"{"message":"boom","where":"battle"}"#,
    )
    .await;
    assert_eq!(status, 204);
    let lines = parsed(&logs);
    assert!(
        lines.len() == 2 && lines[1].message == "request",
        "want the report's line, then the request's: {lines:?}"
    );
    let report = &lines[0];
    assert!(
        report.level == logline::Level::Error
            && report.message == "client error"
            && field(report, "message") == "boom"
            && field(report, "where") == "battle",
        "the report's line: {report:?}"
    );
    let (status, _, _) = send(&r, "POST", "/api/errors", "not json").await;
    assert_eq!(status, 400, "a non-JSON report");
    let big = format!(r#"{{"m":"{}"}}"#, "x".repeat(20000));
    let (status, _, _) = send(&r, "POST", "/api/errors", &big).await;
    assert_eq!(status, 400, "a report over 8 KB is cut and so isn't JSON");
}

#[tokio::test]
async fn report_fields_are_log_keys() {
    let (r, logs) = new_test("dev");
    let body =
        r#"{"stack":"Error: boom\n    at main.js:1","Bad Key":1,"9":true,"nested":{"a":[1,2]}}"#;
    let (status, _, _) = send(&r, "POST", "/api/errors", body).await;
    assert_eq!(status, 204);
    let line = &parsed(&logs)[0];
    for (k, v) in [
        ("stack", "Error: boom\n    at main.js:1"),
        ("bad_key", "1"),
        ("x_9", "true"),
        ("nested", r#"{"a":[1,2]}"#),
    ] {
        assert_eq!(field(line, k), v, "field {k}");
    }
}

#[tokio::test]
async fn requests_are_logged() {
    let (r, logs) = new_test("dev");
    send(&r, "GET", "/healthz", "").await;
    send(&r, "GET", "/v/dev/src/main.js", "").await;
    let lines = parsed(&logs);
    assert_eq!(
        lines.len(),
        1,
        "want one line, health checks unlogged: {lines:?}"
    );
    let l = &lines[0];
    assert!(
        l.level == logline::Level::Info
            && l.message == "request"
            && field(l, "method") == "GET"
            && field(l, "path") == "/v/dev/src/main.js"
            && field(l, "status") == "200"
            && !field(l, "ms").is_empty(),
        "the request's line: {l:?}"
    );
}

#[tokio::test]
async fn health_answers() {
    let (r, _) = new_test("dev");
    let (status, h, body) = send(&r, "GET", "/healthz", "").await;
    assert_eq!(status, 200);
    assert_eq!(header(&h, "content-type"), "application/json");
    assert_eq!(body, b"{\"status\":\"ok\",\"version\":\"dev\"}\n");
}

#[tokio::test]
async fn self_test_passes() {
    crate::selftest::run("test").await.unwrap();
}
