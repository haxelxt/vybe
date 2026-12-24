mod lab;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    response::Html,
    routing::get,
};
use lab::{Action, Lab, View};
use std::sync::{Arc, Mutex};

type Shared = Arc<Mutex<Lab>>;
type Response = Result<Json<View>, (StatusCode, &'static str)>;

#[derive(serde::Deserialize)]
struct Filter {
    radius: i32,
}

fn execute(state: Shared, id: usize, f: Filter, action: Option<Action>) -> Response {
    state
        .lock()
        .unwrap()
        .run(id, f.radius, action)
        .map(Json)
        .map_err(|msg| (StatusCode::BAD_REQUEST, msg))
}

async fn read(State(s): State<Shared>, Path(id): Path<usize>, Query(f): Query<Filter>) -> Response {
    execute(s, id, f, None)
}
async fn update(
    State(s): State<Shared>,
    Path(id): Path<usize>,
    Query(f): Query<Filter>,
    Json(a): Json<Action>,
) -> Response {
    execute(s, id, f, Some(a))
}

async fn local_host(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, StatusCode> {
    let mut hosts = request.headers().get_all("host").iter();
    let value = hosts
        .next()
        .and_then(|h| h.to_str().ok())
        .ok_or(StatusCode::FORBIDDEN)?;
    let mut parts = value.split(':');
    let host = parts.next().unwrap();
    if hosts.next().is_some()
        || !(host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost"))
        || parts
            .next()
            .is_some_and(|p| !p.bytes().all(|b| b.is_ascii_digit()) || p.parse::<u16>().is_err())
        || parts.next().is_some()
    {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(next.run(request).await)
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
        .route("/api/{id}", get(read).post(update))
        .layer(DefaultBodyLimit::max(2048))
        .layer(axum::middleware::from_fn(local_host))
        .with_state(Shared::default())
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
    println!("VYBE Lab  http://127.0.0.1:{port}  |  Ctrl+C per uscire");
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
            "GET /api/0?radius=20 HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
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
