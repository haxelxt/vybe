//! Blocks last until whoever set them lifts them, whatever happens to the profiles.
use crate::{
    contacts::{open_song, seal_song},
    database::Result,
    playback::Song,
    seal::{Keys, Place, hex},
};
use serde::Serialize;
use sqlx::PgConnection;
use std::collections::HashSet;

// Reaching the limit refuses new blocks: the existing ones are never dropped.
pub const PER_PERSON: i64 = 200;

/// Only what the owner could already see, to recognise the person later.
pub struct Block {
    pub owner: i64,
    pub handle: Vec<u8>,
    pub person: i64,
    pub avatar: u8,
    pub name: Option<String>,
    pub song: Option<Song>,
}

#[derive(Debug, PartialEq)]
pub struct Full;

#[derive(Serialize)]
pub struct Blocked {
    pub person: String,
    pub avatar: u8,
    pub name: Option<String>,
    pub song: Option<Song>,
}

/// Everybody hidden from this person, on either side of a block.
pub async fn hidden(db: &mut PgConnection, id: i64) -> Result<HashSet<i64>> {
    let people: Vec<i64> = sqlx::query_scalar(
        "SELECT person FROM blocks WHERE owner = $1
         UNION ALL SELECT owner FROM blocks WHERE person = $1",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    Ok(people.into_iter().collect())
}

/// Both profiles must be locked. Blocking again the same meeting changes nothing.
pub async fn add(
    db: &mut PgConnection,
    keys: &Keys,
    block: Block,
) -> Result<std::result::Result<(), Full>> {
    let (count, known): (i64, bool) = sqlx::query_as(
        "SELECT count(*), coalesce(bool_or(handle = $2), false) FROM blocks WHERE owner = $1",
    )
    .bind(block.owner)
    .bind(&block.handle)
    .fetch_one(&mut *db)
    .await?;
    if known {
        return Ok(Ok(()));
    }
    if count >= PER_PERSON {
        return Ok(Err(Full));
    }
    let name = Place::BlockedName(block.owner, &block.handle);
    let song = Place::BlockedSong(block.owner, &block.handle);
    sqlx::query(
        "INSERT INTO blocks (owner, handle, person, avatar, name, song, key)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(block.owner)
    .bind(&block.handle)
    .bind(block.person)
    .bind(i16::from(block.avatar))
    .bind(block.name.map(|text| keys.seal(name, &text)))
    .bind(seal_song(keys, song, block.song.as_ref()))
    .bind(keys.latest())
    .execute(db)
    .await?;
    Ok(Ok(()))
}

/// In the order they were set.
pub async fn list(db: &mut PgConnection, keys: &Keys, owner: i64) -> Result<Vec<Blocked>> {
    type Row = (Vec<u8>, i16, Option<Vec<u8>>, Option<Vec<u8>>, i32);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT handle, avatar, name, song, key FROM blocks WHERE owner = $1 ORDER BY made",
    )
    .bind(owner)
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|(handle, avatar, name, song, key)| {
            let name = name
                .map(|text| keys.open(key, Place::BlockedName(owner, &handle), &text))
                .transpose()?;
            Ok(Blocked {
                person: hex(&handle),
                avatar: avatar as u8,
                name,
                song: open_song(keys, key, Place::BlockedSong(owner, &handle), song)?,
            })
        })
        .collect()
}
