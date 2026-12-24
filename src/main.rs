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

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = Router::new()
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
        .with_state(Shared::default());
    let port = std::env::var("VYBE_PORT")
        .unwrap_or_else(|_| "4317".into())
        .parse::<u16>()
        .expect("Porta non valida");
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    println!("VYBE Lab  http://127.0.0.1:{port}  |  Ctrl+C per uscire");
    axum::serve(listener, app).await
}
