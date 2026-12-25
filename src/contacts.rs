//! How a viewer refers to the people they met: random, different for every viewer
//! and, after an hour apart, for every meeting.
use crate::{
    database::Result,
    now::Now,
    playback::Song,
    seal::{Keys, Place, hex},
};
use sqlx::PgConnection;
use std::{collections::HashMap, time::Duration};
use time::OffsetDateTime;

// Apart for this long, the next meeting is with somebody new.
const APART: Duration = Duration::from_secs(60 * 60);
// How long somebody met can still be blocked and reported. The cleanup only comes later.
const RETENTION: Duration = Duration::from_secs(30 * 24 * 60 * 60);
// Lists are read every few seconds: the last time is no more precise than this.
const SEEN: Duration = Duration::from_secs(30);
// Beyond this the oldest meetings of the same viewer go first, a few more than needed.
const PER_VIEWER: i64 = 2_000;
const SPARE: i64 = 20;

/// Whether a note, a chat or a block of theirs ties the viewer to the person.
macro_rules! tied {
    () => {
        "(EXISTS (SELECT 1 FROM chats t WHERE t.low = least(c.viewer, c.person)
            AND t.high = greatest(c.viewer, c.person))
          OR EXISTS (SELECT 1 FROM blocks b WHERE b.owner = c.viewer AND b.person = c.person))"
    };
}
pub(crate) use tied;

/// Somebody who appears to a viewer, with a song if in the list and without one if
/// they wrote.
pub struct Appearance {
    pub person: i64,
    pub avatar: u8,
    pub song: Option<Song>,
}

/// One meeting, with only what the viewer saw then: using an old handle must not
/// tell anything newer.
pub struct Contact {
    pub person: i64,
    // False for a handle left from an earlier meeting.
    pub current: bool,
    pub avatar: u8,
    pub song: Option<Song>,
}

pub fn seal_song(keys: &Keys, place: Place, song: Option<&Song>) -> Option<Vec<u8>> {
    let text = serde_json::to_string(song?).expect("Brano non serializzabile");
    Some(keys.seal(place, &text))
}

pub fn open_song(
    keys: &Keys,
    version: i32,
    place: Place,
    sealed: Option<Vec<u8>>,
) -> Result<Option<Song>> {
    let Some(sealed) = sealed else {
        return Ok(None);
    };
    let text = keys.open(version, place, &sealed)?;
    let song = serde_json::from_str(&text).map_err(|e| sqlx::Error::Decode(e.into()))?;
    Ok(Some(song))
}

/// For the handles, and for whatever else must be impossible to guess.
pub fn random() -> Vec<u8> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).expect("Nessuna fonte di numeri casuali");
    bytes.into()
}

// The columns of the rows to write, as the database wants them.
#[derive(Default)]
struct Rows {
    handles: Vec<Vec<u8>>,
    people: Vec<i64>,
    avatars: Vec<i16>,
    songs: Vec<Option<Vec<u8>>>,
}

impl Rows {
    fn push(&mut self, keys: &Keys, viewer: i64, handle: &[u8], seen: &Appearance) {
        let place = Place::MetSong(viewer, handle);
        self.songs.push(seal_song(keys, place, seen.song.as_ref()));
        self.handles.push(handle.into());
        self.people.push(seen.person);
        self.avatars.push(seen.avatar.into());
    }
}

type Known = (
    i64,
    Vec<u8>,
    i16,
    Option<Vec<u8>>,
    i32,
    OffsetDateTime,
    bool,
);

/// From here on the viewer can block and report these people. Returns their handles in
/// the same order. The profile of the viewer must be locked, and the others must exist.
pub async fn meet(
    db: &mut PgConnection,
    keys: &Keys,
    viewer: i64,
    seen: Vec<Appearance>,
    now: Now,
) -> Result<Vec<String>> {
    let people: Vec<_> = seen.iter().map(|s| s.person).collect();
    let known: Vec<Known> = sqlx::query_as(concat!(
        "SELECT c.person, c.handle, c.avatar, c.song, c.key, c.seen_at, ",
        tied!(),
        " FROM contacts c WHERE c.viewer = $1 AND c.person = ANY($2) AND c.current"
    ))
    .bind(viewer)
    .bind(people)
    .fetch_all(&mut *db)
    .await?;
    let mut known: HashMap<_, _> = known.into_iter().map(|row| (row.0, row)).collect();
    let mut handles = Vec::new();
    let (mut again, mut new) = (Rows::default(), Rows::default());
    for mut seen in seen {
        let handle = match known.remove(&seen.person) {
            Some((_, handle, avatar, song, key, last, tied)) if tied || now.time - last < APART => {
                let place = Place::MetSong(viewer, &handle);
                let song = open_song(keys, key, place, song)?;
                let changed =
                    i16::from(seen.avatar) != avatar || seen.song.is_some() && seen.song != song;
                seen.song = seen.song.or(song);
                if changed || now.time - last >= SEEN {
                    again.push(keys, viewer, &handle, &seen);
                }
                handle
            }
            _ => {
                let handle = random();
                new.push(keys, viewer, &handle, &seen);
                handle
            }
        };
        handles.push(hex(&handle));
    }
    if !again.people.is_empty() {
        sqlx::query(
            "UPDATE contacts c SET avatar = n.avatar, song = n.song, key = $5, seen_at = $6
             FROM unnest($2::bytea[], $3::smallint[], $4::bytea[]) n (handle, avatar, song)
             WHERE c.viewer = $1 AND c.handle = n.handle",
        )
        .bind(viewer)
        .bind(again.handles)
        .bind(again.avatars)
        .bind(again.songs)
        .bind(keys.latest())
        .bind(now.time)
        .execute(&mut *db)
        .await?;
    }
    if !new.people.is_empty() {
        make_room(db, viewer, new.people.len() as i64).await?;
        retire(db, viewer, &new.people).await?;
        sqlx::query(
            "INSERT INTO contacts (viewer, handle, person, avatar, song, key, seen_at)
             SELECT $1, n.handle, n.person, n.avatar, n.song, $6, $7
             FROM unnest($2::bytea[], $3::bigint[], $4::smallint[], $5::bytea[])
                 n (handle, person, avatar, song)",
        )
        .bind(viewer)
        .bind(new.handles)
        .bind(new.people)
        .bind(new.avatars)
        .bind(new.songs)
        .bind(keys.latest())
        .bind(now.time)
        .execute(db)
        .await?;
    }
    Ok(handles)
}

/// Only among the viewer's own: somebody else's handle is worth nothing.
pub async fn find(
    db: &mut PgConnection,
    keys: &Keys,
    viewer: i64,
    handle: &[u8],
    now: Now,
) -> Result<Option<Contact>> {
    type Row = (i64, bool, OffsetDateTime, i16, Option<Vec<u8>>, i32, bool);
    let row: Option<Row> = sqlx::query_as(concat!(
        "SELECT c.person, c.current, c.seen_at, c.avatar, c.song, c.key, ",
        tied!(),
        " FROM contacts c WHERE c.viewer = $1 AND c.handle = $2"
    ))
    .bind(viewer)
    .bind(handle)
    .fetch_optional(db)
    .await?;
    let Some((person, last, seen_at, avatar, song, key, tied)) = row else {
        return Ok(None);
    };
    let apart = now.time - seen_at;
    let tied = last && tied;
    if !tied && apart >= RETENTION {
        return Ok(None);
    }
    Ok(Some(Contact {
        person,
        current: tied || last && apart < APART,
        avatar: avatar as u8,
        song: open_song(keys, key, Place::MetSong(viewer, handle), song)?,
    }))
}

/// The next meeting with these people gets a new handle.
pub async fn retire(db: &mut PgConnection, viewer: i64, people: &[i64]) -> Result<()> {
    sqlx::query(
        "UPDATE contacts SET current = false WHERE viewer = $1 AND person = ANY($2) AND current",
    )
    .bind(viewer)
    .bind(people)
    .execute(db)
    .await?;
    Ok(())
}

async fn make_room(db: &mut PgConnection, viewer: i64, new: i64) -> Result<()> {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM contacts WHERE viewer = $1")
        .bind(viewer)
        .fetch_one(&mut *db)
        .await?;
    if count + new <= PER_VIEWER {
        return Ok(());
    }
    // The current meeting with somebody tied to the viewer stays in any case.
    sqlx::query(concat!(
        "DELETE FROM contacts WHERE viewer = $1 AND handle IN (
            SELECT handle FROM contacts c WHERE viewer = $1 AND NOT (current AND ",
        tied!(),
        ") ORDER BY seen_at, met LIMIT $2)"
    ))
    .bind(viewer)
    .bind(count + new - PER_VIEWER + SPARE)
    .execute(db)
    .await?;
    Ok(())
}
