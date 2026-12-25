//! The first note between two people and, once answered, their chat.
use crate::{
    app::App,
    blocks, closed,
    contacts::{self, Appearance, Contact},
    database::Result,
    now::Now,
    profile::{Hash, Session, excluded, lock},
    seal::{Keys, Place, hex, unhex},
};
use axum::http::StatusCode;
use serde::Serialize;
use sqlx::{PgConnection, Postgres, Transaction};
use std::collections::HashMap;

pub const MESSAGES: i64 = 50;

#[derive(Serialize)]
pub struct Chat {
    pub person: String,
    pub avatar: u8,
    pub name: Option<String>,
    pub total: i64,
    pub messages: Vec<Message>,
}

/// Everything that can change in a chat: as long as this is the same, so is the chat.
/// The total only grows, and a new conversation has a new number.
#[derive(Clone, PartialEq)]
pub struct Head {
    id: i64,
    total: i64,
    pub person: String,
    avatar: u8,
    name: Option<String>,
}

#[derive(Serialize)]
pub struct Message {
    pub mine: bool,
    pub text: String,
}

/// What links two people. Without messages, only a note still waiting is left.
#[derive(sqlx::FromRow)]
pub struct Bond {
    pub id: i64,
    pub total: i64,
    pub open: bool,
    pub waiting: Option<i64>,
}

pub async fn between(db: &mut PgConnection, a: i64, b: i64) -> Result<Option<Bond>> {
    Ok(
        sqlx::query_as("SELECT id, total, open, waiting FROM chats WHERE low = $1 AND high = $2")
            .bind(a.min(b))
            .bind(a.max(b))
            .fetch_optional(db)
            .await?,
    )
}

/// A new row every time: a number in a chat never stands for two messages.
async fn create(db: &mut PgConnection, a: i64, b: i64, waiting: Option<i64>) -> Result<Bond> {
    Ok(sqlx::query_as(
        "INSERT INTO chats (low, high, waiting) VALUES ($1, $2, $3)
         RETURNING id, total, open, waiting",
    )
    .bind(a.min(b))
    .bind(a.max(b))
    .bind(waiting)
    .fetch_one(db)
    .await?)
}

/// The conversation goes, but for what a report may need. A note of theirs still without
/// an answer counts.
pub async fn close(
    db: &mut PgConnection,
    keys: &Keys,
    me: i64,
    other: i64,
    now: Now,
) -> Result<()> {
    let Some(bond) = between(db, me, other).await? else {
        return Ok(());
    };
    closed::keep(db, keys, &[bond.id], None, now).await?;
    sqlx::query("DELETE FROM chats WHERE id = $1")
        .bind(bond.id)
        .execute(&mut *db)
        .await?;
    if bond.waiting == Some(me) {
        create(db, me, other, bond.waiting).await?;
    }
    Ok(())
}

/// Every chat of this person, without the messages.
pub async fn heads(db: &mut PgConnection, keys: &Keys, me: i64) -> Result<Vec<Head>> {
    // Notes waiting for an answer first, then a stable order. Somebody ignored is only
    // hidden from whoever ignored them, somebody excluded from everybody.
    type Row = (i64, i64, bool, Vec<u8>, i64, i16, Vec<u8>, i32);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT t.id, t.total, t.open, c.handle, p.id, p.avatar, p.name, p.key
         FROM (SELECT *, high AS other FROM chats WHERE low = $1
               UNION ALL SELECT *, low FROM chats WHERE high = $1) t
         JOIN contacts c ON c.viewer = $1 AND c.person = t.other AND c.current
         JOIN profiles p ON p.id = t.other
         JOIN accounts a ON a.id = t.other AND NOT a.excluded
         WHERE t.total > 0 AND NOT (t.ignored AND t.waiting <> $1)
         ORDER BY t.open, c.met DESC",
    )
    .bind(me)
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|(id, total, open, handle, other, avatar, name, key)| {
            Ok(Head {
                id,
                total,
                person: hex(&handle),
                avatar: avatar as u8,
                name: match open {
                    true => Some(keys.open(key, Place::Name(other), &name)?),
                    false => None,
                },
            })
        })
        .collect()
}

/// These chats, with their messages.
pub async fn read(
    db: &mut PgConnection,
    keys: &Keys,
    me: i64,
    heads: Vec<Head>,
) -> Result<Vec<Chat>> {
    if heads.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<_> = heads.iter().map(|head| head.id).collect();
    let texts: Vec<(i64, i64, i64, Vec<u8>, i32)> = sqlx::query_as(
        "SELECT chat, number, author, text, key FROM messages
         WHERE chat = ANY($1) ORDER BY chat, number",
    )
    .bind(ids)
    .fetch_all(db)
    .await?;
    let mut messages: HashMap<i64, Vec<Message>> = HashMap::new();
    for (chat, number, author, text, key) in texts {
        messages.entry(chat).or_default().push(Message {
            mine: author == me,
            text: keys.open(key, Place::Message(chat, number), &text)?,
        });
    }
    let chats = heads.into_iter().map(|head| Chat {
        messages: messages.remove(&head.id).unwrap_or_default(),
        person: head.person,
        avatar: head.avatar,
        name: head.name,
        total: head.total,
    });
    Ok(chats.collect())
}

// The same message once more: the phone did not get the first answer.
async fn repeated(db: &mut PgConnection, chat: i64, author: i64, code: &[u8]) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM messages WHERE chat = $1 AND author = $2 AND code = $3)",
    )
    .bind(chat)
    .bind(author)
    .bind(code)
    .fetch_one(db)
    .await?)
}

/// A message, and where it was: no other one ever has the same chat and number.
pub struct Quote {
    pub chat: i64,
    pub number: i64,
    pub text: String,
}

/// The last thing this person wrote to the other.
pub async fn last_of(
    db: &mut PgConnection,
    keys: &Keys,
    author: i64,
    other: i64,
) -> Result<Option<Quote>> {
    let row: Option<(i64, i64, Vec<u8>, i32)> = sqlx::query_as(
        "SELECT m.chat, m.number, m.text, m.key
         FROM chats t JOIN messages m ON m.chat = t.id
         WHERE t.low = $1 AND t.high = $2 AND m.author = $3 ORDER BY m.number DESC LIMIT 1",
    )
    .bind(author.min(other))
    .bind(author.max(other))
    .bind(author)
    .fetch_optional(db)
    .await?;
    row.map(|(chat, number, text, key)| {
        let text = keys.open(key, Place::Message(chat, number), &text)?;
        Ok(Quote { chat, number, text })
    })
    .transpose()
}

/// An action of somebody on a person they met, with both profiles locked until the end.
pub struct Meeting {
    pub tx: Transaction<'static, Postgres>,
    pub me: Session,
    pub handle: Vec<u8>,
    pub contact: Contact,
}

impl App {
    pub async fn meeting(&self, key: &Hash, handle: &str, now: Now) -> Result<Meeting> {
        const MISSING: StatusCode = StatusCode::NOT_FOUND;
        let me = self.enter(key, now).await?;
        let handle = unhex(handle).ok_or(MISSING)?;
        let mut tx = self.db.begin().await?;
        let person: Option<i64> =
            sqlx::query_scalar("SELECT person FROM contacts WHERE viewer = $1 AND handle = $2")
                .bind(me.id)
                .bind(&handle)
                .fetch_optional(&mut *tx)
                .await?;
        let person = person.ok_or(MISSING)?;
        if lock(&mut tx, &[me.id, person]).await?.len() < 2 {
            return Err(MISSING.into());
        }
        // Again, now that nothing can change it.
        let contact = contacts::find(&mut tx, &self.keys, me.id, &handle, now).await?;
        Ok(Meeting {
            contact: contact.ok_or(MISSING)?,
            tx,
            me,
            handle,
        })
    }

    // The first note needs both people in range; afterwards distance does not matter.
    // An old handle fails whatever the person is doing. The code tells a message sent
    // again from a new one with the same text.
    pub async fn write(
        &self,
        key: &Hash,
        to: &str,
        text: &str,
        code: &[u8],
        now: Now,
    ) -> Result<()> {
        let Meeting {
            mut tx,
            me,
            contact,
            ..
        } = self.meeting(key, to, now).await?;
        let to = contact.person;
        let hidden = blocks::hidden(&mut tx, me.id).await?;
        if !contact.current || hidden.contains(&to) || excluded(&mut tx, to).await? {
            return Err(StatusCode::NOT_FOUND.into());
        }
        let bond = between(&mut tx, me.id, to).await?;
        if let Some(bond) = &bond
            && repeated(&mut tx, bond.id, me.id, code).await?
        {
            return Ok(());
        }
        if bond.as_ref().is_none_or(|b| b.total == 0)
            && !self.table.lock().unwrap().sees(me.id, to, now.tick)
        {
            return Err(StatusCode::NOT_FOUND.into());
        }
        let bond = match bond {
            Some(bond) if bond.waiting == Some(me.id) => {
                return Err(StatusCode::CONFLICT.into());
            }
            Some(bond) => bond,
            None => create(&mut tx, me.id, to, None).await?,
        };
        let appearance = Appearance {
            person: me.id,
            avatar: me.avatar,
            song: None,
        };
        contacts::meet(&mut tx, &self.keys, to, vec![appearance], now).await?;
        let number = bond.total + 1;
        let open = bond.open || bond.total > 0;
        sqlx::query(
            "INSERT INTO messages (chat, number, author, text, key, code)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(bond.id)
        .bind(number)
        .bind(me.id)
        .bind(self.keys.seal(Place::Message(bond.id, number), text))
        .bind(self.keys.latest())
        .bind(code)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM messages WHERE chat = $1 AND number <= $2")
            .bind(bond.id)
            .bind(number - MESSAGES)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE chats SET total = $2, open = $3, ignored = false, waiting = $4 WHERE id = $1",
        )
        .bind(bond.id)
        .bind(number)
        .bind(open)
        .bind((!open).then_some(me.id))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn ignore(&self, key: &Hash, other: &str, now: Now) -> Result<()> {
        let Meeting {
            mut tx,
            me,
            contact,
            ..
        } = self.meeting(key, other, now).await?;
        let bond = between(&mut tx, me.id, contact.person).await?;
        let bond = bond
            .filter(|b| contact.current && b.total > 0 && b.waiting == Some(contact.person))
            .ok_or(StatusCode::NOT_FOUND)?;
        sqlx::query("UPDATE chats SET ignored = true WHERE id = $1")
            .bind(bond.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}
