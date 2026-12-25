//! Reports, kept until whoever runs the server closes them, and for a while after.
use crate::{
    app::App,
    blocks::{Block, Full, add},
    chats::{Meeting, Quote, between, close, last_of},
    closed::{self, Line, Past, open_lines, seal_lines},
    contacts::{self, Contact, retire},
    database::Result,
    now::Now,
    profile::{Hash, forget, lock},
    seal::{Keys, Place, unhex},
};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;

// New reports by the same person in 24 hours. Beyond this they only block.
pub const PER_DAY: i64 = 20;
// Shown together with a report, among the others on the same person.
pub const OTHERS: i64 = 20;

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

// None without a profile.
async fn nickname(db: &mut PgConnection, keys: &Keys, id: i64) -> Result<Option<(String, u8)>> {
    let row: Option<(Vec<u8>, i32, i16)> =
        sqlx::query_as("SELECT name, key, avatar FROM profiles WHERE id = $1")
            .bind(id)
            .fetch_optional(db)
            .await?;
    row.map(|(name, key, avatar)| Ok((keys.open(key, Place::Name(id), &name)?, avatar as u8)))
        .transpose()
}

// Whether a report would tell anything that an open one does not, within the limit.
// The profile of the reporter must be locked: nobody else may be adding theirs.
async fn wanted(
    db: &mut PgConnection,
    reporter: i64,
    person: i64,
    reason: Reason,
    quote: Option<&Quote>,
    now: Now,
) -> Result<bool> {
    // Reason and message may already be in two different reports. Without open ones
    // both are null.
    Ok(sqlx::query_scalar(
        "SELECT NOT coalesce(bool_or(reason = $7)
                AND ($3::bigint IS NULL OR bool_or(chat = $3 AND number = $4)), false)
            AND (SELECT count(*) FROM reports
                WHERE reporter = $1 AND created_at > $5 - interval '24 hours') < $6
         FROM reports WHERE reporter = $1 AND person = $2 AND closed_at IS NULL",
    )
    .bind(reporter)
    .bind(person)
    .bind(quote.map(|q| q.chat))
    .bind(quote.map(|q| q.number))
    .bind(now.time)
    .bind(PER_DAY)
    .bind(reason.code())
    .fetch_one(db)
    .await?)
}

// A new row every time: what an earlier report quotes exists nowhere else.
async fn save(
    db: &mut PgConnection,
    keys: &Keys,
    (reporter, person): (i64, i64),
    name: &str,
    reason: Reason,
    (quote, lines): (Option<&Quote>, &[Line]),
    now: Now,
) -> Result<i64> {
    let id: i64 = sqlx::query_scalar("SELECT nextval(pg_get_serial_sequence('reports', 'id'))")
        .fetch_one(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO reports
             (id, reporter, person, reason, created_at, name, text, key, chat, number, messages)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(id)
    .bind(reporter)
    .bind(person)
    .bind(reason.code())
    .bind(now.time)
    .bind(keys.seal(Place::ReportedName(id), name))
    .bind(quote.map(|q| keys.seal(Place::ReportedText(id), &q.text)))
    .bind(keys.latest())
    .bind(quote.map(|q| q.chat))
    .bind(quote.map(|q| q.number))
    .bind((!lines.is_empty()).then(|| seal_lines(keys, Place::ReportedMessages(id), lines)))
    .execute(db)
    .await?;
    Ok(id)
}

// Within the transaction of the meeting, which the caller still has to commit.
async fn block_met(
    meeting: &mut Meeting,
    past: Option<&Past>,
    keys: &Keys,
    now: Now,
) -> Result<std::result::Result<(), Full>> {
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
        // The viewer already knew it, if the chat was open.
        name: past.filter(|p| p.open).map(|p| p.name.clone()),
        song: contact.song.clone(),
    };
    // The chat shows today's nickname, but only under its own handle.
    if contact.current
        && between(tx, me, person).await?.is_some_and(|b| b.open)
        && let Some((name, avatar)) = nickname(tx, keys, person).await?
    {
        block.avatar = avatar;
        block.name = Some(name);
    }
    if let Err(full) = add(tx, keys, block).await? {
        return Ok(Err(full));
    }
    // Before their handle is retired: the copy goes under that.
    close(tx, keys, me, person, now).await?;
    if !contact.current {
        retire(tx, me, &[person]).await?;
    }
    Ok(Ok(()))
}

impl App {
    pub async fn block(&self, key: &Hash, handle: &str, now: Now) -> Result<()> {
        let mut meeting = self.meeting(key, handle, now).await?;
        let blocked = block_met(&mut meeting, None, &self.keys, now).await?;
        if blocked.is_err() {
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

    // Unlike the other actions, for a week a report still works after the conversation was
    // closed. Also what is left of that, and whether the person still has a profile.
    async fn accuse(
        &self,
        key: &Hash,
        handle: &str,
        now: Now,
    ) -> Result<(Meeting, Option<Past>, bool)> {
        const MISSING: StatusCode = StatusCode::NOT_FOUND;
        let me = self.enter(key, now).await?;
        let handle = unhex(handle).ok_or(MISSING)?;
        let mut tx = self.db.begin().await?;
        let person: Option<i64> = sqlx::query_scalar(
            "SELECT person FROM contacts WHERE viewer = $1 AND handle = $2
             UNION ALL SELECT person FROM closed WHERE viewer = $1 AND handle = $2 LIMIT 1",
        )
        .bind(me.id)
        .bind(&handle)
        .fetch_optional(&mut *tx)
        .await?;
        let person = person.ok_or(MISSING)?;
        let present = lock(&mut tx, &[me.id, person]).await?;
        if !present.contains(&me.id) {
            return Err(MISSING.into());
        }
        // Again, now that nothing can change it.
        let contact = contacts::find(&mut tx, &self.keys, me.id, &handle, now).await?;
        let past = closed::find(&mut tx, &self.keys, me.id, &handle, now).await?;
        let contact = contact.or_else(|| {
            past.as_ref().map(|past| Contact {
                person,
                current: false,
                avatar: past.avatar,
                song: None,
            })
        });
        let meeting = Meeting {
            contact: contact.ok_or(MISSING)?,
            tx,
            me,
            handle,
        };
        Ok((meeting, past, present.contains(&person)))
    }

    /// The number of the report, if a new one was needed, and whether the person could
    /// be blocked too. The phone is only told the second. Without a profile there is
    /// nobody to block, and that is no failure.
    pub async fn report(
        &self,
        key: &Hash,
        handle: &str,
        reason: Reason,
        now: Now,
    ) -> Result<(Option<i64>, std::result::Result<(), Full>)> {
        let (mut meeting, past, present) = self.accuse(key, handle, now).await?;
        let (me, person) = (meeting.me.id, meeting.contact.person);
        let tx = &mut meeting.tx;
        // Read before the block deletes the conversation.
        let lines = closed::evidence(tx, &self.keys, me, person, now).await?;
        // In a chat still there, even if it came before all those lines.
        let quote = last_of(tx, &self.keys, person, me).await?.or_else(|| {
            let line = lines.iter().rfind(|line| line.author == person)?;
            Some(Quote {
                chat: line.chat,
                number: line.number,
                text: line.text.clone(),
            })
        });
        let id = match wanted(tx, me, person, reason, quote.as_ref(), now).await? {
            true => {
                let name = match (nickname(tx, &self.keys, person).await?, &past) {
                    (Some((name, _)), _) => name,
                    (None, Some(past)) => past.name.clone(),
                    (None, None) => return Err(StatusCode::NOT_FOUND.into()),
                };
                let said = (quote.as_ref(), &lines[..]);
                Some(save(tx, &self.keys, (me, person), &name, reason, said, now).await?)
            }
            false => None,
        };
        let blocked = match present {
            true => block_met(&mut meeting, past.as_ref(), &self.keys, now).await?,
            false => Ok(()),
        };
        // Whether or not it was a new one, or the list would tell.
        closed::reported(&mut meeting.tx, me, &meeting.handle).await?;
        meeting.tx.commit().await?;
        // Only that there is one: what it says stays sealed in the database.
        if let Some(id) = id {
            println!("SEGNALAZIONE {id} ricevuta");
        }
        Ok((id, blocked))
    }
}

/// As whoever runs the server reads it. The same person has the same number in all.
pub struct Report {
    id: i64,
    at: OffsetDateTime,
    closed: Option<OffsetDateTime>,
    reason: String,
    person: i64,
    reporter: i64,
    excluded: bool,
    name: String,
    // The last thing the person wrote.
    text: Option<String>,
    // What both wrote. Empty for the reports from before.
    lines: Vec<Line>,
}

impl Report {
    /// One line, without what they wrote.
    pub fn summary(&self) -> String {
        format!(
            "{}  |  {}  |  {}  |  persona {} {:?}{}",
            self.id,
            self.at.date(),
            label(&self.reason),
            self.person,
            self.name,
            if self.excluded { "  |  esclusa" } else { "" }
        )
    }

    fn state(&self) -> String {
        match self.closed {
            Some(at) => format!("chiusa il {}", at.date()),
            None => "aperta".into(),
        }
    }

    // Quoted, or it could play tricks with the terminal.
    fn quote(&self) -> Option<String> {
        self.text.as_ref().map(|text| format!("{text:?}"))
    }

    fn conversation(&self) -> String {
        if self.lines.is_empty() {
            return String::new();
        }
        let lines = self.lines.iter().map(|line| {
            let role = match line.author == self.person {
                true => "segnalata",
                false => "segnala",
            };
            format!("\n  persona {} ({role}): {:?}", line.author, line.text)
        });
        let title = "\nConversazione, dal messaggio meno recente:";
        title.to_string() + &lines.collect::<String>()
    }

    pub fn detail(&self) -> String {
        format!(
            "Segnalazione {}, {}
Data: {}
Motivo: {}
Persona segnalata: {} {:?}{}
Segnalata da: persona {}{}
Ultimo messaggio: {}",
            self.id,
            self.state(),
            self.at.date(),
            label(&self.reason),
            self.person,
            self.name,
            if self.excluded { ", esclusa" } else { "" },
            self.reporter,
            self.conversation(),
            self.quote().unwrap_or("nessuno".into()),
        )
    }

    // As one of the others on the same person, whose number and name are already there.
    fn other(&self) -> String {
        format!(
            "{}  |  {}  |  {}  |  {}  |  {}",
            self.id,
            self.at.date(),
            label(&self.reason),
            self.state(),
            self.quote().unwrap_or("nessun messaggio".into()),
        )
    }
}

type Row = (
    i64,
    OffsetDateTime,
    Option<OffsetDateTime>,
    String,
    i64,
    i64,
    bool,
    Vec<u8>,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    i32,
);

macro_rules! reports {
    ($rest:literal) => {
        concat!(
            "SELECT r.id, created_at, closed_at, reason, person, reporter,
                 coalesce(a.excluded, false), name, text, messages, key
             FROM reports r LEFT JOIN accounts a ON a.id = r.person ",
            $rest
        )
    };
}

fn unseal(keys: &Keys, rows: Vec<Row>) -> Result<Vec<Report>> {
    rows.into_iter()
        .map(
            |(id, at, closed, reason, person, reporter, excluded, name, text, messages, key)| {
                Ok(Report {
                    id,
                    at,
                    closed,
                    reason,
                    person,
                    reporter,
                    excluded,
                    name: keys.open(key, Place::ReportedName(id), &name)?,
                    text: text
                        .map(|text| keys.open(key, Place::ReportedText(id), &text))
                        .transpose()?,
                    lines: messages
                        .map(|lines| open_lines(keys, key, Place::ReportedMessages(id), &lines))
                        .transpose()?
                        .unwrap_or_default(),
                })
            },
        )
        .collect()
}

/// The open ones, those about minors first, or a single one even if closed.
pub async fn list(db: &mut PgConnection, keys: &Keys, only: Option<i64>) -> Result<Vec<Report>> {
    let rows = sqlx::query_as(reports!(
        "WHERE r.id = $1 OR $1 IS NULL AND closed_at IS NULL
         ORDER BY reason <> 'minor', r.id"
    ))
    .bind(only)
    .fetch_all(db)
    .await?;
    unseal(keys, rows)
}

/// The other reports on the same person, by anybody, open or closed, the latest first.
pub async fn others(db: &mut PgConnection, keys: &Keys, report: &Report) -> Result<String> {
    let rows = sqlx::query_as(reports!(
        "WHERE person = $1 AND r.id <> $2 ORDER BY created_at DESC, r.id DESC LIMIT $3"
    ))
    .bind(report.person)
    .bind(report.id)
    .bind(OTHERS)
    .fetch_all(&mut *db)
    .await?;
    let shown = unseal(keys, rows)?;
    if shown.is_empty() {
        return Ok("Altre segnalazioni sulla stessa persona: nessuna".into());
    }
    let left: i64 = sqlx::query_scalar(
        "SELECT greatest(count(*) - $3, 0) FROM reports WHERE person = $1 AND id <> $2",
    )
    .bind(report.person)
    .bind(report.id)
    .bind(OTHERS)
    .fetch_one(db)
    .await?;
    let mut lines = vec!["Altre segnalazioni sulla stessa persona:".to_string()];
    lines.extend(shown.iter().map(Report::other));
    if left > 0 {
        lines.push(format!("Altre meno recenti, non mostrate: {left}"));
    }
    Ok(lines.join("\n"))
}

/// Which reports on the same person as this one are still open, those about minors first.
pub async fn still_open(db: &mut PgConnection, id: i64) -> Result<Option<String>> {
    let open: Vec<(i64, String)> = sqlx::query_as(
        "SELECT o.id, o.reason FROM reports r JOIN reports o ON o.person = r.person
         WHERE r.id = $1 AND o.id <> r.id AND o.closed_at IS NULL
         ORDER BY o.reason <> 'minor', o.id",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    let open: Vec<_> = open
        .iter()
        .map(|(id, reason)| format!("{id} ({})", label(reason)))
        .collect();
    Ok((!open.is_empty())
        .then(|| format!("Sulla stessa persona restano aperte: {}", open.join(", "))))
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
