//! Reports, kept until whoever runs the server closes them, and for a while after.
use crate::{
    app::App,
    blocks::{Block, Full, add},
    chats::{Meeting, between, close, last_of},
    contacts::retire,
    database::Result,
    now::Now,
    profile::{Hash, forget, lock},
    seal::{Keys, Place, unhex},
};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    Harassment,
    Spam,
    Minor,
    Other,
}

impl Reason {
    fn code(self) -> &'static str {
        match self {
            Reason::Harassment => "harassment",
            Reason::Spam => "spam",
            Reason::Minor => "minor",
            Reason::Other => "other",
        }
    }
}

fn label(code: &str) -> &str {
    match code {
        "harassment" => "molestie o minacce",
        "spam" => "spam o truffa",
        "minor" => "sembra minorenne",
        _ => "altro",
    }
}

async fn nickname(db: &mut PgConnection, keys: &Keys, id: i64) -> Result<(String, u8)> {
    let (name, key, avatar): (Vec<u8>, i32, i16) =
        sqlx::query_as("SELECT name, key, avatar FROM profiles WHERE id = $1")
            .bind(id)
            .fetch_one(db)
            .await?;
    Ok((keys.open(key, Place::Name(id), &name)?, avatar as u8))
}

// Within the transaction of the meeting, which the caller still has to commit.
async fn block_met(meeting: &mut Meeting, keys: &Keys) -> Result<std::result::Result<(), Full>> {
    let Meeting {
        tx,
        me,
        handle,
        contact,
    } = meeting;
    let (me, person) = (me.id, contact.person);
    let mut block = Block {
        owner: me,
        handle: handle.clone(),
        person,
        avatar: contact.avatar,
        name: None,
        song: contact.song.clone(),
    };
    // The chat shows today's nickname, but only under its own handle.
    if contact.current && between(tx, me, person).await?.is_some_and(|b| b.open) {
        let (name, avatar) = nickname(tx, keys, person).await?;
        block.avatar = avatar;
        block.name = Some(name);
    }
    if let Err(full) = add(tx, keys, block).await? {
        return Ok(Err(full));
    }
    if !contact.current {
        retire(tx, me, &[person]).await?;
    }
    close(tx, me, person).await?;
    Ok(Ok(()))
}

impl App {
    pub async fn block(&self, key: &Hash, handle: &str, now: Now) -> Result<()> {
        let mut meeting = self.meeting(key, handle, now).await?;
        if block_met(&mut meeting, &self.keys).await?.is_err() {
            return Err(StatusCode::INSUFFICIENT_STORAGE.into());
        }
        meeting.tx.commit().await?;
        Ok(())
    }

    // The deleted conversation does not come back.
    pub async fn unblock(&self, key: &Hash, handle: &str, now: Now) -> Result<()> {
        let me = self.enter(key, now).await?;
        let handle = unhex(handle).ok_or(StatusCode::NOT_FOUND)?;
        let mut tx = self.db.begin().await?;
        let person: Option<i64> =
            sqlx::query_scalar("SELECT person FROM blocks WHERE owner = $1 AND handle = $2")
                .bind(me.id)
                .bind(&handle)
                .fetch_optional(&mut *tx)
                .await?;
        let person = person.ok_or(StatusCode::NOT_FOUND)?;
        // Theirs may no longer exist.
        lock(&mut tx, &[me.id, person]).await?;
        sqlx::query("DELETE FROM blocks WHERE owner = $1 AND handle = $2")
            .bind(me.id)
            .bind(&handle)
            .execute(&mut *tx)
            .await?;
        forget(&mut tx, &[person]).await?;
        tx.commit().await?;
        Ok(())
    }

    /// The number of the report, and whether the person could be blocked too.
    pub async fn report(
        &self,
        key: &Hash,
        handle: &str,
        reason: Reason,
        now: Now,
    ) -> Result<(i64, std::result::Result<(), Full>)> {
        let mut meeting = self.meeting(key, handle, now).await?;
        let (me, person) = (meeting.me.id, meeting.contact.person);
        let tx = &mut meeting.tx;
        // Read before the block deletes the conversation.
        let text = last_of(tx, &self.keys, person, me).await?;
        let (name, _) = nickname(tx, &self.keys, person).await?;
        let id: i64 = sqlx::query_scalar("SELECT nextval(pg_get_serial_sequence('reports', 'id'))")
            .fetch_one(&mut **tx)
            .await?;
        sqlx::query(
            "INSERT INTO reports (id, reporter, person, reason, created_at, name, text, key)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(me)
        .bind(person)
        .bind(reason.code())
        .bind(now.time)
        .bind(self.keys.seal(Place::ReportedName(id), &name))
        .bind(text.map(|text| self.keys.seal(Place::ReportedText(id), &text)))
        .bind(self.keys.latest())
        .execute(&mut **tx)
        .await?;
        let blocked = block_met(&mut meeting, &self.keys).await?;
        meeting.tx.commit().await?;
        // Nothing to read here: names and messages stay sealed in the database.
        println!("SEGNALAZIONE {id}  |  {}", label(reason.code()));
        Ok((id, blocked))
    }
}

/// The open ones, a line each. The same person has the same number in all of them.
pub async fn list(db: &mut PgConnection, keys: &Keys) -> Result<Vec<String>> {
    type Row = (
        i64,
        OffsetDateTime,
        String,
        i64,
        i64,
        Vec<u8>,
        Option<Vec<u8>>,
        i32,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, created_at, reason, person, reporter, name, text, key
         FROM reports WHERE closed_at IS NULL ORDER BY id",
    )
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|(id, at, reason, person, reporter, name, text, key)| {
            let name = keys.open(key, Place::ReportedName(id), &name)?;
            let text = match text {
                Some(text) => format!("{:?}", keys.open(key, Place::ReportedText(id), &text)?),
                None => "nessuno".into(),
            };
            Ok(format!(
                "{id}  |  {}  |  {}  |  persona {person} {name:?}  |  da persona {reporter}  |  ultimo messaggio: {text}",
                at.date(),
                label(&reason)
            ))
        })
        .collect()
}

/// False without an open report by that number. It is deleted 90 days from now.
pub async fn close_report(db: &mut PgConnection, id: i64, now: Now) -> Result<bool> {
    let closed =
        sqlx::query("UPDATE reports SET closed_at = $2 WHERE id = $1 AND closed_at IS NULL")
            .bind(id)
            .bind(now.time)
            .execute(db)
            .await?;
    Ok(closed.rows_affected() == 1)
}
