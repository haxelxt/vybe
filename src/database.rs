//! Connections, failures and the periodic cleanup.
use crate::{
    app::App,
    closed,
    now::Now,
    profile,
    seal::{Broken, Keys, Place},
};
use axum::{
    extract::Request,
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use sqlx::{
    Connection, PgConnection, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{
    str::FromStr,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

// The app gives up after 2.5 seconds: by then nothing it asked for may still be
// going on.
const PATIENCE: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_secs(2);
pub const SERVER: &str = "vybe";
const EXCLUDED: &str = "EXCLUDED";

pub enum Error {
    /// The answer to a request that cannot be satisfied.
    Status(StatusCode),
    /// Whoever runs the server excluded this person.
    Excluded,
    Database(sqlx::Error),
    Broken(Broken),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<StatusCode> for Error {
    fn from(status: StatusCode) -> Self {
        Self::Status(status)
    }
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<Broken> for Error {
    fn from(broken: Broken) -> Self {
        Self::Broken(broken)
    }
}

// Whether trying again later can help, or something is wrong with VYBE itself.
fn temporary(error: &sqlx::Error) -> bool {
    match error {
        // Connection, transaction conflict, resources, lock, shutdown and system.
        sqlx::Error::Database(e) => e.code().is_some_and(|code| {
            ["08", "40", "53", "55", "57", "58"]
                .iter()
                .any(|class| code.starts_with(class))
        }),
        sqlx::Error::Io(_)
        | sqlx::Error::Tls(_)
        | sqlx::Error::Protocol(_)
        | sqlx::Error::PoolTimedOut
        | sqlx::Error::PoolClosed
        | sqlx::Error::WorkerCrashed
        | sqlx::Error::BeginFailed => true,
        _ => false,
    }
}

impl Error {
    pub fn status(&self) -> StatusCode {
        match self {
            Error::Status(status) => *status,
            Error::Excluded => StatusCode::FORBIDDEN,
            Error::Database(e) if temporary(e) => StatusCode::SERVICE_UNAVAILABLE,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Status(status) => write!(f, "{status}"),
            Error::Excluded => write!(f, "{EXCLUDED}"),
            Error::Database(e) => write!(f, "{e}"),
            Error::Broken(Broken(label)) => write!(
                f,
                "valore cifrato non valido in {label}: modificato, spostato o con un'altra chiave"
            ),
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        match &self {
            Error::Status(_) => {}
            // Tells it from the other reasons for a 403.
            Error::Excluded => return (self.status(), EXCLUDED).into_response(),
            Error::Database(e) if temporary(e) => unreachable_database(&self.to_string()),
            _ => eprintln!("ERRORE  {self}"),
        }
        self.status().into_response()
    }
}

// Every phone asks every few seconds: once in a while is enough.
fn unreachable_database(reason: &str) {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = Now::new().time.unix_timestamp() as u64;
    let last = LAST.load(Ordering::Relaxed);
    if now >= last + 10
        && LAST
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    {
        eprintln!("DATABASE non disponibile, rispondo 503: {reason}");
    }
}

/// For the requests that need the database: a slow one is as good as none.
pub async fn in_time(request: Request, next: Next) -> Response {
    match tokio::time::timeout(PATIENCE, next.run(request)).await {
        Ok(response) => response,
        Err(_) => {
            unreachable_database("nessuna risposta in tempo");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

/// Without the limits on time, for whatever is not a request.
pub fn options(url: &str) -> std::result::Result<PgConnectOptions, String> {
    PgConnectOptions::from_str(url).map_err(|_| "DATABASE_URL non valida".into())
}

/// Connects only when needed: a database that comes and goes is no reason to stop.
pub fn pool(options: PgConnectOptions) -> PgPool {
    let options = options.application_name(SERVER).options([
        ("statement_timeout", "2000"),
        ("lock_timeout", "2000"),
        ("idle_in_transaction_session_timeout", "5000"),
    ]);
    PgPoolOptions::new()
        .max_connections(16)
        // Always one, so that replacing the key can tell that the server is running.
        .min_connections(1)
        .acquire_timeout(PATIENCE)
        // A connection that died without a word would keep its place for minutes.
        .after_release(|db, _| {
            Box::pin(async move {
                match tokio::time::timeout(PATIENCE, db.ping()).await {
                    Ok(alive) => alive.map(|()| true),
                    Err(_) => Err(sqlx::Error::PoolTimedOut),
                }
            })
        })
        .connect_lazy_with(options)
}

/// Waits for a database that is still starting, not for one that refuses.
pub async fn wait(options: &PgConnectOptions) -> std::result::Result<PgConnection, String> {
    let mut told = false;
    loop {
        let attempt = tokio::time::timeout(RETRY * 2, PgConnection::connect_with(options));
        match attempt.await {
            Ok(Ok(db)) => return Ok(db),
            Ok(Err(e)) if !temporary(&e) => return Err(format!("Database: {e}")),
            _ if !told => eprintln!("In attesa del database… Per avviarlo: docker compose up -d"),
            _ => {}
        }
        told = true;
        tokio::time::sleep(RETRY).await;
    }
}

/// Brings the schema up to date and makes sure that the key file is the right one.
pub async fn prepare(db: &mut PgConnection, keys: &Keys) -> std::result::Result<(), String> {
    let failed = |e: sqlx::Error| format!("Database: {e}");
    sqlx::migrate!()
        .run(&mut *db)
        .await
        .map_err(|e| format!("Migrazioni: {e}"))?;
    let known: Vec<(i32, Vec<u8>)> = sqlx::query_as("SELECT version, proof FROM keys")
        .fetch_all(&mut *db)
        .await
        .map_err(failed)?;
    for (version, proof) in &known {
        keys.open(*version, Place::Proof(*version), proof)
            .map_err(|_| {
                format!("La chiave versione {version} manca o non è quella di questo database")
            })?;
    }
    // Sealed in here, it opens only with this same key.
    let latest = keys.latest();
    sqlx::query("INSERT INTO keys (version, proof) VALUES ($1, $2) ON CONFLICT DO NOTHING")
        .bind(latest)
        .bind(keys.seal(Place::Proof(latest), "VYBE"))
        .execute(db)
        .await
        .map_err(failed)?;
    Ok(())
}

const MEETINGS: &str = concat!(
    "DELETE FROM contacts WHERE (viewer, handle) IN (
        SELECT viewer, handle FROM contacts c
        WHERE seen_at <= $1 - interval '30 days' AND NOT (current AND ",
    crate::contacts::tied!(),
    ") ORDER BY seen_at LIMIT 1000)"
);

const REPORTS: &str = "DELETE FROM reports WHERE closed_at <= $1 - interval '90 days'";

/// Deletes what is past its time. Small steps, so that requests never wait long.
pub async fn sweep(app: &App, now: Now) -> Result<()> {
    profile::expire(app, now).await?;
    while sqlx::query(MEETINGS)
        .bind(now.time)
        .execute(&app.db)
        .await?
        .rows_affected()
        > 0
    {}
    sqlx::query(REPORTS).bind(now.time).execute(&app.db).await?;
    closed::sweep(&app.db, now).await
}

/// The commands run in another process and only touch the database: this is how those
/// they exclude leave the memory as well.
pub async fn keep_excluded_out(app: App) {
    let mut ticks = tokio::time::interval(Duration::from_secs(2));
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        // Without a database nobody is told anything: the next round will do.
        let _ = profile::drop_excluded(&app).await;
    }
}

/// Every minute for the memory, every hour for the database.
pub async fn keep_clean(app: App) {
    let mut minutes = tokio::time::interval(Duration::from_secs(60));
    let mut left = 0;
    loop {
        minutes.tick().await;
        let now = Now::new();
        app.table.lock().unwrap().sweep(now.tick);
        if left > 0 {
            left -= 1;
            continue;
        }
        match sweep(&app, now).await {
            Ok(()) => left = 59,
            // Again in a minute.
            Err(e) => eprintln!("PULIZIA rinviata: {e}"),
        }
    }
}
