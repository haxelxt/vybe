use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[path = "notes.rs"]
mod notes;
use notes::{Confirmation, Notes};

type Shared = Arc<Mutex<HashMap<String, Room>>>;
type Error = (StatusCode, &'static str);
type Reply = Result<Json<Value>, Error>;
const MANUAL_TTL: Duration = Duration::from_secs(15 * 60);
const BRIDGE_TTL: Duration = Duration::from_secs(12);
const INVALID: Error = (StatusCode::UNAUTHORIZED, "INVALID_SESSION");
const CLOSED: Error = (StatusCode::GONE, "ROOM_EXPIRED");
const MISSING: Error = (StatusCode::NOT_FOUND, "ROOM_NOT_FOUND");

fn random<const N: usize>() -> String {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("Entropia di sistema non disponibile");
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}
fn field(value: String) -> Result<String, Error> {
    let s = value.trim();
    if s.is_empty() || s.chars().count() > 64 || s.chars().any(char::is_control) {
        return Err((StatusCode::CONFLICT, "INVALID_FIELD"));
    }
    Ok(s.to_owned())
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub cover: u8,
}

#[derive(Default)]
pub struct Member {
    pub name: String,
    internal: String,
    listen: String,
    sent: bool,
    song: Option<Song>,
    pairing: Option<(String, Instant)>,
    bridge: Option<String>,
    last_update: Option<Instant>,
    pub order: u64,
    creator: bool,
    shared: bool,
    joined: Option<Instant>,
    reopened: bool,
}
impl Member {
    pub fn new(name: String, song: Option<Song>) -> Self {
        Self {
            name,
            internal: random::<16>(),
            listen: random::<16>(),
            song,
            ..Self::default()
        }
    }
    fn change(&mut self, song: Option<Song>) {
        if self.song != song {
            self.listen = random::<16>();
            self.song = song;
        }
    }

    fn public_listen(&self, noted: bool, revealed: bool) -> Option<Value> {
        let song = self.song.as_ref()?;
        let mut item = json!({
            "title":song.title, "artist":song.artist, "cover":song.cover,
            "ref":self.listen, "noted":noted
        });
        if revealed {
            item["nickname"] = json!(self.name);
        }
        Some(item)
    }

    fn manual(&mut self) {
        self.pairing = None;
        self.bridge = None;
        self.last_update = None;
    }
}
struct Room {
    name: String,
    lab: bool,
    last_order: u64,
    participants: usize,
    sharers: usize,
    returns: usize,
    senders: usize,
    notes: Notes,
    deadline: Instant,
    expires: u64,
    members: HashMap<String, Member>,
}
impl Room {
    fn open(&self) -> Result<(), Error> {
        if Instant::now() >= self.deadline {
            Err(CLOSED)
        } else {
            Ok(())
        }
    }
    fn enter(&mut self, code: &str, name: String) -> Reply {
        self.open()?;
        let token = random::<32>();
        self.members.insert(
            token.clone(),
            Member {
                creator: self.participants == 0,
                joined: Some(Instant::now()),
                ..Member::new(field(name)?, None)
            },
        );
        self.participants += 1;
        Ok(Json(json!({"token":token,"code":code})))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    name: String,
    minutes: u64,
    nickname: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Join {
    nickname: String,
}
fn create(state: Shared, input: Create, lab: bool) -> Reply {
    if !(15..=1440).contains(&input.minutes) {
        return Err((StatusCode::CONFLICT, "INVALID_DURATION"));
    }
    let mut rooms = state.lock().unwrap();
    let mut code = random::<4>();
    while rooms.contains_key(&code) {
        code = random::<4>();
    }
    let duration = Duration::from_secs(input.minutes * 60);
    let mut room = Room {
        name: field(input.name)?,
        lab,
        last_order: 0,
        participants: 0,
        sharers: 0,
        returns: 0,
        senders: 0,
        notes: Notes::default(),
        deadline: Instant::now() + duration,
        expires: (SystemTime::now() + duration)
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64,
        members: HashMap::new(),
    };
    if lab {
        crate::lab::seed(&mut room.members);
        room.last_order = room.members.len() as u64;
    }
    let response = room.enter(&code, input.nickname)?;
    rooms.insert(code, room);
    Ok(response)
}
async fn join(
    State(state): State<Shared>,
    Path(code): Path<String>,
    Json(input): Json<Join>,
) -> Reply {
    let mut rooms = state.lock().unwrap();
    let room = rooms.get_mut(&code).filter(|r| !r.lab).ok_or(MISSING)?;
    room.enter(&code, input.nickname)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    code: String,
}
async fn pair(State(state): State<Shared>, Json(input): Json<Pair>) -> Reply {
    let mut rooms = state.lock().unwrap();
    for room in rooms.values_mut() {
        if let Some(member) = room.members.values_mut().find(|m| {
            m.pairing
                .as_ref()
                .is_some_and(|(key, end)| key == &input.code && Instant::now() < *end)
        }) {
            if Instant::now() >= room.deadline {
                return Err(CLOSED);
            }
            member.pairing = None;
            member.change(None);
            member.last_update = None;
            member.bridge = Some(random::<32>());
            return Ok(Json(json!({"token":member.bridge})));
        }
    }
    Err((StatusCode::UNAUTHORIZED, "INVALID_PAIR"))
}
enum Action {
    View,
    Reopen,
    Leave,
    Link,
    Send(String, Confirmation),
    Return(String),
    Withdraw(String),
    Manual(Option<Song>),
    Playback(Option<Song>),
}

fn run(state: Shared, headers: HeaderMap, action: Action) -> Reply {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(INVALID)?;
    let mut rooms = state.lock().unwrap();
    let phone = matches!(action, Action::Playback(_));
    let (code, room) = rooms
        .iter_mut()
        .find(|(_, r)| {
            if phone {
                r.members
                    .values()
                    .any(|m| m.bridge.as_deref() == Some(token))
            } else {
                r.members.contains_key(token)
            }
        })
        .ok_or(INVALID)?;
    room.open()?;
    let key = if phone {
        room.members
            .iter()
            .find(|(_, m)| m.bridge.as_deref() == Some(token))
            .unwrap()
            .0
            .clone()
    } else {
        token.to_owned()
    };
    for m in room.members.values_mut() {
        let ttl = if m.bridge.is_some() {
            BRIDGE_TTL
        } else {
            MANUAL_TTL
        };
        if m.last_update.is_some_and(|t| t.elapsed() >= ttl) {
            m.change(None);
            m.last_update = None;
        }
    }
    room.notes.expire();
    let me = room.members.get_mut(&key).unwrap();
    match action {
        Action::View => {}
        Action::Send(listen, confirmation) => room.send_note(&key, &listen, confirmation)?,
        Action::Return(reference) => room.reciprocate(&key, &reference)?,
        Action::Withdraw(reference) => room.notes.withdraw(me, &reference)?,
        Action::Reopen => {
            if !me.reopened
                && me
                    .joined
                    .is_some_and(|t| t.elapsed() >= Duration::from_secs(1800))
            {
                me.reopened = true;
                room.returns += 1;
            }
        }
        Action::Leave => {
            room.notes.leave(&me.internal);
            room.members.remove(&key);
            return Ok(Json(json!({})));
        }
        Action::Link => {
            let pin = random::<6>();
            me.pairing = Some((pin.clone(), Instant::now() + Duration::from_secs(120)));
            return Ok(Json(json!({"code":pin})));
        }
        Action::Manual(song) | Action::Playback(song) => {
            let song = song
                .map(|s| {
                    if s.cover > 6 {
                        return Err((StatusCode::CONFLICT, "INVALID_FIELD"));
                    }
                    Ok(Song {
                        title: field(s.title)?,
                        artist: field(s.artist)?,
                        cover: s.cover,
                    })
                })
                .transpose()?;
            if !phone {
                me.manual();
            }
            me.last_update = song.as_ref().map(|_| Instant::now());
            if !me.shared && song.is_some() {
                room.sharers += 1;
                me.shared = true;
            }
            // I rinnovi dello stesso ascolto mantengono la posizione.
            if song.is_some() && me.song != song {
                room.last_order += 1;
                me.order = room.last_order;
            }
            me.change(song);
            if phone {
                return Ok(Json(json!({})));
            }
        }
    }
    let me = &room.members[&key];
    let mut active: Vec<_> = room
        .members
        .iter()
        .filter(|(k, _)| **k != key)
        .filter_map(|(_, m)| {
            let revealed = room.notes.revealed(me, m);
            let noted = room.notes.pending(me, &m.listen);
            m.public_listen(noted, revealed).map(|item| (m.order, item))
        })
        .collect();
    active.sort_unstable_by_key(|(order, _)| *order);
    let songs: Vec<_> = active.into_iter().map(|(_, song)| song).collect();
    let mut view = json!({
        "code": code, "name": room.name, "lab": room.lab, "expires": room.expires,
        "notes":room.notes.view(me),
        "me": {"listen":me.song.as_ref().map(|_|&me.listen), "song": me.song, "automatic": me.bridge.is_some(),
               "pairing": me.pairing.as_ref().is_some_and(|(_,until)|Instant::now()<*until)},
        "songs": songs
    });
    if me.creator && !room.lab {
        view["totals"] = json!({
            "participants":room.participants,
            "sharers":room.sharers,
            "returns":room.returns,"senders":room.senders,"pairs":room.notes.pairs()
        });
    }
    Ok(Json(view))
}

pub fn routes() -> Router {
    Router::new()
        .route("/api/rooms", post(|State(s), Json(i)| async move { create(s, i, false) }))
        .route("/api/lab", post(|State(s), Json(i)| async move { create(s, i, true) }))
        .route("/api/rooms/{code}/join", post(join))
        .route("/api/room", get(|State(s), h: HeaderMap| async move { run(s, h, Action::View) }))
        .route("/api/listens/{listen}/notes",post(|State(s),h:HeaderMap,Path(listen),Json(input)|async move{
            run(s,h,Action::Send(listen,input))
        }))
        .route("/api/notes/{reference}/return",post(|State(s),h:HeaderMap,Path(reference)|async move{
            run(s,h,Action::Return(reference))
        }))
        .route("/api/notes/{reference}",axum::routing::delete(|State(s),h:HeaderMap,Path(reference)|async move{
            run(s,h,Action::Withdraw(reference))
        }))
        .route("/api/me/reopen", post(|State(s), h: HeaderMap| async move { run(s, h, Action::Reopen) }))
        .route("/api/me/leave", post(|State(s), h: HeaderMap| async move { run(s, h, Action::Leave) }))
        .route("/api/me/song", put(|State(s), h: HeaderMap, Json(song)| async move {
            run(s, h, Action::Manual(Some(song)))
        }).delete(|State(s), h: HeaderMap| async move { run(s, h, Action::Manual(None)) }))
        .route("/api/me/bridge", post(|State(s), h: HeaderMap| async move { run(s, h, Action::Link) }))
        .route("/api/bridge/pair", post(pair))
        .route("/api/bridge/playback", put(|State(s), h: HeaderMap, Json(song)| async move {
            run(s, h, Action::Playback(song))
        }))
        .with_state(Shared::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn setup() -> (Shared, String, HeaderMap) {
        let s = Shared::default();
        let Json(reply) = create(
            s.clone(),
            Create {
                name: "Jazz".into(),
                minutes: 15,
                nickname: "Ada".into(),
            },
            false,
        )
        .unwrap();
        let mut h = HeaderMap::new();
        h.insert(
            "authorization",
            format!("Bearer {}", reply["token"].as_str().unwrap())
                .parse()
                .unwrap(),
        );
        (s, reply["code"].as_str().unwrap().into(), h)
    }
    fn song() -> Song {
        Song {
            title: "Intro".into(),
            artist: "The xx".into(),
            cover: 2,
        }
    }
    #[tokio::test]
    async fn ordine_senza_identificatori() {
        let (s, code, viewer) = setup();
        let join_user = |name: &str| {
            join(
                State(s.clone()),
                Path(code.clone()),
                Json(Join {
                    nickname: name.into(),
                }),
            )
        };
        let a = join_user("A").await.unwrap().0;
        let b = join_user("B").await.unwrap().0;
        let share = |user: &Value, title: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(
                "authorization",
                format!("Bearer {}", user["token"].as_str().unwrap())
                    .parse()
                    .unwrap(),
            );
            let track = Song {
                title: title.into(),
                ..song()
            };
            run(s.clone(), headers, Action::Manual(Some(track)))
                .unwrap()
                .0
        };
        let list = || run(s.clone(), viewer.clone(), Action::View).unwrap().0["songs"].clone();
        share(&b, "First");
        share(&a, "Second");
        share(&b, "First");
        let initial = list();
        assert_eq!(initial[0]["title"], "First");
        assert_eq!(initial[1]["title"], "Second");
        assert_eq!(list(), initial);
        share(&b, "Third");
        let changed = list();
        assert_eq!(changed[0], initial[1]);
        assert_eq!(changed[1]["title"], "Third");
        assert_ne!(changed[1]["ref"], initial[0]["ref"]);
    }
    #[test]
    fn durata_manuale_e_rinnovo_esplicito() {
        let (s, code, h) = setup();
        let act = |a| run(s.clone(), h.clone(), a).unwrap().0;
        let age = |seconds| {
            s.lock()
                .unwrap()
                .get_mut(&code)
                .unwrap()
                .members
                .values_mut()
                .next()
                .unwrap()
                .last_update = Some(Instant::now() - Duration::from_secs(seconds));
        };
        act(Action::Manual(Some(song())));
        age(890);
        assert!(act(Action::View)["me"]["song"].is_object());
        act(Action::Manual(Some(song())));
        assert!(
            s.lock().unwrap()[&code]
                .members
                .values()
                .next()
                .unwrap()
                .last_update
                .unwrap()
                .elapsed()
                < Duration::from_secs(10)
        );
        age(900);
        assert!(act(Action::Reopen)["me"]["song"].is_null());
        assert_eq!(s.lock().unwrap()[&code].sharers, 1);
    }
    #[tokio::test]
    async fn scadenza_blocca_tutte_le_azioni() {
        let (s, code, h) = setup();
        let Json(pin) = run(s.clone(), h.clone(), Action::Link).unwrap();
        s.lock().unwrap().get_mut(&code).unwrap().deadline = Instant::now();
        for action in [
            Action::View,
            Action::Return("old".into()),
            Action::Withdraw("old".into()),
            Action::Reopen,
            Action::Leave,
            Action::Link,
            Action::Manual(None),
            Action::Manual(Some(song())),
        ] {
            assert_eq!(run(s.clone(), h.clone(), action).unwrap_err(), CLOSED);
        }
        assert_eq!(
            pair(
                State(s.clone()),
                Json(Pair {
                    code: pin["code"].as_str().unwrap().into()
                })
            )
            .await
            .unwrap_err(),
            CLOSED
        );
        assert_eq!(
            join(
                State(s),
                Path(code),
                Json(Join {
                    nickname: "Joe".into()
                })
            )
            .await
            .unwrap_err(),
            CLOSED
        );
    }
    #[test]
    fn aggregati_distinti_e_riapertura() {
        let (s, code, h) = setup();
        let act = |a| run(s.clone(), h.clone(), a).unwrap().0;
        act(Action::Reopen);
        s.lock()
            .unwrap()
            .get_mut(&code)
            .unwrap()
            .members
            .values_mut()
            .next()
            .unwrap()
            .joined = Some(Instant::now() - Duration::from_secs(1800));
        act(Action::View);
        assert_eq!(s.lock().unwrap()[&code].returns, 0);
        for _ in 0..2 {
            act(Action::Reopen);
            act(Action::Manual(Some(song())));
        }
        assert_eq!(
            act(Action::View)["totals"],
            json!({"participants":1,"sharers":1,"returns":1,"senders":0,"pairs":0})
        );
        act(Action::Leave);
        let rooms = s.lock().unwrap();
        assert_eq!((rooms[&code].returns, rooms[&code].sharers), (1, 1));
    }
    #[tokio::test]
    async fn telefono_scaduto_e_pausa() {
        let (s, code, h) = setup();
        let Json(pin) = run(s.clone(), h.clone(), Action::Link).unwrap();
        let Json(reply) = pair(
            State(s.clone()),
            Json(Pair {
                code: pin["code"].as_str().unwrap().into(),
            }),
        )
        .await
        .unwrap();
        let mut phone = HeaderMap::new();
        phone.insert(
            "authorization",
            format!("Bearer {}", reply["token"].as_str().unwrap())
                .parse()
                .unwrap(),
        );
        let play = |a| {
            run(s.clone(), phone.clone(), Action::Playback(a))
                .unwrap()
                .0
        };
        let view = || run(s.clone(), h.clone(), Action::View).unwrap().0;
        play(Some(song()));
        assert_eq!(view()["me"]["song"]["title"], "Intro");
        play(None);
        assert!(view()["me"]["song"].is_null());
        play(Some(song()));
        s.lock()
            .unwrap()
            .get_mut(&code)
            .unwrap()
            .members
            .values_mut()
            .next()
            .unwrap()
            .last_update = Some(Instant::now() - Duration::from_secs(12));
        assert!(view()["me"]["song"].is_null());
        s.lock().unwrap().get_mut(&code).unwrap().deadline = Instant::now();
        assert_eq!(
            run(s, phone, Action::Playback(Some(song()))).unwrap_err(),
            CLOSED
        );
    }
}
