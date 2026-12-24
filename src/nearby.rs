use crate::playback::{Device, Devices, Song, Table, device, valid};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

const RANGE: f64 = 100.0;
// Phones report their position only while VYBE is on screen.
const PLACE_TTL: Duration = Duration::from_secs(10 * 60);
const SHOWN: usize = 60;
const TEXT: usize = 280;
const MESSAGES: usize = 50;

// Kept in memory and never sent back, not even as a distance.
#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    lat: f64,
    lon: f64,
}

impl Place {
    fn valid(&self) -> bool {
        self.lat.abs() <= 90.0 && self.lon.abs() <= 180.0
    }

    fn meters(&self, other: &Place) -> f64 {
        let (a, b) = (self.lat.to_radians(), other.lat.to_radians());
        let lat = ((b - a) / 2.0).sin().powi(2);
        let lon = ((other.lon - self.lon).to_radians() / 2.0).sin().powi(2);
        2.0 * 6_371_000.0 * (lat + a.cos() * b.cos() * lon).sqrt().min(1.0).asin()
    }
}

// Declared from weakest to strongest: the order drives the ranking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
enum Match {
    None,
    Recent,
    Artist,
    Song,
}

/// Single credited artists, so that a featuring still matches.
pub fn artists(credit: &str) -> Vec<String> {
    let mut text = credit.to_lowercase();
    for separator in [" feat. ", " feat ", " ft. ", " ft ", " & ", ", "] {
        text = text.replace(separator, ";");
    }
    text.split(';')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(String::from)
        .collect()
}

// "Song - Remastered 2011" and "Song (Live)" count as "Song".
fn title(raw: &str) -> String {
    let text = raw.to_lowercase();
    let end = [" (", " [", " - "]
        .iter()
        .filter_map(|mark| text.find(mark))
        .min()
        .unwrap_or(text.len());
    text[..end].trim().into()
}

// Uses only the viewer's own history, so nobody else's past listens leak.
fn compare(mine: Option<&Song>, recent: &VecDeque<String>, theirs: &Song) -> Match {
    let credits = artists(&theirs.artist);
    if let Some(song) = mine
        && artists(&song.artist).iter().any(|a| credits.contains(a))
    {
        return if title(&song.title) == title(&theirs.title) {
            Match::Song
        } else {
            Match::Artist
        };
    }
    if credits.iter().any(|a| recent.contains(a)) {
        Match::Recent
    } else {
        Match::None
    }
}

/// What links two people, keyed by their handles in ascending order.
pub type Bonds = HashMap<(u64, u64), Bond>;

#[derive(Default)]
pub struct Bond {
    messages: VecDeque<(u64, String)>,
    total: u64,
    // Both have written: the chat is open and nicknames are visible.
    open: bool,
    ignored: bool,
    blocked: bool,
}

fn pair(a: u64, b: u64) -> (u64, u64) {
    (a.min(b), a.max(b))
}

#[derive(Serialize)]
struct Around {
    // False without a fresh position or while sharing is paused.
    visible: bool,
    people: Vec<Person>,
    chats: Vec<Chat>,
}

#[derive(Serialize)]
struct Person {
    person: u64,
    avatar: u8,
    title: String,
    artist: String,
    #[serde(rename = "match")]
    affinity: Match,
}

#[derive(Serialize)]
struct Chat {
    person: u64,
    avatar: u8,
    name: Option<String>,
    total: u64,
    messages: Vec<Message>,
}

#[derive(Serialize)]
struct Message {
    mine: bool,
    text: String,
}

impl Table {
    fn person(&self, id: &Device) -> Result<u64, StatusCode> {
        self.devices
            .get(id)
            .map(|p| p.person)
            .ok_or(StatusCode::NOT_FOUND)
    }

    fn people(&mut self, id: &Device, now: Instant) -> Option<Vec<Person>> {
        let near = |place: Option<(Place, Instant)>| {
            place.and_then(|(p, at)| (now.duration_since(at) < PLACE_TTL).then_some(p))
        };
        let viewer = self.devices.get_mut(id)?;
        let me = viewer.person;
        let here = near(viewer.place)?;
        let mine = viewer.current(now).song.clone();
        let recent = viewer.recent.clone();
        let mut found: Vec<_> = self
            .devices
            .values_mut()
            .filter(|p| p.person != me)
            .filter(|p| near(p.place).is_some_and(|there| here.meters(&there) <= RANGE))
            .filter(|p| {
                self.bonds
                    .get(&pair(me, p.person))
                    .is_none_or(|b| !b.blocked)
            })
            .filter_map(|p| {
                let (person, listen) = (p.person, p.listen);
                let update = p.current(now);
                let song = update.song.as_ref()?;
                let person = Person {
                    person,
                    avatar: update.avatar,
                    title: song.title.clone(),
                    artist: song.artist.clone(),
                    affinity: compare(mine.as_ref(), &recent, song),
                };
                Some((listen, person))
            })
            .collect();
        found.sort_by_key(|(listen, p)| Reverse((p.affinity, *listen)));
        found.truncate(SHOWN);
        Some(found.into_iter().map(|(_, p)| p).collect())
    }

    fn chats(&self, me: u64) -> Vec<Chat> {
        let mut chats: Vec<_> = self
            .devices
            .values()
            .filter_map(|p| {
                let bond = self.bonds.get(&pair(me, p.person))?;
                let (author, _) = bond.messages.back()?;
                if bond.blocked || (bond.ignored && *author != me) {
                    return None;
                }
                Some(Chat {
                    person: p.person,
                    avatar: p.update.avatar,
                    name: bond.open.then(|| p.update.name.clone()),
                    total: bond.total,
                    messages: bond
                        .messages
                        .iter()
                        .map(|(author, text)| Message {
                            mine: *author == me,
                            text: text.clone(),
                        })
                        .collect(),
                })
            })
            .collect();
        // Notes waiting for an answer first, then a stable order.
        chats.sort_by_key(|c| (c.name.is_some(), Reverse(c.person)));
        chats
    }

    fn around(
        &mut self,
        id: &Device,
        place: Option<Place>,
        now: Instant,
    ) -> Result<Around, StatusCode> {
        let me = self.person(id)?;
        if let Some(phone) = self.devices.get_mut(id)
            && phone.update.sharing
            && let Some(place) = place
        {
            phone.place = Some((place, now));
        }
        let people = self.people(id, now);
        Ok(Around {
            visible: people.is_some(),
            people: people.unwrap_or_default(),
            chats: self.chats(me),
        })
    }

    // The first note needs both people in range; afterwards distance does not matter.
    fn write(
        &mut self,
        id: &Device,
        to: u64,
        text: String,
        now: Instant,
    ) -> Result<(), StatusCode> {
        let me = self.person(id)?;
        let known = self
            .bonds
            .get(&pair(me, to))
            .is_some_and(|b| !b.blocked && !b.messages.is_empty());
        if !known
            && !self
                .people(id, now)
                .is_some_and(|people| people.iter().any(|p| p.person == to))
        {
            return Err(StatusCode::NOT_FOUND);
        }
        let bond = self.bonds.entry(pair(me, to)).or_default();
        if !bond.open && bond.messages.iter().any(|(author, _)| *author == me) {
            return Err(StatusCode::CONFLICT);
        }
        bond.open |= !bond.messages.is_empty();
        bond.ignored = false;
        bond.total += 1;
        bond.messages.push_back((me, text));
        if bond.messages.len() > MESSAGES {
            bond.messages.pop_front();
        }
        Ok(())
    }

    fn ignore(&mut self, id: &Device, other: u64) -> Result<(), StatusCode> {
        let me = self.person(id)?;
        let bond = self
            .bonds
            .get_mut(&pair(me, other))
            .filter(|b| {
                !b.open
                    && b.messages
                        .back()
                        .is_some_and(|(author, _)| *author == other)
            })
            .ok_or(StatusCode::NOT_FOUND)?;
        bond.ignored = true;
        Ok(())
    }

    fn block(&mut self, id: &Device, other: u64) -> Result<(), StatusCode> {
        let me = self.person(id)?;
        if other == me || !self.devices.values().any(|p| p.person == other) {
            return Err(StatusCode::NOT_FOUND);
        }
        *self.bonds.entry(pair(me, other)).or_default() = Bond {
            blocked: true,
            ..Bond::default()
        };
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    place: Option<Place>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Note {
    text: String,
}

async fn around(
    State(devices): State<Devices>,
    headers: HeaderMap,
    Json(look): Json<Look>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let id = device(&headers)?;
    if look.place.is_some_and(|p| !p.valid()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut table = devices.lock().unwrap();
    let around = table.around(&id, look.place, Instant::now())?;
    Ok(Json(serde_json::json!(around)))
}

async fn note(
    State(devices): State<Devices>,
    Path(person): Path<u64>,
    headers: HeaderMap,
    Json(note): Json<Note>,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    if !valid(&note.text, TEXT) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut table = devices.lock().unwrap();
    table.write(&id, person, note.text, Instant::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ignore(
    State(devices): State<Devices>,
    Path(person): Path<u64>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    devices.lock().unwrap().ignore(&id, person)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn block(
    State(devices): State<Devices>,
    Path(person): Path<u64>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    devices.lock().unwrap().block(&id, person)?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn routes(devices: Devices) -> Router {
    Router::new()
        .route("/api/me/nearby", post(around))
        .route("/api/people/{person}/note", post(note))
        .route("/api/people/{person}/ignore", post(ignore))
        .route("/api/people/{person}/block", post(block))
        .with_state(devices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::Update;
    use serde_json::json;

    const HERE: Place = Place {
        lat: 45.4642,
        lon: 9.19,
    };

    fn north(meters: f64) -> Option<Place> {
        Some(Place {
            lat: HERE.lat + meters / 111_195.0,
            ..HERE
        })
    }

    fn update(title: &str, artist: &str) -> Update {
        serde_json::from_value(json!({"name":"Echo","avatar":1,"adult":true,"sharing":true,
            "song":{"title":title,"artist":artist}}))
        .unwrap()
    }

    fn paused() -> Update {
        serde_json::from_value(
            json!({"name":"Echo","avatar":1,"adult":true,"sharing":false,"song":null}),
        )
        .unwrap()
    }

    // Phones 1, 2, 3… in the same place, each with its own song.
    fn crowd(songs: &[(&str, &str)], now: Instant) -> Table {
        let mut table = Table::default();
        for (i, (title, artist)) in songs.iter().enumerate() {
            let id = [i as u8 + 1; 32];
            table.store(id, update(title, artist), now).unwrap();
            table.around(&id, Some(HERE), now).unwrap();
        }
        table
    }

    fn seen(table: &mut Table, id: u8, now: Instant) -> Vec<(u64, Match)> {
        let around = table.around(&[id; 32], None, now).unwrap();
        around
            .people
            .iter()
            .map(|p| (p.person, p.affinity))
            .collect()
    }

    #[test]
    fn affinity_ranks_but_never_hides() {
        let now = Instant::now();
        let mut table = crowd(
            &[
                ("Hyperballad", "Björk"),
                ("Intro - Remastered 2011", "The xx feat. M83"),
                ("Outro", "M83"),
                ("Army of Me", "Björk"),
                ("La cura", "Franco Battiato"),
            ],
            now,
        );
        // Phone 1 moves on from Björk, who stays among its recent artists.
        table
            .store([1; 32], update("Intro", "the xx"), now)
            .unwrap();
        assert_eq!(
            seen(&mut table, 1, now),
            [
                (2, Match::Song),
                (4, Match::Recent),
                (5, Match::None),
                (3, Match::None)
            ]
        );
        table.store([1; 32], update("Wait", "M83"), now).unwrap();
        assert_eq!(
            seen(&mut table, 1, now)[..2],
            [(3, Match::Artist), (2, Match::Artist)]
        );
    }

    #[test]
    fn only_within_range_fresh_and_sharing() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        for (meters, count) in [(95.0, 1), (105.0, 0), (0.0, 1)] {
            table.around(&[2; 32], north(meters), now).unwrap();
            assert_eq!(seen(&mut table, 1, now).len(), count, "{meters} m");
            assert_eq!(seen(&mut table, 2, now).len(), count, "{meters} m");
        }
        // Pausing drops the position: nobody is seen without being visible.
        table.store([2; 32], paused(), now).unwrap();
        assert!(seen(&mut table, 1, now).is_empty());
        assert!(!table.around(&[2; 32], Some(HERE), now).unwrap().visible);
        let later = now + PLACE_TTL;
        table.store([2; 32], update("Two", "B"), later).unwrap();
        table.around(&[2; 32], Some(HERE), later).unwrap();
        assert!(!table.around(&[1; 32], None, later).unwrap().visible);
    }

    #[test]
    fn note_then_reply_opens_the_chat() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        table.write(&a, 2, "Ciao".into(), now).unwrap();
        assert_eq!(
            table.write(&a, 2, "Ehi".into(), now),
            Err(StatusCode::CONFLICT)
        );
        let chat = &table.chats(2)[0];
        assert!(chat.name.is_none() && !chat.messages[0].mine);
        // Ignoring is silent for the sender, and can still turn into a reply.
        table.ignore(&b, 1).unwrap();
        assert!(table.chats(2).is_empty());
        assert_eq!(table.chats(1).len(), 1);
        table.around(&b, north(500.0), now).unwrap();
        table.write(&b, 1, "Eccomi".into(), now).unwrap();
        table.write(&a, 2, "Bello".into(), now).unwrap();
        for person in [1, 2] {
            let chat = &table.chats(person)[0];
            assert_eq!(chat.name.as_deref(), Some("Echo"));
            assert_eq!(chat.messages.len(), 3);
        }
        for _ in 0..MESSAGES {
            table.write(&a, 2, "Ancora".into(), now).unwrap();
        }
        assert_eq!(table.chats(1)[0].messages.len(), MESSAGES);
    }

    #[test]
    fn first_note_needs_range_and_block_hides_both() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        let missing = Err(StatusCode::NOT_FOUND);
        table.around(&b, north(500.0), now).unwrap();
        assert_eq!(table.write(&a, 2, "Ciao".into(), now), missing);
        assert_eq!(table.write(&a, 1, "Io".into(), now), missing);
        table.around(&b, Some(HERE), now).unwrap();
        table.write(&a, 2, "Ciao".into(), now).unwrap();
        table.block(&b, 1).unwrap();
        for person in [1, 2] {
            assert!(seen(&mut table, person, now).is_empty());
            assert!(table.chats(person.into()).is_empty());
        }
        assert_eq!(table.write(&a, 2, "Ehi".into(), now), missing);
        assert_eq!(table.block(&a, 1), missing);
        assert_eq!(table.block(&a, 99), missing);
    }

    #[test]
    fn forgotten_phones_take_their_chats_along() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        table.write(&[1; 32], 2, "Ciao".into(), now).unwrap();
        let tomorrow = now + Duration::from_secs(24 * 60 * 60);
        table.store([1; 32], update("One", "A"), tomorrow).unwrap();
        assert!(table.bonds.is_empty());
    }
}
