mod lab;
mod rooms;
use axum::{Router, extract::DefaultBodyLimit, http::StatusCode, response::Html, routing::get};
async fn local_host(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, (StatusCode, &'static str)> {
    let mut hosts = request.headers().get_all("host").iter();
    let value = hosts
        .next()
        .and_then(|h| h.to_str().ok())
        .ok_or((StatusCode::FORBIDDEN, "INVALID_HOST"))?;
    let mut parts = value.split(':');
    let host = parts.next().unwrap();
    if hosts.next().is_some()
        || !(host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost"))
        || parts
            .next()
            .is_some_and(|p| !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u16>().is_err())
        || parts.next().is_some()
    {
        return Err((StatusCode::FORBIDDEN, "INVALID_HOST"));
    }
    let response = next.run(request).await;
    if matches!(response.status().as_u16(), 400 | 413 | 415 | 422 | 405) {
        use axum::response::IntoResponse;
        return Ok((StatusCode::BAD_REQUEST, "INVALID_REQUEST").into_response());
    }
    Ok(response)
}

fn router() -> Router {
    Router::new()
        .route("/", get(async || Html(include_str!("../web/index.html"))))
        .route(
            "/bricolage.woff2",
            get(async || {
                (
                    [("content-type", "font/woff2")],
                    &include_bytes!("../web/bricolage.woff2")[..],
                )
            }),
        )
        .route(
            "/discoveries.js",
            get(async || {
                (
                    [("content-type", "text/javascript; charset=utf-8")],
                    include_str!("../web/discoveries.js"),
                )
            }),
        )
        .route(
            "/app.js",
            get(async || {
                (
                    [("content-type", "text/javascript; charset=utf-8")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route(
            "/style.css",
            get(async || {
                (
                    [("content-type", "text/css; charset=utf-8")],
                    include_str!("../web/style.css"),
                )
            }),
        )
        .merge(rooms::routes())
        .fallback(async || (StatusCode::NOT_FOUND, "NOT_FOUND"))
        .route(
            "/lab",
            get(async || Html(include_str!("../web/index.html"))),
        )
        .route(
            "/art.js",
            get(async || {
                (
                    [("content-type", "text/javascript; charset=utf-8")],
                    include_str!("../web/art.js"),
                )
            }),
        )
        .route(
            "/i18n.js",
            get(async || {
                (
                    [("content-type", "text/javascript; charset=utf-8")],
                    include_str!("../web/i18n.js"),
                )
            }),
        )
        .route(
            "/locales/en.json",
            get(async || {
                (
                    [("content-type", "application/json; charset=utf-8")],
                    include_str!("../web/locales/en.json"),
                )
            }),
        )
        .route(
            "/locales/it.json",
            get(async || {
                (
                    [("content-type", "application/json; charset=utf-8")],
                    include_str!("../web/locales/it.json"),
                )
            }),
        )
        .layer(DefaultBodyLimit::max(2048))
        .layer(axum::middleware::from_fn(local_host))
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = router();
    let port = std::env::var("VYBE_PORT")
        .unwrap_or_else(|_| "4317".into())
        .parse::<u16>()
        .expect("Porta non valida");
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let port = listener.local_addr()?.port();
    println!("VYBE  http://127.0.0.1:{port}  |  Ctrl+C per uscire");
    axum::serve(listener, app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn verifica_host_http() {
    use std::io::{Read, Write};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router()).await.unwrap() });
    for (host, status) in [
        ("localhost", 200),
        ("127.0.0.1:4317", 200),
        ("LOCALHOST:65535", 200),
        ("localhost.example", 403),
        ("127.0.0.2", 403),
        ("localhost:65536", 403),
        ("utente@localhost", 403),
        ("localhost\r\nHost: localhost", 403),
        ("", 403),
    ] {
        let mut stream = std::net::TcpStream::connect(addr).unwrap();
        write!(
            stream,
            "GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(
            response.starts_with(&format!("HTTP/1.1 {status} ")),
            "{host}: {response}"
        );
    }
}
