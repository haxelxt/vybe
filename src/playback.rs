use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header::AUTHORIZATION},
    routing::{get, put},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

// The local pilot accepts a new installation on its first authenticated PUT.
// Only a digest of the per-installation bearer credential is retained.
type Device = [u8; 32];
type Devices = Arc<Mutex<Table>>;
const TTL: Duration = Duration::from_secs(100);
// Silent installations are forgotten, and the table cannot grow without bound.
const RETENTION: Duration = Duration::from_secs(24 * 60 * 60);
const CAPACITY: usize = 256;

#[derive(Default)]
struct Table {
    devices: HashMap<Device, Playback>,
    listens: u64,
}

impl Table {
    fn store(&mut self, id: Device, update: Update, now: Instant) -> Result<(), StatusCode> {
        self.devices
            .retain(|_, p| now.duration_since(p.received) < RETENTION);
        if self.devices.len() >= CAPACITY && !self.devices.contains_key(&id) {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        // Heartbeats for the same song keep its place in the list.
        let same = self
            .devices
            .get_mut(&id)
            .and_then(|p| (p.current(now).song == update.song).then_some(p.listen));
        let listen = same.unwrap_or_else(|| {
            self.listens += 1;
            self.listens
        });
        self.devices.insert(
            id,
            Playback {
                update,
                received: now,
                listen,
            },
        );
        Ok(())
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

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Song {
    title: String,
    artist: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Update {
    name: String,
    avatar: u8,
    adult: bool,
    sharing: bool,
    song: Option<Song>,
}

struct Playback {
    update: Update,
    received: Instant,
    listen: u64,
}

impl Playback {
    fn current(&mut self, now: Instant) -> &Update {
        if now.duration_since(self.received) >= TTL {
            self.update.song = None;
        }
        &self.update
    }
}

fn device(headers: &HeaderMap) -> Result<Device, StatusCode> {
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

fn valid(value: &str, limit: usize) -> bool {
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
    let playback = table.devices.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(serde_json::json!(playback.current(Instant::now()))))
}

async fn live(State(devices): State<Devices>) -> Json<serde_json::Value> {
    let mut table = devices.lock().unwrap();
    Json(serde_json::json!(table.live(Instant::now())))
}

pub fn routes() -> Router {
    Router::new()
        .route("/api/me/playback", put(update).get(read))
        .route("/api/live", get(live))
        .with_state(Devices::default())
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
        let mut state = Playback {
            update: serde_json::from_value(sample()).unwrap(),
            received: now,
            listen: 1,
        };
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
