//! Who is listening to what right now. Only in memory: a restart forgets it.
use crate::{
    app::App,
    database::Result,
    grid::{Budget, Cell, Trail},
    nearby::Taste,
    now::Now,
    profile::{Hash, Session, hash, valid_name},
    updates::Updates,
};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, put},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::{Duration, Instant},
};

const TTL: Duration = Duration::from_secs(100);
// Without requests for this long, not even the recent artists are kept.
const IDLE: Duration = Duration::from_secs(24 * 60 * 60);
// Artists remembered for each listener, only to rank what they see.
const RECENT: usize = 30;

#[derive(Default)]
pub struct Table {
    pub listeners: HashMap<i64, Listener>,
    // Who is or is about to be where, to look only at the cells around somebody.
    pub cells: HashMap<Cell, HashSet<i64>>,
    listens: u64,
}

impl Table {
    /// Avatar and sharing are copies: the profile in the database decides.
    pub fn enter(&mut self, id: i64, avatar: u8, sharing: bool, now: Instant) -> &mut Listener {
        if !sharing {
            self.hide(id);
        }
        let listener = self
            .listeners
            .entry(id)
            .or_insert_with(|| Listener::new(now));
        listener.avatar = avatar;
        listener.sharing = sharing;
        listener.seen = now;
        if !sharing {
            listener.song = None;
        }
        listener
    }

    pub fn store(&mut self, id: i64, update: &Update, now: Instant) {
        let next = self.listens + 1;
        let listener = self.enter(id, update.avatar, update.sharing, now);
        // Heartbeats for the same song keep its place in the list.
        let fresh = listener.listen == 0 || listener.current(now) != update.song.as_ref();
        if fresh {
            listener.listen = next;
            listener.taste = update.song.as_ref().map(Taste::of).unwrap_or_default();
            listener.song = update.song.clone();
        }
        let playing = listener.song.is_some();
        for artist in listener.taste.artists.iter().filter(|_| playing) {
            listener.recent.retain(|known| known != artist);
            listener.recent.push_front(artist.clone());
        }
        listener.recent.truncate(RECENT);
        listener.received = now;
        if fresh {
            self.listens = next;
        }
    }

    pub fn remove(&mut self, id: i64) {
        self.hide(id);
        self.listeners.remove(&id);
    }

    /// Old positions leave the grid, then memory, and silent listeners follow.
    pub fn sweep(&mut self, now: Instant) {
        let gone: Vec<_> = self
            .listeners
            .iter()
            .filter(|(_, p)| p.trail.as_ref().is_some_and(|t| !t.fresh(now)))
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            self.hide(id);
            if let Some(p) = self.listeners.get_mut(&id) {
                p.trail.take_if(|t| t.expired(now));
            }
        }
        self.listeners
            .retain(|_, p| now.duration_since(p.seen) < IDLE);
        for listener in self.listeners.values_mut() {
            listener.current(now);
            listener.budget.forget(now);
        }
    }

    // Public view: never add nicknames or anything that tells who it is.
    fn live(&mut self, now: Instant) -> Vec<Listen<'_>> {
        let mut active: Vec<_> = self
            .listeners
            .values_mut()
            .filter_map(|p| {
                let (listen, avatar) = (p.listen, p.avatar);
                let song = p.current(now)?;
                let item = Listen {
                    title: &song.title,
                    artist: &song.artist,
                    avatar,
                };
                Some((listen, item))
            })
            .collect();
        active.sort_by_key(|(listen, _)| std::cmp::Reverse(*listen));
        active.into_iter().map(|(_, item)| item).collect()
    }
}

#[derive(Serialize)]
struct Listen<'a> {
    title: &'a str,
    artist: &'a str,
    avatar: u8,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Song {
    pub title: String,
    pub artist: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub name: String,
    pub avatar: u8,
    pub adult: bool,
    pub sharing: bool,
    pub song: Option<Song>,
}

impl Update {
    fn valid(&self) -> bool {
        self.adult
            && self.avatar < 4
            && valid_name(&self.name)
            && self
                .song
                .as_ref()
                .is_none_or(|s| self.sharing && valid(&s.title, 128) && valid(&s.artist, 128))
    }
}

pub struct Listener {
    pub avatar: u8,
    pub sharing: bool,
    song: Option<Song>,
    /// Of the last song. Means nothing without one.
    pub taste: Taste,
    // Last song update: expires the song.
    received: Instant,
    // Last valid request about position or song: expires all the rest.
    seen: Instant,
    pub listen: u64,
    pub recent: VecDeque<String>,
    pub trail: Option<Trail>,
    pub budget: Budget,
    pub updates: Updates,
}

impl Listener {
    fn new(now: Instant) -> Self {
        Self {
            avatar: 0,
            sharing: false,
            song: None,
            taste: Taste::default(),
            received: now,
            seen: now,
            listen: 0,
            recent: VecDeque::new(),
            trail: None,
            budget: Budget::new(now),
            updates: Updates::default(),
        }
    }

    pub fn current(&mut self, now: Instant) -> Option<&Song> {
        if self.playing(now).is_none() {
            self.song = None;
        }
        self.song.as_ref()
    }

    /// The same, without forgetting a song that is over.
    pub fn playing(&self, now: Instant) -> Option<&Song> {
        let song = self.song.as_ref();
        song.filter(|_| now.duration_since(self.received) < TTL)
    }
}

pub fn valid(value: &str, limit: usize) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.chars().count() <= limit
        && !value.chars().any(char::is_control)
}

impl App {
    pub async fn store(&self, key: &Hash, update: &Update, now: Now) -> Result<()> {
        let me = self.enter(key, now).await?;
        self.change(&me, &update.name, update.avatar, update.sharing)
            .await?;
        self.table.lock().unwrap().store(me.id, update, now.tick);
        Ok(())
    }

    pub async fn read(&self, key: &Hash, now: Now) -> Result<Update> {
        let Session {
            id,
            name,
            avatar,
            sharing,
            ..
        } = self.enter(key, now).await?;
        let mut table = self.table.lock().unwrap();
        let listener = table.listeners.get_mut(&id);
        Ok(Update {
            name,
            avatar,
            adult: true,
            sharing,
            song: listener.and_then(|p| p.current(now.tick).cloned()),
        })
    }
}

async fn update(
    State(app): State<App>,
    headers: HeaderMap,
    Json(update): Json<Update>,
) -> Result<StatusCode> {
    let key = hash(&headers)?;
    if !update.valid() {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    app.store(&key, &update, Now::new()).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn read(State(app): State<App>, headers: HeaderMap) -> Result<Json<Update>> {
    Ok(Json(app.read(&hash(&headers)?, Now::new()).await?))
}

async fn live(State(app): State<App>) -> Json<serde_json::Value> {
    let mut table = app.table.lock().unwrap();
    Json(serde_json::json!(table.live(Instant::now())))
}

pub fn routes() -> Router<App> {
    Router::new().route("/api/me/playback", put(update).get(read))
}

/// For the page of the demo. Needs no database.
pub fn public() -> Router<App> {
    Router::new().route("/api/live", get(live))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{call, register};
    use serde_json::{Value, json};
    use sqlx::PgPool;

    fn sample() -> Value {
        json!({"name":"Echo","avatar":2,"adult":true,"sharing":true,
            "song":{"artist":"M83","title":"Midnight City"}})
    }

    async fn put(app: &Router, key: &str, body: Value) -> u16 {
        call(app, key, "PUT", "/api/me/playback", body).await.0
    }

    async fn get(app: &Router, key: &str) -> (u16, Value) {
        call(app, key, "GET", "/api/me/playback", Value::Null).await
    }

    #[sqlx::test]
    async fn separate_devices_and_pause(db: PgPool) {
        let app = crate::router(App::test(db).await, true);
        for key in ["a", "b"] {
            assert_eq!(get(&app, key).await.0, 404);
            register(&app, key).await;
        }
        assert_eq!(put(&app, "a", sample()).await, 204);
        let mut other = sample();
        other["name"] = json!("Nova");
        assert_eq!(put(&app, "b", other.clone()).await, 204);
        assert_eq!(get(&app, "a").await, (200, sample()));
        let mut paused = sample();
        paused["song"] = Value::Null;
        paused["sharing"] = json!(false);
        assert_eq!(put(&app, "a", paused.clone()).await, 204);
        assert_eq!(get(&app, "a").await, (200, paused));
        assert_eq!(get(&app, "b").await, (200, other));
    }

    #[sqlx::test]
    async fn rejects_invalid_credentials_and_metadata(db: PgPool) {
        let app = crate::router(App::test(db).await, true);
        register(&app, "a").await;
        for token in ["", "x", "aa"] {
            assert_eq!(put(&app, token, sample()).await, 401);
        }
        let before = get(&app, "a").await;
        for (field, value) in [
            ("adult", json!(false)),
            ("avatar", json!(4)),
            ("sharing", json!(false)),
            ("name", json!("  ")),
            ("name", json!("\u{200b}")),
            ("location", json!(true)),
            ("song", json!({"artist":"x","title":"a\nb"})),
        ] {
            let mut bad = sample();
            bad[field] = value;
            assert_eq!(put(&app, "a", bad).await, 400);
        }
        assert_eq!(get(&app, "a").await, before);
        for bad in [
            json!({"name":"Echo","avatar":2,"adult":false}),
            json!({"name":"Echo","avatar":4,"adult":true}),
            json!({"name":"","avatar":2,"adult":true}),
            json!({"name":"Ada\u{202e}xyz","avatar":2,"adult":true}),
            sample(),
        ] {
            assert_eq!(call(&app, "b", "POST", "/api/me", bad).await.0, 400);
        }
        assert_eq!(get(&app, "b").await.0, 404);
    }

    fn song(title: &str) -> Update {
        let mut value = sample();
        value["song"]["title"] = json!(title);
        serde_json::from_value(value).unwrap()
    }

    fn titles(table: &mut Table, now: Instant) -> Vec<String> {
        table.live(now).iter().map(|l| l.title.into()).collect()
    }

    #[test]
    fn live_is_ordered_and_heartbeats_keep_position() {
        let now = Instant::now();
        let mut table = Table::default();
        for (id, title) in [(1, "One"), (2, "Two"), (1, "One")] {
            table.store(id, &song(title), now);
        }
        assert_eq!(titles(&mut table, now), ["Two", "One"]);
        table.store(1, &song("Three"), now);
        assert_eq!(titles(&mut table, now), ["Three", "Two"]);
        assert!(titles(&mut table, now + TTL).is_empty());
    }

    #[sqlx::test]
    async fn live_exposes_only_song_and_avatar(db: PgPool) {
        let app = crate::router(App::test(db).await, true);
        register(&app, "a").await;
        put(&app, "a", sample()).await;
        assert_eq!(
            call(&app, "", "GET", "/api/live", Value::Null).await,
            (
                200,
                json!([{"title":"Midnight City","artist":"M83","avatar":2}])
            )
        );
    }
}
