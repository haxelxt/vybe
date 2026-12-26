//! Who somebody is: the account, how they sign in and what they tell about themselves.
use crate::{
    app::App,
    closed,
    database::{Error, Result},
    now::Now,
    playback::valid,
    seal::Place,
};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header::AUTHORIZATION},
    routing::post,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection};
use std::time::Duration;
use time::OffsetDateTime;
use tokio::sync::OwnedMutexGuard;

/// Digest of the credential of an installation, which is never kept itself.
pub type Hash = [u8; 32];

// The profile outlives a year of silence by at most this: not every request writes.
const SEEN: Duration = Duration::from_secs(60 * 60);
// Any number, the same for every registration.
const REGISTERING: i64 = 256;

/// The profile behind an authenticated request, for as long as it lasts.
pub struct Session {
    pub id: i64,
    pub name: String,
    pub avatar: u8,
    pub sharing: bool,
    _turn: OwnedMutexGuard<()>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub avatar: u8,
    pub adult: bool,
}

impl Profile {
    pub fn valid(&self) -> bool {
        self.adult && self.avatar < 4 && valid_name(&self.name)
    }
}

/// Without characters that show nothing or turn the text around: with them a nickname could
/// look empty, or like another one. The app removes the same, in Music.java.
pub fn valid_name(name: &str) -> bool {
    let deceptive = |c| {
        matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}'
            | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}'
            | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}')
    };
    // Needed by some scripts and emoji, but nothing by themselves.
    let joiner = |c| matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}');
    valid(name, 24)
        && !name.chars().any(deceptive)
        && !name.chars().all(|c| joiner(c) || c.is_whitespace())
}

impl App {
    /// Every request counts as use of the profile, whatever becomes of it. Nobody
    /// excluded gets past here.
    pub async fn enter(&self, key: &Hash, now: Now) -> Result<Session> {
        let turn = self.turn(key).await;
        self.session(key, turn, now)
            .await?
            .ok_or(StatusCode::NOT_FOUND.into())
    }

    async fn session(
        &self,
        key: &Hash,
        turn: OwnedMutexGuard<()>,
        now: Now,
    ) -> Result<Option<Session>> {
        type Row = (i64, Vec<u8>, i32, i16, bool, OffsetDateTime, bool);
        let row: Option<Row> = sqlx::query_as(
            "SELECT p.id, p.name, p.key, p.avatar, p.sharing, p.seen_at, a.excluded
             FROM credentials c JOIN accounts a ON a.id = c.account
             JOIN profiles p ON p.id = a.id
             WHERE c.kind = 'installation' AND c.hash = $1",
        )
        .bind(&key[..])
        .fetch_optional(&self.db)
        .await?;
        let Some((id, name, version, avatar, sharing, seen_at, excluded)) = row else {
            // The exclusion is still there after the profile is gone.
            let excluded: Option<bool> = sqlx::query_scalar(
                "SELECT a.excluded FROM credentials c JOIN accounts a ON a.id = c.account
                 WHERE c.kind = 'installation' AND c.hash = $1",
            )
            .bind(&key[..])
            .fetch_optional(&self.db)
            .await?;
            return match excluded {
                Some(true) => Err(Error::Excluded),
                _ => Ok(None),
            };
        };
        if excluded {
            return Err(Error::Excluded);
        }
        if now.time - seen_at >= SEEN {
            sqlx::query("UPDATE profiles SET seen_at = $2 WHERE id = $1 AND seen_at < $2")
                .bind(id)
                .bind(now.time)
                .execute(&self.db)
                .await?;
        }
        Ok(Some(Session {
            id,
            name: self.keys.open(version, Place::Name(id), &name)?,
            avatar: avatar as u8,
            sharing,
            _turn: turn,
        }))
    }

    pub async fn change(&self, me: &Session, name: &str, avatar: u8, sharing: bool) -> Result<()> {
        if (&*me.name, me.avatar, me.sharing) == (name, avatar, sharing) {
            return Ok(());
        }
        sqlx::query(
            "UPDATE profiles SET name = $2, key = $3, avatar = $4, sharing = $5 WHERE id = $1",
        )
        .bind(me.id)
        .bind(self.keys.seal(Place::Name(me.id), name))
        .bind(self.keys.latest())
        .bind(i16::from(avatar))
        .bind(sharing)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    /// The only way to get a profile: nothing else brings back a deleted one.
    pub async fn register(&self, key: &Hash, profile: &Profile, now: Now) -> Result<()> {
        let turn = self.turn(key).await;
        if let Some(me) = self.session(key, turn, now).await? {
            return self
                .change(&me, &profile.name, profile.avatar, me.sharing)
                .await;
        }
        let _turns = (self.turn(key).await, self.registering.lock().await);
        let mut tx = self.db.begin().await?;
        // One at a time, or together they would exceed the limit.
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(REGISTERING)
            .execute(&mut *tx)
            .await?;
        let profiles: i64 = sqlx::query_scalar("SELECT count(*) FROM profiles")
            .fetch_one(&mut *tx)
            .await?;
        if profiles >= self.limit {
            return Err(StatusCode::SERVICE_UNAVAILABLE.into());
        }
        // First the profile, then the account, like whoever may be deleting them now.
        sqlx::query(
            "SELECT p.id FROM credentials c JOIN profiles p ON p.id = c.account
             WHERE c.kind = 'installation' AND c.hash = $1 FOR KEY SHARE OF p",
        )
        .bind(&key[..])
        .execute(&mut *tx)
        .await?;
        // Somebody whose profile is gone, but not the blocks against them.
        let known: Option<(i64, bool)> = sqlx::query_as(
            "SELECT a.id, a.excluded FROM credentials c JOIN accounts a ON a.id = c.account
             WHERE c.kind = 'installation' AND c.hash = $1 FOR KEY SHARE OF a",
        )
        .bind(&key[..])
        .fetch_optional(&mut *tx)
        .await?;
        let id = match known {
            // Since the check above.
            Some((_, true)) => return Err(Error::Excluded),
            Some((id, false)) => id,
            None => {
                sqlx::query_scalar(
                    "WITH a AS (INSERT INTO accounts DEFAULT VALUES RETURNING id)
                     INSERT INTO credentials (kind, hash, account)
                     SELECT 'installation', $1, id FROM a RETURNING account",
                )
                .bind(&key[..])
                .fetch_one(&mut *tx)
                .await?
            }
        };
        sqlx::query(
            "INSERT INTO profiles (id, name, key, avatar, sharing, seen_at)
             VALUES ($1, $2, $3, $4, false, $5) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(self.keys.seal(Place::Name(id), &profile.name))
        .bind(self.keys.latest())
        .bind(i16::from(profile.avatar))
        .bind(now.time)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        // Once, when the threshold is crossed.
        if profiles + 1 == warning(self.limit) {
            warn(profiles + 1, self.limit);
        }
        Ok(())
    }

    /// Leaves nothing but the blocks set by others and the exclusion, with the hash that
    /// makes them hold, and for a week what the others may need to report them.
    pub async fn delete(&self, key: &Hash) -> Result<()> {
        let _turn = self.turn(key).await;
        // The account, because blocks outlive a profile that expired.
        let id: Option<i64> = sqlx::query_scalar(
            "SELECT account FROM credentials WHERE kind = 'installation' AND hash = $1",
        )
        .bind(&key[..])
        .fetch_optional(&self.db)
        .await?;
        let id = id.ok_or(StatusCode::NOT_FOUND)?;
        // First, so that nobody sees them even if the database fails: the next song
        // brings them back.
        self.table.lock().unwrap().remove(id);
        let mut tx = self.db.begin().await?;
        let present = lock_with_acquaintances(&mut tx, id).await?;
        let blocked: Vec<i64> =
            sqlx::query_scalar("DELETE FROM blocks WHERE owner = $1 RETURNING person")
                .bind(id)
                .fetch_all(&mut *tx)
                .await?;
        let chats: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM chats WHERE low = $1 UNION ALL SELECT id FROM chats WHERE high = $1",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        closed::keep(&mut tx, &self.keys, &chats, Some(id), Now::new()).await?;
        erase(&mut tx, id).await?;
        forget(&mut tx, &[&[id][..], &blocked].concat()).await?;
        tx.commit().await?;
        if !present && blocked.is_empty() {
            return Err(StatusCode::NOT_FOUND.into());
        }
        Ok(())
    }
}

fn warning(limit: i64) -> i64 {
    (limit * 4 + 4) / 5
}

fn warn(profiles: i64, limit: i64) {
    eprintln!("ATTENZIONE  {profiles} profili su {limit}: vicino al limite VYBE_MAX_PROFILES");
}

/// At start, for a limit that was already close.
pub async fn check_limit(
    db: &mut PgConnection,
    limit: i64,
) -> std::result::Result<(), sqlx::Error> {
    let profiles: i64 = sqlx::query_scalar("SELECT count(*) FROM profiles")
        .fetch_one(db)
        .await?;
    if profiles >= warning(limit) {
        warn(profiles, limit);
    }
    Ok(())
}

/// Whatever involves two people happens one at a time for each of them. Always in the
/// same order, or two requests could wait for each other. Tells who still exists.
pub async fn lock(db: &mut PgConnection, people: &[i64]) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM profiles WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE",
    )
    .bind(people)
    .fetch_all(db)
    .await?)
}

// Everybody whose meetings and chats are about to go as well. False without a profile.
async fn lock_with_acquaintances(db: &mut PgConnection, id: i64) -> Result<bool> {
    let mut people: Vec<i64> = sqlx::query_scalar(
        "SELECT person FROM contacts WHERE viewer = $1
         UNION SELECT viewer FROM contacts WHERE person = $1
         UNION SELECT high FROM chats WHERE low = $1
         UNION SELECT low FROM chats WHERE high = $1",
    )
    .bind(id)
    .fetch_all(&mut *db)
    .await?;
    people.push(id);
    Ok(lock(db, &people).await?.contains(&id))
}

// Meetings, chats and messages follow the profile.
async fn erase(db: &mut PgConnection, id: i64) -> Result<()> {
    sqlx::query("DELETE FROM profiles WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Accounts and credentials that no profile, block or exclusion needs any more.
pub async fn forget(db: &mut PgConnection, accounts: &[i64]) -> Result<()> {
    // Locked first: the check below must see whoever got in before.
    sqlx::query("SELECT id FROM accounts WHERE id = ANY($1) ORDER BY id FOR UPDATE")
        .bind(accounts)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "DELETE FROM accounts a WHERE id = ANY($1) AND NOT excluded
         AND NOT EXISTS (SELECT 1 FROM profiles p WHERE p.id = a.id)
         AND NOT EXISTS (SELECT 1 FROM blocks b WHERE b.owner = a.id)
         AND NOT EXISTS (SELECT 1 FROM blocks b WHERE b.person = a.id)",
    )
    .bind(accounts)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn excluded(db: &mut PgConnection, id: i64) -> Result<bool> {
    let excluded: Option<bool> = sqlx::query_scalar("SELECT excluded FROM accounts WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await?;
    Ok(excluded == Some(true))
}

/// Everybody excluded, and whether they still have a profile.
pub async fn all_excluded(db: &mut PgConnection) -> Result<Vec<(i64, bool)>> {
    Ok(sqlx::query_as(
        "SELECT id, EXISTS (SELECT 1 FROM profiles p WHERE p.id = a.id)
         FROM accounts a WHERE excluded ORDER BY id",
    )
    .fetch_all(db)
    .await?)
}

/// Whether anything changed, or None if there is nobody by that number.
pub async fn exclude(db: &mut PgConnection, id: i64, excluded: bool) -> Result<Option<bool>> {
    let mut tx = db.begin().await?;
    // Whoever is registering or deleting their profile right now goes first.
    let before: Option<bool> =
        sqlx::query_scalar("SELECT excluded FROM accounts WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    if before == Some(!excluded) {
        sqlx::query("UPDATE accounts SET excluded = $2 WHERE id = $1")
            .bind(id)
            .bind(excluded)
            .execute(&mut *tx)
            .await?;
        // Without a profile the hash was only there for this.
        forget(&mut tx, &[id]).await?;
    }
    tx.commit().await?;
    Ok(before.map(|before| before != excluded))
}

/// Takes them out of memory. Again and again: a request that was already under way may
/// bring somebody back once.
pub async fn drop_excluded(app: &App) -> Result<()> {
    let people: Vec<i64> = sqlx::query_scalar("SELECT id FROM accounts WHERE excluded")
        .fetch_all(&app.db)
        .await?;
    let mut table = app.table.lock().unwrap();
    people.into_iter().for_each(|id| table.remove(id));
    Ok(())
}

const SILENT: &str = "SELECT id FROM profiles
    WHERE seen_at <= $1 - interval '12 months' ORDER BY seen_at LIMIT 100";

/// Profiles without requests for a year, which leave their blocks behind. Nothing is kept
/// for a report: whatever they wrote is a year old.
pub async fn expire(app: &App, now: Now) -> Result<()> {
    loop {
        let silent: Vec<i64> = sqlx::query_scalar(SILENT)
            .bind(now.time)
            .fetch_all(&app.db)
            .await?;
        if silent.is_empty() {
            return Ok(());
        }
        for id in silent {
            let mut tx = app.db.begin().await?;
            lock_with_acquaintances(&mut tx, id).await?;
            // They may have come back in the meantime.
            let still: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM profiles WHERE id = $1 AND seen_at <= $2 - interval '12 months'",
            )
            .bind(id)
            .bind(now.time)
            .fetch_optional(&mut *tx)
            .await?;
            if still.is_some() {
                erase(&mut tx, id).await?;
                forget(&mut tx, &[id]).await?;
            }
            tx.commit().await?;
        }
    }
}

pub fn hash(headers: &HeaderMap) -> std::result::Result<Hash, StatusCode> {
    let mut values = headers.get_all(AUTHORIZATION).iter();
    let token = values
        .next()
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .filter(|s| {
            values.next().is_none()
                && s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(Sha256::digest(token.as_bytes()).into())
}

async fn register(
    State(app): State<App>,
    headers: HeaderMap,
    Json(profile): Json<Profile>,
) -> Result<StatusCode> {
    let key = hash(&headers)?;
    if !profile.valid() {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    app.register(&key, &profile, Now::new()).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete(State(app): State<App>, headers: HeaderMap) -> Result<StatusCode> {
    app.delete(&hash(&headers)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn routes() -> Router<App> {
    Router::new().route("/api/me", post(register).delete(delete))
}

#[cfg(test)]
mod tests {
    use super::valid_name;

    #[test]
    fn a_nickname_can_be_seen() {
        for bad in [
            "",
            " Ada",
            "\u{200b}",
            "\u{3164}",
            "\u{2800}",
            "\u{200d}",
            "\u{fe0f}",
            "Ada\u{200b}",
            "Ada\u{202e}xyz",
            "Ada\u{2028}xyz",
            "Ada\u{e0041}",
        ] {
            assert!(!valid_name(bad), "{bad:?}");
        }
        for good in [
            "Zoë",
            "Ada 2",
            "明",
            "עדה",
            "👩\u{200d}🎤",
            "❤\u{fe0f}",
            "می\u{200c}خواهم",
        ] {
            assert!(valid_name(good), "{good:?}");
        }
    }
}
