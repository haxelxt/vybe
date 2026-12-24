use crate::grid::{Cell, Trail};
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
    time::Instant,
};

const SHOWN: usize = 60;
const TEXT: usize = 280;
const MESSAGES: usize = 50;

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

/// How a viewer refers to somebody they met: random, and different for every viewer.
pub struct Contact {
    pub handle: String,
    // Only to keep lists in a stable order.
    since: u64,
}

fn random() -> String {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).expect("Nessuna fonte di numeri casuali");
    hex(&bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What links two people, keyed by their devices in ascending order.
pub type Bonds = HashMap<(Device, Device), Bond>;

#[derive(Default)]
pub struct Bond {
    messages: VecDeque<(Device, String)>,
    total: u64,
    // Both have written: the chat is open and nicknames are visible.
    open: bool,
    ignored: bool,
    // Who wrote a note still without an answer. Survives their own block, so
    // that blocking and unblocking does not allow a second note.
    waiting: Option<Device>,
    // At most one per side: each person can only lift their own.
    blocks: Vec<Block>,
}

// Only what the blocker could already see, to recognise the person later.
struct Block {
    by: Device,
    avatar: u8,
    name: Option<String>,
    song: Option<Song>,
}

fn pair(a: &Device, b: &Device) -> (Device, Device) {
    (*a.min(b), *a.max(b))
}

#[derive(Serialize)]
struct Around {
    // False without a fresh position or while sharing is paused.
    visible: bool,
    people: Vec<Person>,
    chats: Vec<Chat>,
    blocked: Vec<Blocked>,
}

// Somebody in range, before the viewer gets a handle for them.
struct Near {
    id: Device,
    avatar: u8,
    song: Song,
    affinity: Match,
}

#[derive(Serialize)]
struct Person {
    person: String,
    avatar: u8,
    title: String,
    artist: String,
    #[serde(rename = "match")]
    affinity: Match,
}

#[derive(Serialize)]
struct Chat {
    person: String,
    avatar: u8,
    name: Option<String>,
    total: u64,
    messages: Vec<Message>,
}

#[derive(Serialize)]
struct Blocked {
    person: String,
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
    // From here on the viewer can name, block and report the other person.
    fn meet(&mut self, viewer: &Device, other: Device) -> String {
        let Some(viewer) = self.devices.get_mut(viewer) else {
            return String::new();
        };
        let contact = viewer.met.entry(other).or_insert_with(|| {
            self.meetings += 1;
            Contact {
                handle: random(),
                since: self.meetings,
            }
        });
        contact.handle.clone()
    }

    // Only among the viewer's own: somebody else's handle is worth nothing.
    fn find(&mut self, id: &Device, handle: &str, now: Instant) -> Result<Device, StatusCode> {
        let met = &self.enter(id, now)?.met;
        met.iter()
            .find(|(_, contact)| contact.handle == handle)
            .map(|(other, _)| *other)
            .ok_or(StatusCode::NOT_FOUND)
    }

    /// Takes a phone off the grid, before its trail changes or goes away.
    pub fn hide(&mut self, id: &Device) {
        let Some(trail) = self.devices.get_mut(id).and_then(|p| p.trail.as_mut()) else {
            return;
        };
        if std::mem::take(&mut trail.shown)
            && let Some(people) = self.cells.get_mut(&trail.cell)
        {
            people.remove(id);
            if people.is_empty() {
                self.cells.remove(&trail.cell);
            }
        }
    }

    // An impossible move changes nothing, not even how long the old cell lasts.
    fn settle(&mut self, id: &Device, cell: Cell, now: Instant) {
        let old = self.devices.get(id).and_then(|p| p.trail);
        let next = match old {
            Some(trail) => trail.follow(cell, now),
            None => Some(Trail::new(cell, now)),
        };
        if next.is_none() {
            return;
        }
        self.hide(id);
        if let Some(phone) = self.devices.get_mut(id) {
            phone.trail = next;
            self.cells.entry(cell).or_default().insert(*id);
        }
    }

    fn people(&mut self, me: &Device, now: Instant) -> Option<Vec<Near>> {
        let viewer = self.devices.get_mut(me)?;
        let here = viewer.trail.filter(|t| t.fresh(now))?.cell;
        let mine = viewer.current(now).song.clone();
        let recent = viewer.recent.clone();
        let mut found: Vec<_> = here
            .around()
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .filter_map(|id| {
                let p = self.devices.get_mut(id)?;
                let listen = p.listen;
                let blocked = self
                    .bonds
                    .get(&pair(me, id))
                    .is_some_and(|b| !b.blocks.is_empty());
                if id == me || blocked || !p.trail.is_some_and(|t| t.fresh(now)) {
                    return None;
                }
                let update = p.current(now);
                let song = update.song.as_ref()?;
                let near = Near {
                    id: *id,
                    avatar: update.avatar,
                    affinity: compare(mine.as_ref(), &recent, song),
                    song: song.clone(),
                };
                Some((listen, near))
            })
            .collect();
        found.sort_by_key(|(listen, p)| Reverse((p.affinity, *listen)));
        found.truncate(SHOWN);
        Some(found.into_iter().map(|(_, p)| p).collect())
    }

    fn chats(&self, me: &Device) -> Vec<Chat> {
        let mut chats: Vec<_> = self
            .met(me)
            .filter_map(|(other, contact)| {
                let p = self.devices.get(other)?;
                let bond = self.bonds.get(&pair(me, other))?;
                let (author, _) = bond.messages.back()?;
                if !bond.blocks.is_empty() || (bond.ignored && author != me) {
                    return None;
                }
                let chat = Chat {
                    person: contact.handle.clone(),
                    avatar: p.update.avatar,
                    name: bond.open.then(|| p.update.name.clone()),
                    total: bond.total,
                    messages: bond
                        .messages
                        .iter()
                        .map(|(author, text)| Message {
                            mine: author == me,
                            text: text.clone(),
                        })
                        .collect(),
                };
                Some((contact.since, chat))
            })
            .collect();
        // Notes waiting for an answer first, then a stable order.
        chats.sort_by_key(|(since, c)| (c.name.is_some(), Reverse(*since)));
        chats.into_iter().map(|(_, chat)| chat).collect()
    }

    fn met(&self, me: &Device) -> impl Iterator<Item = (&Device, &Contact)> {
        self.devices.get(me).into_iter().flat_map(|p| &p.met)
    }

    fn blocked(&self, me: &Device) -> Vec<Blocked> {
        let mut blocked: Vec<_> = self
            .met(me)
            .filter_map(|(other, contact)| {
                let bond = self.bonds.get(&pair(me, other))?;
                let block = bond.blocks.iter().find(|block| block.by == *me)?;
                let person = Blocked {
                    person: contact.handle.clone(),
                    avatar: block.avatar,
                    name: block.name.clone(),
                    song: block.song.clone(),
                };
                Some((contact.since, person))
            })
            .collect();
        blocked.sort_by_key(|(since, _)| *since);
        blocked.into_iter().map(|(_, person)| person).collect()
    }

    fn around(
        &mut self,
        id: &Device,
        place: Option<Cell>,
        now: Instant,
    ) -> Result<Around, StatusCode> {
        self.enter(id, now)?;
        if let Some(cell) = place
            && self.devices.get(id).is_some_and(|p| p.update.sharing)
        {
            self.settle(id, cell, now);
        }
        let near = self.people(id, now);
        let visible = near.is_some();
        let people = near.into_iter().flatten().map(|p| Person {
            person: self.meet(id, p.id),
            avatar: p.avatar,
            title: p.song.title,
            artist: p.song.artist,
            affinity: p.affinity,
        });
        Ok(Around {
            visible,
            people: people.collect(),
            chats: self.chats(id),
            blocked: self.blocked(id),
        })
    }

    // The first note needs both people in range; afterwards distance does not matter.
    fn write(
        &mut self,
        id: &Device,
        to: &str,
        text: String,
        now: Instant,
    ) -> Result<(), StatusCode> {
        let to = self.find(id, to, now)?;
        let known = self
            .bonds
            .get(&pair(id, &to))
            .is_some_and(|b| b.blocks.is_empty() && !b.messages.is_empty());
        if !known
            && !self
                .people(id, now)
                .is_some_and(|people| people.iter().any(|p| p.id == to))
        {
            return Err(StatusCode::NOT_FOUND);
        }
        self.meet(&to, *id);
        let bond = self.bonds.entry(pair(id, &to)).or_default();
        if bond.waiting == Some(*id) {
            return Err(StatusCode::CONFLICT);
        }
        bond.open |= !bond.messages.is_empty();
        bond.waiting = (!bond.open).then_some(*id);
        bond.ignored = false;
        bond.total += 1;
        bond.messages.push_back((*id, text));
        if bond.messages.len() > MESSAGES {
            bond.messages.pop_front();
        }
        Ok(())
    }

    fn ignore(&mut self, id: &Device, other: &str, now: Instant) -> Result<(), StatusCode> {
        let other = self.find(id, other, now)?;
        let bond = self
            .bonds
            .get_mut(&pair(id, &other))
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

    fn block(&mut self, id: &Device, other: &str, now: Instant) -> Result<(), StatusCode> {
        let other = self.find(id, other, now)?;
        let (avatar, name) = self
            .devices
            .get(&other)
            .map(|p| (p.update.avatar, p.update.name.clone()))
            .ok_or(StatusCode::NOT_FOUND)?;
        let song = self
            .people(id, now)
            .into_iter()
            .flatten()
            .find(|p| p.id == other)
            .map(|p| p.song);
        let bond = self.bonds.entry(pair(id, &other)).or_default();
        if bond.blocks.iter().any(|block| block.by == *id) {
            return Ok(());
        }
        let block = Block {
            by: *id,
            avatar,
            name: bond.open.then_some(name),
            song,
        };
        let mut blocks = std::mem::take(&mut bond.blocks);
        blocks.push(block);
        *bond = Bond {
            waiting: bond.waiting.filter(|author| author == id),
            blocks,
            ..Bond::default()
        };
        Ok(())
    }

    // The deleted conversation does not come back.
    fn unblock(&mut self, id: &Device, other: &str, now: Instant) -> Result<(), StatusCode> {
        let key = pair(id, &self.find(id, other, now)?);
        let bond = self.bonds.get_mut(&key).ok_or(StatusCode::NOT_FOUND)?;
        let mine = bond
            .blocks
            .iter()
            .position(|block| block.by == *id)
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
        other: &str,
        reason: Reason,
        now: Instant,
    ) -> Result<String, StatusCode> {
        let person = self.find(id, other, now)?;
        // Read before the block deletes the conversation.
        let last = self.bonds.get(&pair(id, &person)).and_then(|bond| {
            let (_, text) = bond
                .messages
                .iter()
                .rfind(|(author, _)| *author == person)?;
            Some(text.clone())
        });
        self.block(id, other, now)?;
        let name = self.devices.get(&person).map_or("", |p| &p.update.name);
        let last = last.map_or("nessuno".into(), |text| format!("{text:?}"));
        // The same person has the same code whoever reports them. Clients never see it.
        let [person, me] = [&person, id].map(|id| hex(&id[..8]));
        Ok(format!(
            "SEGNALAZIONE  {}  |  persona {person} {name:?}  |  da persona {me}  |  ultimo messaggio: {last}",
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
    place: Option<Cell>,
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
    let mut table = devices.lock().unwrap();
    let around = table.around(&id, look.place, Instant::now())?;
    Ok(Json(serde_json::json!(around)))
}

async fn note(
    State(devices): State<Devices>,
    Path(person): Path<String>,
    headers: HeaderMap,
    Json(note): Json<Note>,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    if !valid(&note.text, TEXT) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut table = devices.lock().unwrap();
    table.write(&id, &person, note.text, Instant::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ignore(
    State(devices): State<Devices>,
    Path(person): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    devices
        .lock()
        .unwrap()
        .ignore(&id, &person, Instant::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn block(
    State(devices): State<Devices>,
    Path(person): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    devices
        .lock()
        .unwrap()
        .block(&id, &person, Instant::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn unblock(
    State(devices): State<Devices>,
    Path(person): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    devices
        .lock()
        .unwrap()
        .unblock(&id, &person, Instant::now())?;
    Ok(StatusCode::NO_CONTENT)
}

async fn report(
    State(devices): State<Devices>,
    Path(person): Path<String>,
    headers: HeaderMap,
    Json(report): Json<Report>,
) -> Result<StatusCode, StatusCode> {
    let id = device(&headers)?;
    let line = devices
        .lock()
        .unwrap()
        .report(&id, &person, report.reason, Instant::now())?;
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
    use crate::{grid::PLACE_TTL, playback::Update};
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use serde_json::{Value, json};
    use std::time::Duration;
    use tower::ServiceExt;

    const LAT: f64 = 45.4642;
    const LON: f64 = 9.19;

    fn spot(lat: f64, lon: f64) -> Option<Cell> {
        serde_json::from_value(json!({"lat":lat,"lon":lon})).unwrap()
    }

    fn here() -> Option<Cell> {
        north(0.0)
    }

    fn north(meters: f64) -> Option<Cell> {
        spot(LAT + meters / 111_195.0, LON)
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

    // Phones 1, 2, 3… in the same place, each with its own song. All have looked around.
    fn crowd(songs: &[(&str, &str)], now: Instant) -> Table {
        let mut table = Table::default();
        for (i, (title, artist)) in songs.iter().enumerate() {
            let id = [i as u8 + 1; 32];
            table.store(id, update(title, artist), now).unwrap();
            table.around(&id, here(), now).unwrap();
        }
        for i in 1..=songs.len() {
            table.around(&[i as u8; 32], None, now).unwrap();
        }
        table
    }

    fn seen(table: &mut Table, id: u8, now: Instant) -> Vec<(u8, Match)> {
        let around = table.around(&[id; 32], None, now).unwrap();
        around
            .people
            .iter()
            .map(|p| {
                (
                    table.find(&[id; 32], &p.person, now).unwrap()[0],
                    p.affinity,
                )
            })
            .collect()
    }

    // The handle one phone has for another, or one that means nothing.
    fn who(table: &Table, viewer: &Device, other: u8) -> String {
        let met = &table.devices[viewer].met;
        met.get(&[other; 32])
            .map_or("nobody".into(), |c| c.handle.clone())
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
    fn only_nearby_fresh_and_sharing() {
        let mut now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        // Between 100 and about 280 metres it depends on where the cells fall.
        for (meters, count) in [(99.0, 1), (300.0, 0), (0.0, 1), (-99.0, 1), (-300.0, 0)] {
            // Time to walk there: a sudden jump would be ignored.
            now += Duration::from_secs(10);
            table.around(&[2; 32], north(meters), now).unwrap();
            assert_eq!(seen(&mut table, 1, now).len(), count, "{meters} m");
            assert_eq!(seen(&mut table, 2, now).len(), count, "{meters} m");
        }
        // Pausing drops the position: nobody is seen without being visible.
        table.store([2; 32], paused(), now).unwrap();
        assert!(seen(&mut table, 1, now).is_empty());
        assert!(!table.around(&[2; 32], here(), now).unwrap().visible);
        let later = now + PLACE_TTL;
        table.store([2; 32], update("Two", "B"), later).unwrap();
        table.around(&[2; 32], here(), later).unwrap();
        assert!(!table.around(&[1; 32], None, later).unwrap().visible);
    }

    #[test]
    fn note_then_reply_opens_the_chat() {
        let mut now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        table
            .write(&a, &who(&table, &a, 2), "Ciao".into(), now)
            .unwrap();
        assert_eq!(
            table.write(&a, &who(&table, &a, 2), "Ehi".into(), now),
            Err(StatusCode::CONFLICT)
        );
        let chat = &table.chats(&[2; 32])[0];
        assert!(chat.name.is_none() && !chat.messages[0].mine);
        // Ignoring is silent for the sender, and can still turn into a reply.
        table.ignore(&b, &who(&table, &b, 1), now).unwrap();
        assert!(table.chats(&[2; 32]).is_empty());
        assert_eq!(table.chats(&[1; 32]).len(), 1);
        now += Duration::from_secs(10);
        table.around(&b, north(500.0), now).unwrap();
        assert!(seen(&mut table, 2, now).is_empty());
        table
            .write(&b, &who(&table, &b, 1), "Eccomi".into(), now)
            .unwrap();
        table
            .write(&a, &who(&table, &a, 2), "Bello".into(), now)
            .unwrap();
        for person in [1, 2] {
            let chat = &table.chats(&[person; 32])[0];
            assert_eq!(chat.name.as_deref(), Some("Echo"));
            assert_eq!(chat.messages.len(), 3);
        }
        for _ in 0..MESSAGES {
            table
                .write(&a, &who(&table, &a, 2), "Ancora".into(), now)
                .unwrap();
        }
        assert_eq!(table.chats(&[1; 32])[0].messages.len(), MESSAGES);
    }

    #[test]
    fn first_note_needs_range_and_block_hides_both() {
        let mut now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        let missing = Err(StatusCode::NOT_FOUND);
        now += Duration::from_secs(10);
        table.around(&b, north(500.0), now).unwrap();
        assert_eq!(
            table.write(&a, &who(&table, &a, 2), "Ciao".into(), now),
            missing
        );
        assert_eq!(
            table.write(&a, &who(&table, &a, 1), "Io".into(), now),
            missing
        );
        now += Duration::from_secs(10);
        table.around(&b, here(), now).unwrap();
        table
            .write(&a, &who(&table, &a, 2), "Ciao".into(), now)
            .unwrap();
        table.block(&b, &who(&table, &b, 1), now).unwrap();
        for person in [1, 2] {
            assert!(seen(&mut table, person, now).is_empty());
            assert!(table.chats(&[person; 32]).is_empty());
        }
        assert_eq!(
            table.write(&a, &who(&table, &a, 2), "Ehi".into(), now),
            missing
        );
        assert_eq!(table.block(&a, &who(&table, &a, 1), now), missing);
        assert_eq!(table.block(&a, &who(&table, &a, 99), now), missing);
    }

    #[test]
    fn only_the_blocker_unblocks() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        table.block(&a, &who(&table, &a, 2), now).unwrap();
        table.block(&a, &who(&table, &a, 2), now).unwrap();
        let blocked = table.blocked(&[1; 32]);
        assert_eq!(blocked.len(), 1);
        assert_eq!(blocked[0].person, who(&table, &a, 2));
        assert_eq!(blocked[0].avatar, 1);
        assert!(blocked[0].name.is_none());
        assert_eq!(blocked[0].song.as_ref().unwrap().title, "Two");
        // The other side is not told, and cannot lift it.
        assert!(table.blocked(&[2; 32]).is_empty());
        assert_eq!(
            table.unblock(&b, &who(&table, &b, 1), now),
            Err(StatusCode::NOT_FOUND)
        );
        // With both blocks in place, one is not enough.
        table.block(&b, &who(&table, &b, 1), now).unwrap();
        table.unblock(&a, &who(&table, &a, 2), now).unwrap();
        assert!(seen(&mut table, 1, now).is_empty());
        table.unblock(&b, &who(&table, &b, 1), now).unwrap();
        assert_eq!(seen(&mut table, 1, now).len(), 1);
        assert!(table.bonds.is_empty());
    }

    #[test]
    fn unblocking_does_not_allow_a_second_note() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        table
            .write(&a, &who(&table, &a, 2), "Ciao".into(), now)
            .unwrap();
        table.ignore(&b, &who(&table, &b, 1), now).unwrap();
        table.block(&a, &who(&table, &a, 2), now).unwrap();
        table.unblock(&a, &who(&table, &a, 2), now).unwrap();
        assert_eq!(
            table.write(&a, &who(&table, &a, 2), "Ehi".into(), now),
            Err(StatusCode::CONFLICT)
        );
        // The other person can still start over, and be answered.
        table
            .write(&b, &who(&table, &b, 1), "Ciao".into(), now)
            .unwrap();
        assert!(table.chats(&[1; 32])[0].name.is_none());
        table
            .write(&a, &who(&table, &a, 2), "Eccomi".into(), now)
            .unwrap();
        assert!(table.chats(&[1; 32])[0].name.is_some());
        // Whoever unblocks the author of a note lets them write again.
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        table
            .write(&a, &who(&table, &a, 2), "Ciao".into(), now)
            .unwrap();
        table.block(&b, &who(&table, &b, 1), now).unwrap();
        table.unblock(&b, &who(&table, &b, 1), now).unwrap();
        table
            .write(&a, &who(&table, &a, 2), "Ehi".into(), now)
            .unwrap();
    }

    #[test]
    fn report_blocks_and_quotes_only_the_reported() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        table
            .write(&a, &who(&table, &a, 2), "Ciao".into(), now)
            .unwrap();
        table
            .write(&b, &who(&table, &b, 1), "Offesa".into(), now)
            .unwrap();
        table
            .write(&a, &who(&table, &a, 2), "Privato".into(), now)
            .unwrap();
        let line = table
            .report(&a, &who(&table, &a, 2), Reason::Harassment, now)
            .unwrap();
        for part in [
            "molestie",
            "persona 0202020202020202 \"Echo\"",
            "da persona 0101010101010101",
            "\"Offesa\"",
        ] {
            assert!(line.contains(part), "{line}");
        }
        assert!(!line.contains("Privato"));
        assert!(table.chats(&[1; 32]).is_empty() && seen(&mut table, 2, now).is_empty());
        assert_eq!(table.blocked(&[1; 32])[0].name.as_deref(), Some("Echo"));
        assert!(
            table
                .report(&a, &who(&table, &a, 1), Reason::Spam, now)
                .is_err()
        );
        assert!(
            table
                .report(&a, &who(&table, &a, 99), Reason::Spam, now)
                .is_err()
        );
    }

    #[test]
    fn forgotten_phones_take_their_chats_along() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        table
            .write(&[1; 32], &who(&table, &[1; 32], 2), "Ciao".into(), now)
            .unwrap();
        let tomorrow = now + Duration::from_secs(24 * 60 * 60);
        table.store([1; 32], update("One", "A"), tomorrow).unwrap();
        assert!(table.bonds.is_empty());
    }

    #[test]
    fn using_the_app_keeps_a_paused_profile() {
        let now = Instant::now();
        let hours = |h: u64| now + Duration::from_secs(h * 60 * 60);
        let mut table = crowd(&[("One", "A"), ("Two", "B"), ("Three", "C")], now);
        let (a, b) = ([1; 32], [2; 32]);
        table
            .write(&a, &who(&table, &a, 2), "Ciao".into(), now)
            .unwrap();
        table.block(&a, &who(&table, &a, 3), now).unwrap();
        for id in 1..=3 {
            table.store([id; 32], paused(), now).unwrap();
        }
        for h in [20, 40] {
            for id in 1..=3 {
                table.around(&[id; 32], None, hours(h)).unwrap();
            }
        }
        table
            .store([4; 32], update("Four", "D"), hours(41))
            .unwrap();
        assert_eq!(table.devices.len(), 4);
        assert_eq!(
            (table.chats(&[1; 32]).len(), table.blocked(&[1; 32]).len()),
            (1, 1)
        );
        // Whoever stays silent is still forgotten.
        table.around(&a, None, hours(63)).unwrap();
        table
            .store([4; 32], update("Four", "D"), hours(65))
            .unwrap();
        assert!(table.devices.contains_key(&a) && !table.devices.contains_key(&b));
    }

    #[test]
    fn using_the_app_does_not_keep_a_song_alive() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        for (seconds, count) in [(60, 1), (99, 1), (100, 0)] {
            let later = now + Duration::from_secs(seconds);
            table.around(&[2; 32], None, later).unwrap();
            assert_eq!(seen(&mut table, 1, later).len(), count, "{seconds} s");
        }
    }

    // A hostile client moves a false position metre by metre past somebody, on
    // both axes: the edge of what it sees must not depend on where they are.
    #[test]
    fn sweeping_a_false_position_reveals_only_the_cell() {
        const METER: f64 = 1.0 / 111_195.0;
        let now = Instant::now();
        let sweep = |lat: f64, lon: f64| {
            let mut answers = Vec::new();
            for step in -400..=400 {
                let d = f64::from(step) * METER;
                for (y, x) in [(d, 0.0), (0.0, d / LAT.to_radians().cos())] {
                    let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
                    let (a, b) = ([3; 32], [4; 32]);
                    for id in [a, b] {
                        table.store(id, update("Three", "C"), now).unwrap();
                    }
                    for id in 1..=2 {
                        table.store([id; 32], paused(), now).unwrap();
                    }
                    table.around(&b, spot(lat, lon), now).unwrap();
                    let look = table.around(&a, spot(LAT + y, LON + x), now);
                    let mut answer = json!(look.unwrap());
                    // Handles are random: what matters is whom they stand for.
                    for p in answer["people"].as_array_mut().unwrap() {
                        let handle = p["person"].as_str().unwrap();
                        p["person"] = json!(table.find(&a, handle, now).unwrap());
                    }
                    answers.push(answer);
                }
            }
            answers
        };
        let target = sweep(45.4642, 9.19);
        assert!(target.iter().any(|a| a["people"] != json!([])));
        assert!(target.iter().any(|a| a["people"] == json!([])));
        // About 40 metres away, in the same cell.
        assert_eq!(spot(45.4642, 9.19), spot(45.4639, 9.1903));
        assert!(target == sweep(45.4639, 9.1903));
    }

    #[test]
    fn impossible_moves_are_ignored() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let a = [1; 32];
        // Another city, one second later: still where it was.
        let later = now + Duration::from_secs(1);
        table.around(&a, spot(41.9, 12.49), later).unwrap();
        assert_eq!(seen(&mut table, 2, later).len(), 1);
        // Small steps in the same second do not add up to a long one.
        for step in 1..=20 {
            table
                .around(&a, north(f64::from(step) * 100.0), later)
                .unwrap();
        }
        let minute = now + Duration::from_secs(60);
        table.around(&[2; 32], north(2000.0), minute).unwrap();
        assert!(seen(&mut table, 2, minute).is_empty());
        // The same distance is fine once there was time to cover it.
        table.around(&a, north(2000.0), minute).unwrap();
        assert_eq!(seen(&mut table, 2, minute).len(), 1);
    }

    #[test]
    fn pausing_does_not_allow_a_jump() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        table.store([2; 32], paused(), now).unwrap();
        table.store([2; 32], update("Two", "B"), now).unwrap();
        let around = table.around(&[2; 32], spot(41.9, 12.49), now).unwrap();
        assert!(!around.visible && around.people.is_empty());
        assert!(seen(&mut table, 1, now).is_empty());
        assert!(table.around(&[2; 32], here(), now).unwrap().visible);
        assert_eq!(seen(&mut table, 1, now).len(), 1);
    }

    #[test]
    fn the_grid_follows_moves_pauses_and_expiry() {
        let now = Instant::now();
        let after = |s: u64| now + Duration::from_secs(s);
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        assert_eq!(
            (table.cells.len(), table.cells[&here().unwrap()].len()),
            (1, 2)
        );
        table.around(&a, north(500.0), after(10)).unwrap();
        assert_eq!(table.cells.len(), 2);
        table.store(a, paused(), after(10)).unwrap();
        assert_eq!(table.cells.len(), 1);
        // The hidden cell is only kept for an hour, to tell a jump.
        table.store(b, update("Two", "B"), after(3609)).unwrap();
        assert!(table.cells.is_empty() && table.devices[&a].trail.is_some());
        table.store(b, update("Two", "B"), after(3610)).unwrap();
        assert!(table.devices[&a].trail.is_none() && table.devices[&b].trail.is_none());
    }

    #[test]
    fn only_people_met_can_be_blocked_or_reported() {
        let now = Instant::now();
        let missing = StatusCode::NOT_FOUND;
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b, far) = ([1; 32], [2; 32], [3; 32]);
        table.store(far, update("Three", "C"), now).unwrap();
        table.around(&far, spot(41.9, 12.49), now).unwrap();
        assert_eq!(table.block(&a, &who(&table, &a, 3), now), Err(missing));
        assert_eq!(
            table.report(&a, &who(&table, &a, 3), Reason::Spam, now),
            Err(missing)
        );
        assert!(table.blocked(&[1; 32]).is_empty());
        // Phone 4 sees phone 1 before being seen back: only one's own list counts.
        table.store([4; 32], update("Four", "D"), now).unwrap();
        table.around(&[4; 32], here(), now).unwrap();
        assert_eq!(table.block(&a, &who(&table, &a, 4), now), Err(missing));
        assert_eq!(seen(&mut table, 1, now).len(), 2);
        table.block(&a, &who(&table, &a, 4), now).unwrap();
        // Seen once, then gone.
        let later = now + Duration::from_secs(60);
        table.around(&b, north(2000.0), later).unwrap();
        assert!(seen(&mut table, 1, later).is_empty());
        table.block(&a, &who(&table, &a, 2), later).unwrap();
        table.unblock(&a, &who(&table, &a, 2), later).unwrap();
        table
            .report(&a, &who(&table, &a, 2), Reason::Spam, later)
            .unwrap();
        // A note is enough, even from somebody who never showed up in the list.
        table.store([5; 32], update("Five", "E"), later).unwrap();
        table.around(&[5; 32], here(), later).unwrap();
        table
            .write(&[5; 32], &who(&table, &[5; 32], 1), "Ciao".into(), later)
            .unwrap();
        table
            .report(&a, &who(&table, &a, 5), Reason::Spam, later)
            .unwrap();
    }

    // A phone with its own credential, over the real API.
    async fn call(app: &Router, key: &str, method: &str, path: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("Host", "localhost")
            .header("Content-Type", "application/json")
            .header("Authorization", format!("Bearer {}", key.repeat(64)))
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    // Phones a, b and c together: how each one refers to the others, by avatar.
    async fn handles(app: &Router) -> HashMap<(usize, u64), Value> {
        for (avatar, key) in ["a", "b", "c"].iter().enumerate() {
            let body = json!({"name":"Echo","avatar":avatar,"adult":true,"sharing":true,
                "song":{"title":"One","artist":"A"}});
            let (status, _) = call(app, key, "PUT", "/api/me/playback", body).await;
            assert_eq!(status, 204);
            look(app, key).await;
        }
        let mut handles = HashMap::new();
        for (viewer, key) in ["a", "b", "c"].iter().enumerate() {
            for p in look(app, key).await["people"].as_array().unwrap() {
                handles.insert((viewer, p["avatar"].as_u64().unwrap()), p["person"].clone());
            }
        }
        assert_eq!(handles.len(), 6);
        handles
    }

    async fn look(app: &Router, key: &str) -> Value {
        let place = json!({"place":{"lat":LAT,"lon":LON}});
        let (status, body) = call(app, key, "POST", "/api/me/nearby", place).await;
        assert_eq!(status, 200);
        body
    }

    #[tokio::test]
    async fn handles_are_random_and_differ_for_every_pair() {
        let app = crate::router();
        let first = handles(&app).await;
        assert_eq!(
            first,
            handles(&app).await,
            "stable while both profiles exist"
        );
        let mut all: Vec<_> = first.values().cloned().collect();
        all.extend(handles(&crate::router()).await.into_values());
        let texts: Vec<_> = all.iter().filter_map(Value::as_str).collect();
        assert_eq!(texts.len(), 12, "not strings: {all:?}");
        for (i, text) in texts.iter().enumerate() {
            assert!(text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(!texts[..i].contains(text), "reused: {text}");
        }
        // What a calls b means nothing to c, exactly like an invented handle.
        let b = first[&(0, 1)].as_str().unwrap();
        for action in ["note", "ignore", "block", "unblock", "report"] {
            let body = match action {
                "note" => json!({"text":"Ciao"}),
                "report" => json!({"reason":"spam"}),
                _ => json!({}),
            };
            for handle in [b, "0123456789abcdef0123456789abcdef", "1"] {
                let path = format!("/api/people/{handle}/{action}");
                let answer = call(&app, "c", "POST", &path, body.clone()).await;
                assert_eq!(answer, (404, Value::Null), "{path}");
            }
        }
        let path = format!("/api/people/{b}/block");
        assert_eq!(call(&app, "a", "POST", &path, json!({})).await.0, 204);
    }

    #[tokio::test]
    async fn invalid_places_are_rejected() {
        let app = crate::router();
        handles(&app).await;
        for place in [
            json!({"lat":90.1,"lon":0}),
            json!({"lat":0,"lon":-180.1}),
            json!({"lat":0}),
            json!({"lat":0,"lon":0,"cell":1}),
        ] {
            let body = json!({"place":place});
            assert_eq!(call(&app, "a", "POST", "/api/me/nearby", body).await.0, 400);
        }
    }

    #[test]
    fn every_action_keeps_the_profile() {
        let now = Instant::now();
        let a = [1; 32];
        type Action = fn(&mut Table, &str, Instant) -> bool;
        let actions: [Action; 7] = [
            |t, _, now| t.around(&[1; 32], None, now).is_ok(),
            |t, p, now| t.write(&[1; 32], p, "Ciao".into(), now).is_ok(),
            |t, p, now| t.ignore(&[1; 32], p, now).is_ok(),
            |t, p, now| t.block(&[1; 32], p, now).is_ok(),
            |t, p, now| t.unblock(&[1; 32], p, now).is_ok(),
            |t, p, now| t.report(&[1; 32], p, Reason::Spam, now).is_ok(),
            |t, _, now| t.read(&[1; 32], now).is_ok(),
        ];
        for (i, action) in actions.iter().enumerate() {
            let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
            let hours = |h: u64| now + Duration::from_secs(h * 60 * 60);
            let other = who(&table, &a, 2);
            // Lifting a block that does not exist fails, and still counts as use.
            action(&mut table, &other, hours(23));
            table
                .store([3; 32], update("Three", "C"), hours(25))
                .unwrap();
            assert!(table.devices.contains_key(&a), "action {i}");
            assert!(!table.devices.contains_key(&[2; 32]));
            assert!(table.devices[&a].met.is_empty() && table.bonds.is_empty());
        }
    }
}
