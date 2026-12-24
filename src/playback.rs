use crate::blocks::Blocks;
use crate::contacts::Contacts;
use crate::grid::{Budget, Cell, Trail};
use crate::nearby::{Bonds, artists, tied};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header::AUTHORIZATION},
    routing::{get, put},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

// The local pilot accepts a new installation on its first authenticated PUT.
// Only a digest of the per-installation bearer credential is retained.
pub type Device = [u8; 32];
pub type Devices = Arc<Mutex<Table>>;
const TTL: Duration = Duration::from_secs(100);
// Silent installations are forgotten, and the table cannot grow without bound.
const RETENTION: Duration = Duration::from_secs(24 * 60 * 60);
const CAPACITY: usize = 256;
// Artists remembered per installation, only to rank what its owner sees.
const RECENT: usize = 30;

#[derive(Default)]
pub struct Table {
    pub devices: HashMap<Device, Playback>,
    pub bonds: Bonds,
    pub blocks: Blocks,
    pub contacts: Contacts,
    // Who is or is about to be where, to look only at the cells around somebody.
    pub cells: HashMap<Cell, HashSet<Device>>,
    listens: u64,
}

impl Table {
    pub fn store(&mut self, id: Device, update: Update, now: Instant) -> Result<(), StatusCode> {
        self.expire(now);
        let known = self.devices.len();
        self.devices
            .retain(|_, p| now.duration_since(p.seen) < RETENTION);
        if self.devices.len() < known {
            let known: HashSet<_> = self.devices.keys().copied().collect();
            // Behind a block only a note still waiting is left: it outlives the profiles too.
            let blocks = &self.blocks;
            self.bonds.retain(|(a, b), _| {
                (known.contains(a) && known.contains(b)) || blocks.between(a, b)
            });
        }
        self.contacts.sweep(&tied(&self.bonds, &self.blocks), now);
        if self.devices.len() >= CAPACITY && !self.devices.contains_key(&id) {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        let playback = self.devices.entry(id).or_insert_with(|| Playback::new(now));
        // Heartbeats for the same song keep its place in the list.
        if playback.listen == 0 || playback.current(now).song != update.song {
            self.listens += 1;
            playback.listen = self.listens;
        }
        for artist in update.song.iter().flat_map(|s| artists(&s.artist)) {
            playback.recent.retain(|known| *known != artist);
            playback.recent.push_front(artist);
        }
        playback.recent.truncate(RECENT);
        let sharing = update.sharing;
        playback.update = update;
        playback.received = now;
        playback.seen = now;
        if !sharing {
            self.hide(&id);
        }
        Ok(())
    }

    // Old positions leave the grid, then memory. A forgotten phone has no trail left:
    // its last one is older than the profile's retention.
    fn expire(&mut self, now: Instant) {
        let gone: Vec<_> = self
            .devices
            .iter()
            .filter(|(_, p)| p.trail.as_ref().is_some_and(|t| !t.fresh(now)))
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            self.hide(&id);
            if let Some(p) = self.devices.get_mut(&id) {
                p.trail.take_if(|t| t.expired(now));
            }
        }
    }

    /// The profile behind an authenticated request, which keeps it from being forgotten.
    pub fn enter(&mut self, id: &Device, now: Instant) -> Result<&mut Playback, StatusCode> {
        let playback = self.devices.get_mut(id).ok_or(StatusCode::NOT_FOUND)?;
        playback.seen = now;
        Ok(playback)
    }

    pub fn read(&mut self, id: &Device, now: Instant) -> Result<&Update, StatusCode> {
        Ok(self.enter(id, now)?.current(now))
    }

    // Public view: never add nicknames or anything derived from the credential.
    fn live(&mut self, now: Instant) -> Vec<Listen<'_>> {
        let mut active: Vec<_> = self
            .devices
            .values_mut()
            .filter_map(|p| {
                let listen = p.listen;
                let update = p.current(now);
                let song = update.song.as_ref()?;
                Some((
                    listen,
                    Listen {
                        title: &song.title,
                        artist: &song.artist,
                        avatar: update.avatar,
                    },
                ))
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

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub name: String,
    pub avatar: u8,
    adult: bool,
    pub sharing: bool,
    pub song: Option<Song>,
}

pub struct Playback {
    pub update: Update,
    // Last song update: expires the song, not the profile.
    received: Instant,
    // Last valid request of any kind: expires the profile.
    seen: Instant,
    pub listen: u64,
    pub recent: VecDeque<String>,
    pub trail: Option<Trail>,
    pub budget: Budget,
}

impl Playback {
    fn new(now: Instant) -> Self {
        Self {
            update: Update::default(),
            received: now,
            seen: now,
            listen: 0,
            recent: VecDeque::new(),
            trail: None,
            budget: Budget::new(now),
        }
    }

    pub fn current(&mut self, now: Instant) -> &Update {
        if now.duration_since(self.received) >= TTL {
            self.update.song = None;
        }
        &self.update
    }
}

pub fn device(headers: &HeaderMap) -> Result<Device, StatusCode> {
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

pub fn valid(value: &str, limit: usize) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.chars().count() <= limit
        && !value.chars().any(char::is_control)
}

async fn update(
    State(devices): State<Devices>,
    headers: HeaderMap,
    Json(update): Json<Update>,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    if !update.adult
        || update.avatar >= 4
        || !valid(&update.name, 24)
        || update
            .song
            .as_ref()
            .is_some_and(|s| !update.sharing || !valid(&s.title, 128) || !valid(&s.artist, 128))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    devices.lock().unwrap().store(id, update, Instant::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn read(
    State(devices): State<Devices>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let id = device(&headers)?;
    let mut table = devices.lock().unwrap();
    let now = Instant::now();
    Ok(Json(serde_json::json!(table.read(&id, now)?)))
}

async fn live(State(devices): State<Devices>) -> Json<serde_json::Value> {
    let mut table = devices.lock().unwrap();
    Json(serde_json::json!(table.live(Instant::now())))
}

pub fn routes(devices: Devices) -> Router {
    Router::new()
        .route("/api/me/playback", put(update).get(read))
        .route("/api/live", get(live))
        .with_state(devices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use serde_json::{Value, json};
    use tower::ServiceExt;

    fn sample() -> Value {
        json!({"name":"Echo","avatar":2,"adult":true,"sharing":true,
            "song":{"artist":"M83","title":"Midnight City"}})
    }

    async fn call(app: &Router, key: &str, body: Option<Value>, status: u16) -> Value {
        let mut req = Request::builder()
            .uri("/api/me/playback")
            .header("Host", "localhost")
            .header("Content-Type", "application/json");
        if !key.is_empty() {
            req = req.header(AUTHORIZATION, format!("Bearer {}", key.repeat(64)));
        }
        let request = match body {
            Some(data) => req.method("PUT").body(Body::from(data.to_string())),
            None => req.method("GET").body(Body::empty()),
        }
        .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), status);
        let bytes = to_bytes(response.into_body(), 2048).await.unwrap();
        if status == 200 {
            serde_json::from_slice(&bytes).unwrap()
        } else {
            Value::Null
        }
    }

    #[tokio::test]
    async fn separate_devices_and_pause() {
        let app = crate::router();
        call(&app, "a", Some(sample()), 204).await;
        call(&app, "b", None, 404).await;
        let mut other = sample();
        other["name"] = json!("Nova");
        call(&app, "b", Some(other.clone()), 204).await;
        assert_eq!(call(&app, "a", None, 200).await, sample());
        let mut paused = sample();
        paused["song"] = Value::Null;
        paused["sharing"] = json!(false);
        call(&app, "a", Some(paused.clone()), 204).await;
        assert_eq!(call(&app, "a", None, 200).await, paused);
        assert_eq!(call(&app, "b", None, 200).await, other);
    }

    #[tokio::test]
    async fn rejects_invalid_credentials_and_metadata() {
        let app = crate::router();
        for token in ["", "x", "aa"] {
            call(&app, token, Some(sample()), 401).await;
        }
        for (field, value) in [
            ("adult", json!(false)),
            ("avatar", json!(4)),
            ("sharing", json!(false)),
            ("name", json!("  ")),
            ("location", json!(true)),
            ("song", json!({"artist":"x","title":"a\nb"})),
        ] {
            let mut bad = sample();
            bad[field] = value;
            call(&app, "a", Some(bad), 400).await;
        }
        call(&app, "a", None, 404).await;
    }

    #[test]
    fn stale_track_disappears() {
        let now = Instant::now();
        let mut state = Playback::new(now);
        state.update = serde_json::from_value(sample()).unwrap();
        assert!(state.current(now).song.is_some());
        assert!(state.current(now + TTL).song.is_none());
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
        table.store([1; 32], song("One"), now).unwrap();
        table.store([2; 32], song("Two"), now).unwrap();
        table.store([1; 32], song("One"), now).unwrap();
        assert_eq!(titles(&mut table, now), ["Two", "One"]);
        table.store([1; 32], song("Three"), now).unwrap();
        assert_eq!(titles(&mut table, now), ["Three", "Two"]);
        assert!(titles(&mut table, now + TTL).is_empty());
    }

    #[test]
    fn capacity_and_retention() {
        let now = Instant::now();
        let mut table = Table::default();
        for i in 0..CAPACITY {
            let mut id = [0; 32];
            id[..8].copy_from_slice(&i.to_le_bytes());
            table.store(id, song("One"), now).unwrap();
        }
        assert!(table.store([255; 32], song("New"), now).is_err());
        assert!(table.store([0; 32], song("Known"), now).is_ok());
        table
            .store([255; 32], song("New"), now + RETENTION)
            .unwrap();
        assert_eq!(table.devices.len(), 1);
    }

    #[tokio::test]
    async fn live_exposes_only_song_and_avatar() {
        let app = crate::router();
        call(&app, "a", Some(sample()), 204).await;
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/live")
                    .header("Host", "localhost")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.headers()["cache-control"], "no-store");
        let bytes = to_bytes(response.into_body(), 2048).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            json!([{"title":"Midnight City","artist":"M83","avatar":2}])
        );
    }
}
