use crate::app::App;
use axum::{Router, http::header::CONTENT_TYPE, routing::get};

// The page is embedded in the binary: rebuild after changing files in web/.
pub fn routes() -> Router<App> {
    let mut router = Router::new();
    for (path, kind, body) in [
        (
            "/",
            "text/html; charset=utf-8",
            &include_bytes!("../web/index.html")[..],
        ),
        (
            "/style.css",
            "text/css; charset=utf-8",
            include_bytes!("../web/style.css"),
        ),
        (
            "/art.js",
            "text/javascript; charset=utf-8",
            include_bytes!("../web/art.js"),
        ),
        (
            "/app.js",
            "text/javascript; charset=utf-8",
            include_bytes!("../web/app.js"),
        ),
        (
            "/bricolage.woff2",
            "font/woff2",
            include_bytes!("../web/bricolage.woff2"),
        ),
    ] {
        router = router.route(
            path,
            get(move || async move { ([(CONTENT_TYPE, kind)], body) }),
        );
    }
    router
}
