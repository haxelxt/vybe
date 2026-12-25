mod app;
mod blocks;
mod chats;
mod closed;
mod contacts;
mod database;
mod grid;
mod nearby;
mod now;
mod playback;
mod profile;
mod reports;
mod rotate;
mod seal;
#[cfg(test)]
mod tests;
mod updates;
mod web;

use app::App;
use axum::{Router, extract::DefaultBodyLimit, http::StatusCode};
use seal::Keys;
use std::path::PathBuf;

const PROFILES: i64 = 10_000;
const USAGE: &str = "Uso: vybe                          avvia il server
     vybe chiave nuova             crea la chiave nel file VYBE_KEY_FILE
     vybe chiave sostituisci       cifra di nuovo tutto con una chiave nuova
     vybe segnalazioni             elenca quelle aperte
     vybe segnalazioni mostra <n>  la segnalazione n e le altre sulla stessa persona
     vybe segnalazioni chiudi <n>  chiude solo la segnalazione n
     vybe escludi <persona>        esclude la persona con quel numero
     vybe riammetti <persona>      annulla l'esclusione
     vybe esclusi                  elenca le persone escluse";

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
    let mut response = next.run(request).await;
    if matches!(response.status().as_u16(), 400 | 413 | 415 | 422 | 405) {
        use axum::response::IntoResponse;
        return Ok((StatusCode::BAD_REQUEST, "INVALID_REQUEST").into_response());
    }
    let headers = response.headers_mut();
    for (name, value) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        (
            "content-security-policy",
            "default-src 'self'; img-src data:; base-uri 'none'; frame-ancestors 'none'",
        ),
    ] {
        headers.insert(name, axum::http::HeaderValue::from_static(value));
    }
    Ok(response)
}

/// The page and the list it shows, without a credential, only for a demo.
fn router(app: App, demo: bool) -> Router {
    let api = Router::new()
        .merge(profile::routes())
        .merge(playback::routes())
        .merge(nearby::routes())
        .layer(axum::middleware::from_fn(database::in_time));
    let mut router = Router::new().merge(api);
    if demo {
        router = router.merge(playback::public()).merge(web::routes());
    }
    router
        .with_state(app)
        .fallback(async || (StatusCode::NOT_FOUND, "NOT_FOUND"))
        .layer(DefaultBodyLimit::max(2048))
        .layer(axum::middleware::from_fn(local_host))
}

type Outcome<T> = Result<T, String>;

fn setting(name: &str) -> Outcome<Option<String>> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(_) => Err(format!("{name} non valida")),
    }
}

fn number<T: std::str::FromStr>(name: &str, default: T) -> Outcome<T> {
    setting(name)?.map_or(Ok(default), |text| {
        text.parse().map_err(|_| format!("{name} non valida"))
    })
}

fn key_file() -> Outcome<PathBuf> {
    let path = setting("VYBE_KEY_FILE")?.filter(|path| !path.is_empty());
    path.map(PathBuf::from)
        .ok_or("Indica in VYBE_KEY_FILE il file della chiave".into())
}

fn keys() -> Outcome<Keys> {
    let path = key_file()?;
    Keys::read(&path).map_err(|e| {
        format!(
            "Chiave non valida in {}: {e}\nPer crearne una: cargo run -- chiave nuova",
            path.display()
        )
    })
}

fn database_options() -> Outcome<sqlx::postgres::PgConnectOptions> {
    database::options(&setting("DATABASE_URL")?.ok_or("Indica il database in DATABASE_URL")?)
}

async fn serve() -> Outcome<()> {
    let port = number("VYBE_PORT", 4317_u16)?;
    let limit = number("VYBE_MAX_PROFILES", PROFILES)?;
    if limit < 1 {
        return Err("VYBE_MAX_PROFILES non valida".into());
    }
    let demo = match setting("VYBE_DEMO")?.as_deref() {
        Some("1") => true,
        None | Some("" | "0") => false,
        _ => return Err("VYBE_DEMO non valida: 1 per attivare la pagina web".into()),
    };
    let keys = keys()?;
    let options = database_options()?;
    let mut db = database::wait(&options).await?;
    database::prepare(&mut db, &keys).await?;
    let checked = profile::check_limit(&mut db, limit).await;
    checked.map_err(|e| format!("Database: {e}"))?;
    drop(db);
    let app = App::new(database::pool(options), keys, limit);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await;
    let listener = listener.map_err(|e| format!("Porta {port}: {e}"))?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    let page = if demo { "pagina web attiva  |  " } else { "" };
    println!("VYBE  http://{address}  |  {page}Ctrl+C per uscire");
    tokio::spawn(database::keep_clean(app.clone()));
    tokio::spawn(database::keep_excluded_out(app.clone()));
    let served = axum::serve(listener, router(app, demo)).await;
    served.map_err(|e| e.to_string())
}

async fn moderate(arguments: &[&str]) -> Outcome<()> {
    let number = |text: &str| text.parse::<i64>().map_err(|_| USAGE.to_string());
    let failed = |e: database::Error| e.to_string();
    let missing = |id| format!("Nessuna segnalazione con il numero {id}");
    let keys = keys()?;
    let mut db = database::wait(&database_options()?).await?;
    database::prepare(&mut db, &keys).await?;
    match arguments {
        ["segnalazioni"] => {
            let open = reports::list(&mut db, &keys, None).await.map_err(failed)?;
            for report in &open {
                println!("{}", report.summary());
            }
            println!("Segnalazioni aperte: {}", open.len());
        }
        ["segnalazioni", "mostra", id] => {
            let id = number(id)?;
            let found = reports::list(&mut db, &keys, Some(id)).await;
            let found = found.map_err(failed)?;
            let report = found.first().ok_or_else(|| missing(id))?;
            println!("{}\n", report.detail());
            let others = reports::others(&mut db, &keys, report).await;
            println!("{}", others.map_err(failed)?);
        }
        ["segnalazioni", "chiudi", id] => {
            let id = number(id)?;
            let closed = reports::close_report(&mut db, id, now::Now::new()).await;
            if !closed.map_err(failed)? {
                return Err(format!("Nessuna segnalazione aperta con il numero {id}"));
            }
            println!("Segnalazione {id} chiusa: verrà eliminata tra 90 giorni");
            let open = reports::still_open(&mut db, id).await;
            if let Some(open) = open.map_err(failed)? {
                println!("{open}");
            }
        }
        [action @ ("escludi" | "riammetti"), id] => {
            let (id, exclude) = (number(id)?, *action == "escludi");
            let done = profile::exclude(&mut db, id, exclude)
                .await
                .map_err(failed)?;
            match (done, exclude) {
                (None, _) => {
                    return Err(format!(
                        "Nessuna persona con il numero {id}: forse ha cancellato il profilo"
                    ));
                }
                (Some(true), true) => println!("Persona {id} esclusa"),
                (Some(true), false) => println!("Persona {id} riammessa"),
                (Some(false), true) => println!("Persona {id} era già esclusa"),
                (Some(false), false) => println!("Persona {id} non era esclusa"),
            }
        }
        ["esclusi"] => {
            let people = profile::all_excluded(&mut db).await.map_err(failed)?;
            for (id, profile) in &people {
                let gone = if *profile { "" } else { "  |  senza profilo" };
                println!("persona {id}{gone}");
            }
            println!("Persone escluse: {}", people.len());
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

async fn run(arguments: &[&str]) -> Outcome<()> {
    match arguments {
        [] => serve().await,
        ["chiave", "nuova"] => {
            let path = key_file()?;
            Keys::generate()
                .create(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            println!(
                "Chiave creata in {}. Senza di lei i dati non si leggono più: conservane una copia, separata dai backup del database.",
                path.display()
            );
            Ok(())
        }
        ["chiave", "sostituisci"] => {
            let mut db = database::wait(&database_options()?).await?;
            println!("{}", rotate::rotate(&mut db, &key_file()?).await?);
            Ok(())
        }
        ["segnalazioni" | "escludi" | "riammetti" | "esclusi", ..] => moderate(arguments).await,
        _ => Err(USAGE.into()),
    }
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    match run(&arguments).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[sqlx::test]
async fn verifica_host_http(db: sqlx::PgPool) {
    use std::io::{Read, Write};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = router(App::test(db).await, true);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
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
        let request = format!("GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        let response = tokio::task::spawn_blocking(move || {
            let mut stream = std::net::TcpStream::connect(addr).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            response
        });
        let response = response.await.unwrap();
        assert!(
            response.starts_with(&format!("HTTP/1.1 {status} ")),
            "{host}: {response}"
        );
    }
}
