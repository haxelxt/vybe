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
    // Who wrote a note still without an answer. Survives their own block, so
    // that blocking and unblocking does not allow a second note.
    waiting: Option<u64>,
    // At most one per side: each person can only lift their own.
    blocks: Vec<Block>,
}

// Only what the blocker could already see, to recognise the person later.
struct Block {
    by: u64,
    avatar: u8,
    name: Option<String>,
    song: Option<Song>,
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
    blocked: Vec<Blocked>,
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
struct Blocked {
    person: u64,
    avatar: u8,
    name: Option<String>,
    song: Option<Song>,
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
                    .is_none_or(|b| b.blocks.is_empty())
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
                if !bond.blocks.is_empty() || (bond.ignored && *author != me) {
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

    fn blocked(&self, me: u64) -> Vec<Blocked> {
        let mut blocked: Vec<_> = self
            .bonds
            .iter()
            .filter_map(|((a, b), bond)| {
                let block = bond.blocks.iter().find(|block| block.by == me)?;
                Some(Blocked {
                    person: if *a == me { *b } else { *a },
                    avatar: block.avatar,
                    name: block.name.clone(),
                    song: block.song.clone(),
                })
            })
            .collect();
        blocked.sort_by_key(|b| b.person);
        blocked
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
            blocked: self.blocked(me),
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
            .is_some_and(|b| b.blocks.is_empty() && !b.messages.is_empty());
        if !known
            && !self
                .people(id, now)
                .is_some_and(|people| people.iter().any(|p| p.person == to))
        {
            return Err(StatusCode::NOT_FOUND);
        }
        let bond = self.bonds.entry(pair(me, to)).or_default();
        if bond.waiting == Some(me) {
            return Err(StatusCode::CONFLICT);
        }
        bond.open |= !bond.messages.is_empty();
        bond.waiting = (!bond.open).then_some(me);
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

    fn block(&mut self, id: &Device, other: u64, now: Instant) -> Result<(), StatusCode> {
        let me = self.person(id)?;
        let (avatar, name) = self
            .devices
            .values()
            .find(|p| p.person == other && other != me)
            .map(|p| (p.update.avatar, p.update.name.clone()))
            .ok_or(StatusCode::NOT_FOUND)?;
        let song = self
            .people(id, now)
            .into_iter()
            .flatten()
            .find(|p| p.person == other)
            .map(|p| Song {
                title: p.title,
                artist: p.artist,
            });
        let bond = self.bonds.entry(pair(me, other)).or_default();
        if bond.blocks.iter().any(|block| block.by == me) {
            return Ok(());
        }
        let block = Block {
            by: me,
            avatar,
            name: bond.open.then_some(name),
            song,
        };
        let mut blocks = std::mem::take(&mut bond.blocks);
        blocks.push(block);
        *bond = Bond {
            waiting: bond.waiting.filter(|author| *author == me),
            blocks,
            ..Bond::default()
        };
        Ok(())
    }

    // The deleted conversation does not come back.
    fn unblock(&mut self, id: &Device, other: u64) -> Result<(), StatusCode> {
        let me = self.person(id)?;
        let key = pair(me, other);
        let bond = self.bonds.get_mut(&key).ok_or(StatusCode::NOT_FOUND)?;
        let mine = bond
            .blocks
            .iter()
            .position(|block| block.by == me)
            .ok_or(StatusCode::NOT_FOUND)?;
        bond.blocks.remove(mine);
        if bond.blocks.is_empty() && bond.waiting.is_none() {
            self.bonds.remove(&key);
        }
        Ok(())
    }

    // Blocks the person and returns the line for whoever runs the server.
    fn report(
        &mut self,
        id: &Device,
        other: u64,
        reason: Reason,
        now: Instant,
    ) -> Result<String, StatusCode> {
        let me = self.person(id)?;
        // Read before the block deletes the conversation.
        let last = self.bonds.get(&pair(me, other)).and_then(|bond| {
            let (_, text) = bond.messages.iter().rfind(|(author, _)| *author == other)?;
            Some(text.clone())
        });
        self.block(id, other, now)?;
        let name = self
            .devices
            .values()
            .find(|p| p.person == other)
            .map_or("", |p| &p.update.name);
        let last = last.map_or("nessuno".into(), |text| format!("{text:?}"));
        Ok(format!(
            "SEGNALAZIONE  {}  |  persona {other} {name:?}  |  da persona {me}  |  ultimo messaggio: {last}",
            reason.label()
        ))
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Reason {
    Harassment,
    Spam,
    Minor,
    Other,
}

impl Reason {
    fn label(self) -> &'static str {
        match self {
            Reason::Harassment => "molestie o minacce",
            Reason::Spam => "spam o truffa",
            Reason::Minor => "sembra minorenne",
            Reason::Other => "altro",
        }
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    reason: Reason,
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
    devices.lock().unwrap().block(&id, person, Instant::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn unblock(
    State(devices): State<Devices>,
    Path(person): Path<u64>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    devices.lock().unwrap().unblock(&id, person)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn report(
    State(devices): State<Devices>,
    Path(person): Path<u64>,
    headers: HeaderMap,
    Json(report): Json<Report>,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    let line = devices
        .lock()
        .unwrap()
        .report(&id, person, report.reason, Instant::now())?;
    println!("{line}");
    Ok(StatusCode::NO_CONTENT)
}

pub fn routes(devices: Devices) -> Router {
    Router::new()
        .route("/api/me/nearby", post(around))
        .route("/api/people/{person}/note", post(note))
        .route("/api/people/{person}/ignore", post(ignore))
        .route("/api/people/{person}/block", post(block))
        .route("/api/people/{person}/unblock", post(unblock))
        .route("/api/people/{person}/report", post(report))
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
        table.block(&b, 1, now).unwrap();
        for person in [1, 2] {
            assert!(seen(&mut table, person, now).is_empty());
            assert!(table.chats(person.into()).is_empty());
        }
        assert_eq!(table.write(&a, 2, "Ehi".into(), now), missing);
        assert_eq!(table.block(&a, 1, now), missing);
        assert_eq!(table.block(&a, 99, now), missing);
    }

    #[test]
    fn only_the_blocker_unblocks() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        table.block(&a, 2, now).unwrap();
        table.block(&a, 2, now).unwrap();
        let blocked = table.blocked(1);
        assert_eq!(blocked.len(), 1);
        assert_eq!((blocked[0].person, blocked[0].avatar), (2, 1));
        assert!(blocked[0].name.is_none());
        assert_eq!(blocked[0].song.as_ref().unwrap().title, "Two");
        // The other side is not told, and cannot lift it.
        assert!(table.blocked(2).is_empty());
        assert_eq!(table.unblock(&b, 1), Err(StatusCode::NOT_FOUND));
        // With both blocks in place, one is not enough.
        table.block(&b, 1, now).unwrap();
        table.unblock(&a, 2).unwrap();
        assert!(seen(&mut table, 1, now).is_empty());
        table.unblock(&b, 1).unwrap();
        assert_eq!(seen(&mut table, 1, now).len(), 1);
        assert!(table.bonds.is_empty());
    }

    #[test]
    fn unblocking_does_not_allow_a_second_note() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        table.write(&a, 2, "Ciao".into(), now).unwrap();
        table.ignore(&b, 1).unwrap();
        table.block(&a, 2, now).unwrap();
        table.unblock(&a, 2).unwrap();
        assert_eq!(
            table.write(&a, 2, "Ehi".into(), now),
            Err(StatusCode::CONFLICT)
        );
        // The other person can still start over, and be answered.
        table.write(&b, 1, "Ciao".into(), now).unwrap();
        assert!(table.chats(1)[0].name.is_none());
        table.write(&a, 2, "Eccomi".into(), now).unwrap();
        assert!(table.chats(1)[0].name.is_some());
        // Whoever unblocks the author of a note lets them write again.
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        table.write(&a, 2, "Ciao".into(), now).unwrap();
        table.block(&b, 1, now).unwrap();
        table.unblock(&b, 1).unwrap();
        table.write(&a, 2, "Ehi".into(), now).unwrap();
    }

    #[test]
    fn report_blocks_and_quotes_only_the_reported() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        table.write(&a, 2, "Ciao".into(), now).unwrap();
        table.write(&b, 1, "Offesa".into(), now).unwrap();
        table.write(&a, 2, "Privato".into(), now).unwrap();
        let line = table.report(&a, 2, Reason::Harassment, now).unwrap();
        for part in [
            "molestie",
            "persona 2 \"Echo\"",
            "da persona 1",
            "\"Offesa\"",
        ] {
            assert!(line.contains(part), "{line}");
        }
        assert!(!line.contains("Privato"));
        assert!(table.chats(1).is_empty() && seen(&mut table, 2, now).is_empty());
        assert_eq!(table.blocked(1)[0].name.as_deref(), Some("Echo"));
        assert!(table.report(&a, 1, Reason::Spam, now).is_err());
        assert!(table.report(&a, 99, Reason::Spam, now).is_err());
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
