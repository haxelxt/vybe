//! What every request shares.
use crate::{playback::Table, profile::Hash, seal::Keys};
use sqlx::PgPool;
use std::sync::{Arc, Mutex};
use tokio::sync::{Mutex as Turn, OwnedMutexGuard};

const TURNS: usize = 1024;

#[derive(Clone)]
pub struct App {
    pub db: PgPool,
    pub keys: Arc<Keys>,
    /// Who is listening now. Never locked while waiting for the database.
    pub table: Arc<Mutex<Table>>,
    /// VYBE_MAX_PROFILES.
    pub limit: i64,
    turns: Arc<[Arc<Turn<()>>]>,
    /// New profiles wait here, not each holding a connection the others need.
    pub registering: Arc<Turn<()>>,
}

impl App {
    pub fn new(db: PgPool, keys: Keys, limit: i64) -> Self {
        Self {
            db,
            keys: Arc::new(keys),
            table: Arc::default(),
            limit,
            turns: (0..TURNS).map(|_| Arc::default()).collect(),
            registering: Arc::default(),
        }
    }

    /// One request at a time for each phone, or a song arriving during a deletion
    /// could end up in memory after it. Only the memory relies on this: the database
    /// has its own locks. Phones that share a turn just wait a little.
    pub async fn turn(&self, key: &Hash) -> OwnedMutexGuard<()> {
        let index = usize::from(u16::from_le_bytes([key[0], key[1]])) % TURNS;
        self.turns[index].clone().lock_owned().await
    }
}

#[cfg(test)]
impl App {
    pub async fn test(db: PgPool) -> Self {
        let keys = Keys::generate();
        let mut first = db.acquire().await.unwrap();
        crate::database::prepare(&mut first, &keys).await.unwrap();
        drop(first);
        Self::new(db, keys, 10_000)
    }

    /// The same data without the same turns: only the database keeps them in order.
    pub fn twin(&self) -> Self {
        Self {
            turns: (0..TURNS).map(|_| Arc::default()).collect(),
            registering: Arc::default(),
            ..self.clone()
        }
    }
}
