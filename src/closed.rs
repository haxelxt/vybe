//! What is left for a week of a conversation that was closed. It only serves to be attached
//! to a report: the messages never go to a phone, not even to those who wrote them.
use crate::{
    database::{Error, Result},
    now::Now,
    seal::{Broken, Keys, Place, hex},
};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use std::collections::HashMap;

/// Messages that end up in a report.
pub const LINES: usize = 20;

/// Past this the cleanup deletes it, and nothing finds it meanwhile.
macro_rules! recent {
    ($now:literal) => {
        concat!("closed_at > ", $now, " - interval '7 days'")
    };
}

/// A message, where it was and who wrote it.
#[derive(Clone, Deserialize, Serialize)]
pub struct Line {
    pub chat: i64,
    pub number: i64,
    pub author: i64,
    pub text: String,
}

pub fn seal_lines(keys: &Keys, place: Place, lines: &[Line]) -> Vec<u8> {
    let text = serde_json::to_string(lines).expect("Messaggi non serializzabili");
    keys.seal(place, &text)
}

pub fn open_lines(keys: &Keys, version: i32, place: Place, sealed: &[u8]) -> Result<Vec<Line>> {
    let text = keys.open(version, place, sealed)?;
    Ok(serde_json::from_str(&text).map_err(|e| sqlx::Error::Decode(e.into()))?)
}

// Nobody may be kept from blocking or leaving: a damaged value is lost, and only that.
fn readable(text: std::result::Result<String, Broken>) -> Option<String> {
    text.map_err(Error::from)
        .inspect_err(|e| eprintln!("ERRORE  {e}"))
        .ok()
}

// The columns of the rows to write, as the database wants them.
#[derive(Default)]
struct Rows {
    viewers: Vec<i64>,
    chats: Vec<i64>,
    handles: Vec<Vec<u8>>,
    people: Vec<i64>,
    open: Vec<bool>,
    avatars: Vec<i16>,
    names: Vec<Vec<u8>>,
    messages: Vec<Vec<u8>>,
}

/// Copies these chats before they are deleted, for both people or without the one who is
/// deleting their profile. All the profiles must be locked.
pub async fn keep(
    db: &mut PgConnection,
    keys: &Keys,
    chats: &[i64],
    leaving: Option<i64>,
    now: Now,
) -> Result<()> {
    type Side = (i64, bool, i64, Vec<u8>, i64, i16, Vec<u8>, i32);
    let sides: Vec<Side> = sqlx::query_as(
        "SELECT t.id, t.open, c.viewer, c.handle, p.id, p.avatar, p.name, p.key
         FROM chats t CROSS JOIN LATERAL (VALUES (t.low, t.high), (t.high, t.low)) s (viewer, person)
         JOIN contacts c ON c.viewer = s.viewer AND c.person = s.person AND c.current
         JOIN profiles p ON p.id = s.person
         WHERE t.id = ANY($1) AND t.total > 0 AND s.viewer IS DISTINCT FROM $2",
    )
    .bind(chats)
    .bind(leaving)
    .fetch_all(&mut *db)
    .await?;
    if sides.is_empty() {
        return Ok(());
    }
    let texts: Vec<(i64, i64, i64, Vec<u8>, i32)> = sqlx::query_as(
        "SELECT m.chat, m.number, m.author, m.text, m.key
         FROM unnest($1::bigint[]) t (id) CROSS JOIN LATERAL (
             SELECT * FROM messages WHERE chat = t.id ORDER BY number DESC LIMIT $2) m
         ORDER BY m.chat, m.number",
    )
    .bind(chats)
    .bind(LINES as i64)
    .fetch_all(&mut *db)
    .await?;
    let mut lines: HashMap<i64, Vec<Line>> = HashMap::new();
    for (chat, number, author, text, key) in texts {
        if let Some(text) = readable(keys.open(key, Place::Message(chat, number), &text)) {
            lines.entry(chat).or_default().push(Line {
                chat,
                number,
                author,
                text,
            });
        }
    }
    let mut rows = Rows::default();
    for (chat, open, viewer, handle, person, avatar, name, key) in sides {
        let name = readable(keys.open(key, Place::Name(person), &name)).unwrap_or_default();
        let lines = lines.get(&chat).map_or(&[][..], Vec::as_slice);
        let place = Place::ClosedMessages(viewer, chat);
        rows.messages.push(seal_lines(keys, place, lines));
        rows.names
            .push(keys.seal(Place::ClosedName(viewer, chat), &name));
        rows.viewers.push(viewer);
        rows.chats.push(chat);
        rows.handles.push(handle);
        rows.people.push(person);
        rows.open.push(open);
        rows.avatars.push(avatar);
    }
    sqlx::query(
        "INSERT INTO closed
             (viewer, chat, handle, person, open, avatar, name, messages, key, closed_at)
         SELECT n.*, $9, $10 FROM unnest($1::bigint[], $2::bigint[], $3::bytea[], $4::bigint[],
             $5::boolean[], $6::smallint[], $7::bytea[], $8::bytea[]) n",
    )
    .bind(rows.viewers)
    .bind(rows.chats)
    .bind(rows.handles)
    .bind(rows.people)
    .bind(rows.open)
    .bind(rows.avatars)
    .bind(rows.names)
    .bind(rows.messages)
    .bind(keys.latest())
    .bind(now.time)
    .execute(db)
    .await?;
    Ok(())
}

/// For the phone. It must not tell why the conversation was closed.
#[derive(Serialize)]
pub struct Closed {
    pub person: String,
    pub avatar: u8,
    pub name: Option<String>,
}

/// Those not reported yet, the latest first. One for each handle, however many times it
/// was closed.
pub async fn list(
    db: &mut PgConnection,
    keys: &Keys,
    viewer: i64,
    now: Now,
) -> Result<Vec<Closed>> {
    type Row = (i64, Vec<u8>, bool, i16, Vec<u8>, i32);
    let rows: Vec<Row> = sqlx::query_as(concat!(
        "SELECT chat, handle, open, avatar, name, key FROM closed
         WHERE viewer = $1 AND NOT reported AND ",
        recent!("$2"),
        " ORDER BY closed_at DESC, chat DESC"
    ))
    .bind(viewer)
    .bind(now.time)
    .fetch_all(db)
    .await?;
    let mut all: Vec<Closed> = Vec::new();
    for (chat, handle, open, avatar, name, key) in rows {
        let name = match open {
            true => Some(keys.open(key, Place::ClosedName(viewer, chat), &name)?),
            false => None,
        };
        let person = hex(&handle);
        match all.iter_mut().find(|c| c.person == person) {
            Some(known) => known.name = known.name.take().or(name),
            None => all.push(Closed {
                person,
                avatar: avatar as u8,
                name,
            }),
        }
    }
    Ok(all)
}

/// Whom a handle meant when the conversation was closed.
pub struct Past {
    pub open: bool,
    pub avatar: u8,
    pub name: String,
}

pub async fn find(
    db: &mut PgConnection,
    keys: &Keys,
    viewer: i64,
    handle: &[u8],
    now: Now,
) -> Result<Option<Past>> {
    let row: Option<(i64, bool, i16, Vec<u8>, i32)> = sqlx::query_as(concat!(
        "SELECT chat, open, avatar, name, key FROM closed
         WHERE viewer = $1 AND handle = $2 AND ",
        recent!("$3"),
        " ORDER BY open DESC, chat DESC LIMIT 1"
    ))
    .bind(viewer)
    .bind(handle)
    .bind(now.time)
    .fetch_optional(db)
    .await?;
    row.map(|(chat, open, avatar, name, key)| {
        Ok(Past {
            open,
            avatar: avatar as u8,
            name: keys.open(key, Place::ClosedName(viewer, chat), &name)?,
        })
    })
    .transpose()
}

/// The last messages between the two, whatever was closed in between: blocking, unblocking
/// and starting again must not hide what came before. The oldest first.
pub async fn evidence(
    db: &mut PgConnection,
    keys: &Keys,
    viewer: i64,
    person: i64,
    now: Now,
) -> Result<Vec<Line>> {
    let copies: Vec<(i64, Vec<u8>, i32)> = sqlx::query_as(concat!(
        "SELECT chat, messages, key FROM closed WHERE viewer = $1 AND person = $2 AND ",
        recent!("$3"),
        " ORDER BY chat"
    ))
    .bind(viewer)
    .bind(person)
    .bind(now.time)
    .fetch_all(&mut *db)
    .await?;
    let mut lines = Vec::new();
    for (chat, messages, key) in copies {
        let place = Place::ClosedMessages(viewer, chat);
        lines.extend(open_lines(keys, key, place, &messages)?);
    }
    // A chat that is still there is newer than any that was closed.
    let mut last: Vec<(i64, i64, i64, Vec<u8>, i32)> = sqlx::query_as(
        "SELECT m.chat, m.number, m.author, m.text, m.key
         FROM chats t JOIN messages m ON m.chat = t.id
         WHERE t.low = $1 AND t.high = $2 ORDER BY m.number DESC LIMIT $3",
    )
    .bind(viewer.min(person))
    .bind(viewer.max(person))
    .bind(LINES as i64)
    .fetch_all(db)
    .await?;
    last.reverse();
    for (chat, number, author, text, key) in last {
        lines.push(Line {
            chat,
            number,
            author,
            text: keys.open(key, Place::Message(chat, number), &text)?,
        });
    }
    Ok(lines.split_off(lines.len().saturating_sub(LINES)))
}

/// Takes it off the list of the viewer. The messages stay: another reason may follow.
pub async fn reported(db: &mut PgConnection, viewer: i64, handle: &[u8]) -> Result<()> {
    sqlx::query("UPDATE closed SET reported = true WHERE viewer = $1 AND handle = $2")
        .bind(viewer)
        .bind(handle)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn sweep(db: &sqlx::PgPool, now: Now) -> Result<()> {
    sqlx::query(concat!("DELETE FROM closed WHERE NOT ", recent!("$1")))
        .bind(now.time)
        .execute(db)
        .await?;
    Ok(())
}
