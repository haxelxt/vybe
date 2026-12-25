//! Database usa e getta per le prove, sullo stesso PostgreSQL di DATABASE_URL.
//!   cargo run --example database -- crea           ne crea uno vuoto e ne stampa il nome
//!   cargo run --example database -- elimina <nome> solo quelli creati qui
use sqlx::{AssertSqlSafe, Connection, PgConnection, postgres::PgConnectOptions};
use std::str::FromStr;

const PREFIX: &str = "vybe_prova_";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("DATABASE_URL").map_err(|_| "Indica il database in DATABASE_URL")?;
    let mut db = PgConnection::connect_with(&PgConnectOptions::from_str(&url)?).await?;
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["crea"] => {
            let mut bytes = [0; 8];
            getrandom::fill(&mut bytes)?;
            let name = format!("{PREFIX}{:016x}", u64::from_le_bytes(bytes));
            let create = format!("CREATE DATABASE {name}");
            sqlx::query(AssertSqlSafe(create)).execute(&mut db).await?;
            println!("{name}");
        }
        ["elimina", name]
            if name
                .strip_prefix(PREFIX)
                .is_some_and(|rest| rest.bytes().all(|b| b.is_ascii_hexdigit())) =>
        {
            let drop = format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)");
            sqlx::query(AssertSqlSafe(drop)).execute(&mut db).await?;
        }
        _ => return Err("Uso: database crea | database elimina <nome>".into()),
    }
    Ok(())
}
