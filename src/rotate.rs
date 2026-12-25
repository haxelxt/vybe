//! Replaces the key of the database. Can be interrupted at any point and started again.
use crate::{
    database::{SERVER, prepare},
    seal::{Keys, beside, label},
};
use sqlx::{AssertSqlSafe, Connection, PgConnection, Row};
use std::{io::ErrorKind, path::Path};

/// Every encrypted column: table, how a row is spelled in its labels, columns.
const SEALED: [(&str, &str, &[&str]); 6] = [
    ("profiles", "id::text", &["name"]),
    (
        "contacts",
        "viewer || '/' || encode(handle, 'hex')",
        &["song"],
    ),
    ("messages", "chat || '/' || number", &["text"]),
    (
        "blocks",
        "owner || '/' || encode(handle, 'hex')",
        &["name", "song"],
    ),
    ("reports", "id::text", &["name", "text", "messages"]),
    ("closed", "viewer || '/' || chat", &["name", "messages"]),
];
const BATCH: usize = 500;

fn failed(error: sqlx::Error) -> String {
    format!("Database: {error}")
}

async fn reseal(
    db: &mut PgConnection,
    keys: &Keys,
    (table, row, columns): (&str, &str, &[&str]),
) -> Result<u64, String> {
    let latest = keys.latest();
    let read = format!(
        "SELECT ctid::text, {row}, key, {} FROM {table} WHERE key < $1 LIMIT {BATCH} FOR UPDATE",
        columns.join(", ")
    );
    let set: Vec<_> = (3..)
        .zip(columns)
        .map(|(n, column)| format!("{column} = ${n}"))
        .collect();
    let write = format!(
        "UPDATE {table} SET key = $2, {} WHERE ctid = $1::tid",
        set.join(", ")
    );
    let mut done = 0;
    loop {
        let mut tx = db.begin().await.map_err(failed)?;
        let rows = sqlx::query(AssertSqlSafe(read.clone()))
            .bind(latest)
            .fetch_all(&mut *tx)
            .await
            .map_err(failed)?;
        if rows.is_empty() {
            return Ok(done);
        }
        for old in &rows {
            let version: i32 = old.try_get(2).map_err(failed)?;
            let row: String = old.try_get(1).map_err(failed)?;
            let mut update = sqlx::query(AssertSqlSafe(write.clone()))
                .bind(old.try_get::<String, _>(0).map_err(failed)?)
                .bind(latest);
            for (index, column) in (3..).zip(columns) {
                let sealed: Option<Vec<u8>> = old.try_get(index).map_err(failed)?;
                let label = label(table, column, &row);
                let next = sealed
                    .map(|sealed| keys.open_at(version, &label, &sealed))
                    .transpose()
                    .map_err(|_| format!("Valore non valido in {label}: nessuna chiave eliminata"))?
                    .map(|text| keys.seal_at(&label, &text));
                update = update.bind(next);
            }
            update.execute(&mut *tx).await.map_err(failed)?;
        }
        tx.commit().await.map_err(failed)?;
        done += rows.len() as u64;
    }
}

/// Seals everything again with a new key. The old one ends up in a file of its own,
/// only good for the backups made until now.
pub async fn rotate(db: &mut PgConnection, path: &Path) -> Result<String, String> {
    let file = |e: std::io::Error| format!("File della chiave: {e}");
    let mut keys = Keys::read(path).map_err(|e| format!("File della chiave: {e}"))?;
    prepare(db, &keys).await?;
    // It would go on sealing with the old key. If one starts from here on it already
    // finds the new one in the file.
    let running: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
         WHERE datname = current_database() AND application_name = $1)",
    )
    .bind(SERVER)
    .fetch_one(&mut *db)
    .await
    .map_err(failed)?;
    if running {
        return Err("Il server è acceso: arrestalo prima di sostituire la chiave".into());
    }
    // More than one key: an earlier replacement was interrupted.
    if keys.versions().count() == 1 {
        keys.add();
        keys.replace(path).map_err(file)?;
        prepare(db, &keys).await?;
    }
    let mut done = 0;
    for table in SEALED {
        done += reseal(db, &keys, table).await?;
    }
    // Refused by the database if anything still needs one of them.
    sqlx::query("DELETE FROM keys WHERE version < $1")
        .bind(keys.latest())
        .execute(db)
        .await
        .map_err(failed)?;
    let old = keys.retire();
    let aside = beside(path, &format!("vecchia-{}", old.latest()));
    match old.create(&aside) {
        // Left by a replacement interrupted right here, or a key of something else.
        Err(e) if e.kind() == ErrorKind::AlreadyExists && Keys::read(&aside)? != old => {
            return Err(format!(
                "{} contiene un'altra chiave: spostalo",
                aside.display()
            ));
        }
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(file(e)),
        _ => {}
    }
    keys.replace(path).map_err(file)?;
    Ok(format!(
        "Chiave sostituita: versione {}, {done} righe cifrate di nuovo.\nQuella vecchia è in {}: serve solo per i backup fatti finora. Spostala altrove o eliminala.",
        keys.latest(),
        aside.display()
    ))
}
