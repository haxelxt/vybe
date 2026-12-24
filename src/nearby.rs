use crate::blocks::{Block, Blocks};
use crate::contacts::Contact;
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

pub fn hex(bytes: &[u8]) -> String {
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
}

fn pair(a: &Device, b: &Device) -> (Device, Device) {
    (*a.min(b), *a.max(b))
}

/// Who keeps the same handle even after a long time apart.
pub fn tied(bonds: &Bonds, blocks: &Blocks) -> impl Fn(&Device, &Device) -> bool {
    |viewer, person| {
        bonds.contains_key(&pair(viewer, person))
            || blocks.of(viewer).iter().any(|b| b.person == *person)
    }
}

#[derive(Serialize)]
struct Around {
    // False without a fresh position or while sharing is paused.
    visible: bool,
    // Too many different cells: nothing to see until some time has passed.
    limited: bool,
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
    fn meet(
        &mut self,
        viewer: &Device,
        person: Device,
        seen: (u8, Option<Song>),
        now: Instant,
    ) -> String {
        let tied = tied(&self.bonds, &self.blocks);
        self.contacts.meet(*viewer, person, seen, &tied, now)
    }

    fn find(
        &mut self,
        id: &Device,
        handle: &str,
        now: Instant,
    ) -> Result<(Device, bool, &Contact), StatusCode> {
        self.enter(id, now)?;
        let tied = tied(&self.bonds, &self.blocks);
        self.contacts
            .find(id, handle, &tied, now)
            .ok_or(StatusCode::NOT_FOUND)
    }

    // To write or to ignore a note. An old handle fails whatever the person is doing.
    fn present(&mut self, id: &Device, handle: &str, now: Instant) -> Result<Device, StatusCode> {
        match self.find(id, handle, now)? {
            (person, true, _) => Ok(person),
            _ => Err(StatusCode::NOT_FOUND),
        }
    }

    /// Takes a phone off the grid, before its trail changes or goes away.
    pub fn hide(&mut self, id: &Device) {
        self.unlist(id);
        if let Some(trail) = self.devices.get_mut(id).and_then(|p| p.trail.as_mut()) {
            trail.hide();
        }
    }

    fn unlist(&mut self, id: &Device) {
        let trail = self.devices.get(id).and_then(|p| p.trail.as_ref());
        for cell in trail.into_iter().flat_map(Trail::cells) {
            if let Some(people) = self.cells.get_mut(&cell) {
                people.remove(id);
                if people.is_empty() {
                    self.cells.remove(&cell);
                }
            }
        }
    }

    // An impossible move changes nothing, not even how long the old cell lasts.
    fn settle(&mut self, id: &Device, cell: Cell, now: Instant) {
        let Some(phone) = self.devices.get(id) else {
            return;
        };
        if phone.trail.as_ref().is_some_and(|t| !t.fresh(now)) {
            self.hide(id);
        }
        let next = match self.devices.get(id).and_then(|p| p.trail.as_ref()) {
            Some(trail) => trail.follow(cell, now),
            None => Some(Trail::new(cell, now)),
        };
        let Some(mut next) = next else {
            return;
        };
        self.unlist(id);
        if let Some(phone) = self.devices.get_mut(id) {
            next.cross(phone.budget.look(cell, now).then_some(cell), now);
            for cell in next.cells() {
                self.cells.entry(cell).or_default().insert(*id);
            }
            phone.trail = Some(next);
        }
    }

    fn people(&mut self, me: &Device, now: Instant) -> Option<Vec<Near>> {
        let viewer = self.devices.get_mut(me)?;
        let here = viewer.trail.as_ref()?.seen_in(now)?;
        let mine = viewer.current(now).song.clone();
        let recent = viewer.recent.clone();
        let mut found: Vec<_> = here
            .around()
            .filter_map(|cell| Some((cell, self.cells.get(&cell)?)))
            .flat_map(|(cell, people)| people.iter().map(move |id| (cell, id)))
            .filter_map(|(cell, id)| {
                let p = self.devices.get_mut(id)?;
                let listen = p.listen;
                let here = p.trail.as_ref().and_then(|t| t.seen_in(now)) == Some(cell);
                if id == me || !here || self.blocks.between(me, id) {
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
            .contacts
            .of(me)
            .filter_map(|(other, contact)| {
                let p = self.devices.get(other)?;
                let bond = self.bonds.get(&pair(me, other))?;
                let (author, _) = bond.messages.back()?;
                if self.blocks.between(me, other) || (bond.ignored && author != me) {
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

    fn blocked(&self, me: &Device) -> Vec<Blocked> {
        self.blocks
            .of(me)
            .iter()
            .map(|block| Blocked {
                person: block.handle.clone(),
                avatar: block.avatar,
                name: block.name.clone(),
                song: block.song.clone(),
            })
            .collect()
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
        let limited = self
            .devices
            .get(id)
            .and_then(|p| p.trail.as_ref())
            .is_some_and(|t| t.limited(now));
        let near = self.people(id, now);
        let visible = near.is_some();
        let people = near.into_iter().flatten().map(|p| Person {
            person: self.meet(id, p.id, (p.avatar, Some(p.song.clone())), now),
            avatar: p.avatar,
            title: p.song.title,
            artist: p.song.artist,
            affinity: p.affinity,
        });
        Ok(Around {
            visible,
            limited,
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
        let to = self.present(id, to, now)?;
        let known = !self.blocks.between(id, &to)
            && self
                .bonds
                .get(&pair(id, &to))
                .is_some_and(|b| !b.messages.is_empty());
        if !known
            && !self
                .people(id, now)
                .is_some_and(|people| people.iter().any(|p| p.id == to))
        {
            return Err(StatusCode::NOT_FOUND);
        }
        let avatar = self.enter(id, now)?.update.avatar;
        self.meet(&to, *id, (avatar, None), now);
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
        let other = self.present(id, other, now)?;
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

    fn block(&mut self, id: &Device, handle: &str, now: Instant) -> Result<(), StatusCode> {
        let (other, current, contact) = self.find(id, handle, now)?;
        let mut block = Block {
            person: other,
            handle: handle.into(),
            avatar: contact.avatar,
            name: None,
            song: contact.song.clone(),
        };
        let key = pair(id, &other);
        // The chat shows today's nickname, but only under its own handle.
        if current
            && self.bonds.get(&key).is_some_and(|b| b.open)
            && let Some(p) = self.devices.get(&other)
        {
            block.avatar = p.update.avatar;
            block.name = Some(p.update.name.clone());
        }
        self.blocks
            .add(*id, block)
            .map_err(|_| StatusCode::INSUFFICIENT_STORAGE)?;
        if !current {
            self.contacts.retire(id, &other);
        }
        // The conversation goes, a note of theirs still without an answer counts.
        if let Some(bond) = self.bonds.remove(&key)
            && bond.waiting == Some(*id)
        {
            let waiting = bond.waiting;
            self.bonds.insert(
                key,
                Bond {
                    waiting,
                    ..Bond::default()
                },
            );
        }
        Ok(())
    }

    // The deleted conversation does not come back.
    fn unblock(&mut self, id: &Device, handle: &str, now: Instant) -> Result<(), StatusCode> {
        self.enter(id, now)?;
        self.blocks
            .remove(id, handle)
            .map(|_| ())
            .ok_or(StatusCode::NOT_FOUND)
    }

    // Returns the line for whoever runs the server, and whether the person could be
    // blocked too.
    fn report(
        &mut self,
        id: &Device,
        other: &str,
        reason: Reason,
        now: Instant,
    ) -> Result<(String, Result<(), StatusCode>), StatusCode> {
        let (person, ..) = self.find(id, other, now)?;
        // Read before the block deletes the conversation.
        let last = self.bonds.get(&pair(id, &person)).and_then(|bond| {
            let (_, text) = bond
                .messages
                .iter()
                .rfind(|(author, _)| *author == person)?;
            Some(text.clone())
        });
        let blocked = self.block(id, other, now);
        let name = self.devices.get(&person).map_or("", |p| &p.update.name);
        let last = last.map_or("nessuno".into(), |text| format!("{text:?}"));
        // The same person has the same code whoever reports them. Clients never see it.
        let [person, me] = [&person, id].map(|id| hex(&id[..8]));
        let line = format!(
            "SEGNALAZIONE  {}  |  persona {person} {name:?}  |  da persona {me}  |  ultimo messaggio: {last}",
            reason.label()
        );
        Ok((line, blocked))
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
    let (line, blocked) =
        devices
            .lock()
            .unwrap()
            .report(&id, &person, report.reason, Instant::now())?;
    println!("{line}");
    blocked.map(|()| StatusCode::NO_CONTENT)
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
    use crate::{
        blocks::{PER_PERSON, tests::block},
        grid::PLACE_TTL,
        playback::Update,
    };
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use serde_json::{Value, json};
    use std::time::Duration;
    use tower::ServiceExt;

    const LAT: f64 = 45.4642;
    const LON: f64 = 9.19;
    // The longest a crossing can stay hidden.
    const SETTLED: Duration = Duration::from_secs(45);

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
                    table.find(&[id; 32], &p.person, now).unwrap().0[0],
                    p.affinity,
                )
            })
            .collect()
    }

    // The handle one phone has for another, or one that means nothing.
    fn who(table: &Table, viewer: &Device, other: u8) -> String {
        let mut met = table.contacts.of(viewer);
        met.find(|(person, _)| **person == [other; 32])
            .map_or("nobody".into(), |(_, c)| c.handle.clone())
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
            now += SETTLED;
            table.store([1; 32], update("One", "A"), now).unwrap();
            table.store([2; 32], update("Two", "B"), now).unwrap();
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
        now += SETTLED;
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
        now += SETTLED;
        assert_eq!(
            table.write(&a, &who(&table, &a, 2), "Ciao".into(), now),
            missing
        );
        assert_eq!(
            table.write(&a, &who(&table, &a, 1), "Io".into(), now),
            missing
        );
        table.around(&b, here(), now).unwrap();
        now += SETTLED;
        for (id, title) in [(a, "One"), (b, "Two")] {
            table.store(id, update(title, "A"), now).unwrap();
        }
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
        let (line, _) = table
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

    // Whoever was blocked could wait a day and come back with the same credential.
    #[test]
    fn a_block_outlives_the_profiles() {
        let now = Instant::now();
        let hours = |h: u64| now + Duration::from_secs(h * 60 * 60);
        let (a, b, other) = ([1; 32], [2; 32], [3; 32]);
        for silent in [vec![a], vec![b], vec![a, b]] {
            let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
            table
                .write(&a, &who(&table, &a, 2), "Ciao".into(), now)
                .unwrap();
            table.block(&a, &who(&table, &a, 2), now).unwrap();
            for h in [12, 24, 36] {
                for id in [a, b].iter().filter(|id| !silent.contains(id)) {
                    table.around(id, None, hours(h)).unwrap();
                }
                table.store(other, update("Three", "C"), hours(h)).unwrap();
            }
            for id in [a, b] {
                assert_eq!(table.devices.contains_key(&id), !silent.contains(&id));
                table.store(id, update("Back", "A"), hours(37)).unwrap();
                table.around(&id, here(), hours(37)).unwrap();
            }
            for id in [1, 2] {
                assert!(seen(&mut table, id, hours(37)).is_empty(), "{silent:?}");
            }
            assert!(table.blocked(&b).is_empty());
            let blocked = table.blocked(&a);
            assert_eq!(blocked.len(), 1, "{silent:?}");
            assert_eq!(blocked[0].song.as_ref().unwrap().title, "Two");
            table.unblock(&a, &blocked[0].person, hours(37)).unwrap();
            for id in [1, 2] {
                assert_eq!(seen(&mut table, id, hours(37)).len(), 1, "{silent:?}");
            }
            // Not even a day away allows a second note.
            assert_eq!(
                table.write(&a, &who(&table, &a, 2), "Ehi".into(), hours(37)),
                Err(StatusCode::CONFLICT)
            );
        }
    }

    // At the limit a report still reaches whoever runs the server.
    #[test]
    fn a_report_counts_even_when_the_block_is_refused() {
        let now = Instant::now();
        let a = [1; 32];
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        for n in 0..PER_PERSON {
            table.blocks.add(a, block(n)).unwrap();
        }
        let b = who(&table, &a, 2);
        let full = Err(StatusCode::INSUFFICIENT_STORAGE);
        assert_eq!(table.block(&a, &b, now), full);
        let (line, blocked) = table.report(&a, &b, Reason::Spam, now).unwrap();
        assert!(line.contains("persona 0202020202020202"), "{line}");
        assert_eq!(blocked, full);
        assert_eq!(table.blocked(&a).len(), PER_PERSON);
        assert_eq!(seen(&mut table, 1, now).len(), 1);
        table.unblock(&a, "handle 0", now).unwrap();
        assert_eq!(table.block(&a, &b, now), Ok(()));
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
                        p["person"] = json!(table.find(&a, handle, now).unwrap().0);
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
        for (id, title) in [(1, "One"), (2, "Two")] {
            table.store([id; 32], update(title, "A"), minute).unwrap();
        }
        let minute = minute + SETTLED;
        assert!(seen(&mut table, 2, minute).is_empty());
        // The same distance is fine once there was time to cover it.
        table.around(&a, north(2000.0), minute).unwrap();
        let minute = minute + SETTLED;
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
        table
            .around(&b, north(2000.0), now + Duration::from_secs(30))
            .unwrap();
        let later = now + Duration::from_secs(30) + SETTLED;
        assert!(seen(&mut table, 1, later).is_empty());
        table.block(&a, &who(&table, &a, 2), later).unwrap();
        table.unblock(&a, &who(&table, &a, 2), later).unwrap();
        table
            .report(&a, &who(&table, &a, 2), Reason::Spam, later)
            .unwrap()
            .1
            .unwrap();
        // A note is enough, even from somebody who never showed up in the list.
        table.store([5; 32], update("Five", "E"), later).unwrap();
        table.around(&[5; 32], here(), later).unwrap();
        table
            .write(&[5; 32], &who(&table, &[5; 32], 1), "Ciao".into(), later)
            .unwrap();
        table
            .report(&a, &who(&table, &a, 5), Reason::Spam, later)
            .unwrap()
            .1
            .unwrap();
    }

    // Two phones side by side, both playing: what the first one calls the second.
    fn meeting(table: &mut Table, theirs: Update, now: Instant) -> String {
        table.store([1; 32], update("One", "A"), now).unwrap();
        table.store([2; 32], theirs, now).unwrap();
        for id in [1, 2, 1] {
            table.around(&[id; 32], here(), now).unwrap();
        }
        let around = table.around(&[1; 32], None, now).unwrap();
        assert_eq!(around.people.len(), 1);
        around.people[0].person.clone()
    }

    fn minutes(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    #[test]
    fn meeting_again_after_an_hour_gives_a_new_id() {
        let mut now = Instant::now();
        let mut table = Table::default();
        let first = meeting(&mut table, update("Two", "B"), now);
        // Hours together, or apart for less than one: the same person.
        for apart in [1, 30, 59, 59, 59] {
            now += minutes(apart);
            assert_eq!(meeting(&mut table, update("Two", "B"), now), first);
        }
        now += minutes(60);
        let second = meeting(&mut table, update("Two", "B"), now);
        assert_ne!(second, first);
        // Looking around alone does not make them the same person again.
        for _ in 0..4 {
            now += minutes(20);
            table.around(&[1; 32], here(), now).unwrap();
        }
        let third = meeting(&mut table, update("Two", "B"), now);
        assert!(third != second && third != first);
        // A note is enough to keep it, for both.
        table.write(&[1; 32], &third, "Ciao".into(), now).unwrap();
        let back = table.chats(&[2; 32])[0].person.clone();
        for _ in 0..9 {
            now += minutes(8 * 60);
            assert_eq!(meeting(&mut table, update("Two", "B"), now), third);
            assert_eq!(table.chats(&[1; 32])[0].person, third);
            assert_eq!(table.chats(&[2; 32])[0].person, back);
        }
    }

    // Everything a hostile client can read after using an ID from an earlier
    // meeting, whatever the person is doing now.
    #[test]
    fn an_old_id_says_nothing_about_the_present() {
        let start = Instant::now();
        let a = [1; 32];
        let mut answers = Vec::new();
        for present in ["near", "seen", "chat", "far", "paused", "silent", "gone"] {
            for actions in [["note", "block"], ["ignore", "report"]] {
                let mut table = Table::default();
                let old = meeting(&mut table, update("Two", "B"), start);
                // Both profiles are kept alive, except when the person is gone.
                let mut now = start;
                for _ in 0..2 {
                    now += minutes(20 * 60);
                    table.store(a, update("One", "A"), now).unwrap();
                    if present != "gone" {
                        table.store([2; 32], paused(), now).unwrap();
                    }
                }
                let mut theirs = update("Now", "N");
                (theirs.name, theirs.avatar) = ("Nova".into(), 3);
                match present {
                    // In range, before the viewer could look around.
                    "near" => {
                        table.around(&a, here(), now).unwrap();
                        table.store([2; 32], theirs, now).unwrap();
                        table.around(&[2; 32], here(), now).unwrap();
                    }
                    "seen" => assert_ne!(meeting(&mut table, theirs, now), old),
                    "chat" => {
                        let id = meeting(&mut table, theirs, now);
                        table.write(&a, &id, "Ciao".into(), now).unwrap();
                        let me = table.chats(&[2; 32])[0].person.clone();
                        table.write(&[2; 32], &me, "Eccomi".into(), now).unwrap();
                    }
                    "far" => {
                        table.store([2; 32], theirs, now).unwrap();
                        table.around(&[2; 32], north(3000.0), now).unwrap();
                    }
                    "gone" => assert!(!table.devices.contains_key(&[2; 32])),
                    _ => {}
                }
                let mut answer = Vec::new();
                for action in actions.iter().chain(&["note", "ignore", "block"]) {
                    let status = match *action {
                        "note" => table.write(&a, &old, "Ciao".into(), now),
                        "ignore" => table.ignore(&a, &old, now),
                        "block" => table.block(&a, &old, now),
                        _ => table
                            .report(&a, &old, Reason::Spam, now)
                            .and_then(|(_, blocked)| blocked),
                    };
                    let mut blocked = json!(table.blocked(&a));
                    for entry in blocked.as_array_mut().unwrap() {
                        assert_eq!(entry["person"], json!(old), "{present}");
                        entry["person"] = Value::Null;
                    }
                    answer.push((status, blocked));
                }
                assert!(table.around(&a, None, now).unwrap().people.is_empty());
                answers.push((present, actions, answer));
            }
        }
        let expected: Vec<_> = answers[..2].iter().map(|(_, _, a)| a.clone()).collect();
        assert_eq!(expected[0][0].0, Err(StatusCode::NOT_FOUND));
        assert_eq!(expected[0][1].0, Ok(()));
        // The song and the avatar of that meeting, not those of today.
        assert_eq!(
            expected[1][1].1,
            json!([{"person":null,"avatar":1,"name":null,"song":{"title":"Two","artist":"B"}}])
        );
        for (i, (present, actions, answer)) in answers.iter().enumerate() {
            assert_eq!(*answer, expected[i % 2], "{present} {actions:?}");
        }
    }

    #[test]
    fn two_ids_of_one_person_stay_two_people() {
        let now = Instant::now();
        let later = now + minutes(60);
        let a = [1; 32];
        for reversed in [false, true] {
            let mut table = Table::default();
            let old = meeting(&mut table, update("Two", "B"), now);
            let new = meeting(&mut table, update("Two", "B"), later);
            let mut ids = [old, new];
            if reversed {
                ids.reverse();
            }
            for (i, id) in ids.iter().enumerate() {
                table.block(&a, id, later).unwrap();
                let blocked: Vec<_> = table.blocked(&a).into_iter().map(|b| b.person).collect();
                assert_eq!(blocked, ids[..=i]);
            }
            table.unblock(&a, &ids[0], later).unwrap();
            assert!(seen(&mut table, 1, later).is_empty());
            table.unblock(&a, &ids[1], later).unwrap();
            assert!(!ids.contains(&meeting(&mut table, update("Two", "B"), later)));
        }
        // Lifting the block set with an old ID does not bring today's back either.
        let mut table = Table::default();
        let old = meeting(&mut table, update("Two", "B"), now);
        let new = meeting(&mut table, update("Two", "B"), later);
        table.block(&a, &old, later).unwrap();
        table.unblock(&a, &old, later).unwrap();
        assert_ne!(meeting(&mut table, update("Two", "B"), later), new);
    }

    #[test]
    fn meetings_are_forgotten_after_thirty_days() {
        let start = Instant::now();
        let days = |d: u64| start + minutes(d * 24 * 60);
        let a = [1; 32];
        for (day, answer) in [(29, Ok(())), (30, Err(StatusCode::NOT_FOUND))] {
            // Profiles come and go in the meantime, on both sides.
            let mut table = Table::default();
            let old = meeting(&mut table, update("Two", "B"), start);
            table.store([3; 32], update("Three", "C"), days(5)).unwrap();
            assert_eq!(table.devices.len(), 1);
            table.store(a, update("One", "A"), days(day)).unwrap();
            assert_eq!(table.block(&a, &old, days(day)), answer);
        }
    }

    // Metres north and east of the usual place.
    fn at(north: f64, east: f64) -> Option<Cell> {
        const METER: f64 = 1.0 / 111_195.0;
        spot(
            LAT + north * METER,
            LON + east * METER / LAT.to_radians().cos(),
        )
    }

    fn answer(table: &mut Table, id: u8, place: Option<Cell>, now: Instant) -> Value {
        json!(table.around(&[id; 32], place, now).unwrap())
    }

    // One hostile phone against somebody every 300 metres, enough to look at every
    // cell: it moves as fast as allowed and pauses whenever that could help.
    #[test]
    fn exploring_four_square_kilometres_takes_long() {
        let start = Instant::now();
        let mut table = Table::default();
        let spots: Vec<_> = (0..49)
            .map(|n| (n / 7, if n / 7 % 2 == 0 { n % 7 } else { 6 - n % 7 }))
            .map(|(y, x)| at(f64::from(y) * 300.0, f64::from(x) * 300.0))
            .collect();
        let spy = 100;
        let mut found = 0;
        let mut seconds = 0;
        while found < spots.len() {
            let now = start + Duration::from_secs(seconds);
            if seconds % 60 == 0 {
                for (n, place) in spots.iter().enumerate() {
                    let id = [n as u8 + 1; 32];
                    table.store(id, update(&n.to_string(), "A"), now).unwrap();
                    table.around(&id, *place, now).unwrap();
                }
            }
            if seconds % 8 == 0 {
                table.store([spy; 32], paused(), now).unwrap();
            }
            table.store([spy; 32], update("Spy", "S"), now).unwrap();
            let people = &answer(&mut table, spy, spots[found], now)["people"];
            let title = json!(found.to_string());
            if people
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["title"] == title)
            {
                found += 1;
            }
            seconds += 2;
        }
        assert!(seconds >= 45 * 60, "{seconds} s");
    }

    #[test]
    fn walking_for_an_hour_never_reaches_the_limit() {
        let start = Instant::now();
        let mut random = 1_u32;
        // Uniform between -1 and 1.
        let mut noise = || {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(random >> 8) / f64::from(1 << 23) - 1.0
        };
        // 100 metres is the worst fix the app accepts.
        for error in [0.0, 30.0, 100.0] {
            for angle in 0..32 {
                let (sin, cos) = (f64::from(angle) * std::f64::consts::PI / 16.0).sin_cos();
                let (y, x) = (noise() * 100.0, noise() * 100.0);
                let mut table = Table::default();
                for seconds in (0..=3600).step_by(3) {
                    let now = start + Duration::from_secs(seconds);
                    let walked = seconds as f64 * 5.0 / 3.6;
                    let place = at(
                        y + walked * cos + noise() * error,
                        x + walked * sin + noise() * error,
                    );
                    table.store([1; 32], update("One", "A"), now).unwrap();
                    let answer = answer(&mut table, 1, place, now);
                    assert_eq!(answer["visible"], json!(true), "{error} m, {seconds} s");
                    assert_eq!(answer["limited"], json!(false), "{error} m, {seconds} s");
                }
            }
        }
    }

    #[test]
    fn beyond_the_limit_only_chats_go_on() {
        let mut now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        table
            .write(&a, &who(&table, &a, 2), "Ciao".into(), now)
            .unwrap();
        table
            .write(&b, &who(&table, &b, 1), "Eccomi".into(), now)
            .unwrap();
        // Away as fast as possible, one new window of cells at a time.
        let mut away = 0.0;
        while answer(&mut table, 1, at(away, 0.0), now)["limited"] != json!(true) {
            now += Duration::from_secs(4);
            away += 300.0;
            assert!(away < 9000.0, "no limit");
            table.store(a, update("One", "A"), now).unwrap();
            table.store(b, update("Two", "B"), now).unwrap();
        }
        assert!(away > 2000.0);
        // Somebody already there does not see it arrive, not even after a while.
        table.store([3; 32], update("Three", "C"), now).unwrap();
        for seconds in [0, 10, 10] {
            now += Duration::from_secs(seconds);
            assert!(seen_at(&mut table, 3, at(away, 0.0), now).is_empty());
            let mine = answer(&mut table, 1, at(away, 0.0), now);
            assert_eq!(mine["people"], json!([]));
            assert_eq!(mine["visible"], json!(false));
            assert_eq!(mine["chats"][0]["name"], json!("Echo"));
        }
        table
            .write(&a, &who(&table, &a, 2), "Ci sei?".into(), now)
            .unwrap();
        // Pausing does not fill it up again.
        table.store(a, paused(), now).unwrap();
        table.store(a, update("One", "A"), now).unwrap();
        now += Duration::from_secs(4);
        assert_eq!(
            answer(&mut table, 1, at(away + 300.0, 0.0), now)["limited"],
            json!(true)
        );
        // Cells seen in the last hour are free: going back works at once.
        let mut back = now;
        while away > 0.0 {
            away -= 300.0;
            back += Duration::from_secs(4);
            table.around(&a, at(away, 0.0), back).unwrap();
        }
        back += SETTLED;
        let mine = answer(&mut table, 1, at(0.0, 0.0), back);
        assert_eq!(
            (&mine["visible"], &mine["limited"]),
            (&json!(true), &json!(false))
        );
        // With time it recovers by itself.
        let later = back + minutes(5);
        for id in [a, b] {
            table.store(id, update("Two", "B"), later).unwrap();
        }
        table.around(&b, at(0.0, 0.0), later).unwrap();
        assert_eq!(seen_at(&mut table, 1, at(0.0, 0.0), later).len(), 1);
        table.around(&a, at(0.0, 3000.0), later).unwrap();
        let far = answer(&mut table, 1, at(0.0, 3000.0), later + SETTLED);
        assert_eq!(
            (&far["visible"], &far["limited"]),
            (&json!(true), &json!(false))
        );
    }

    // The list after settling there, whatever the delay at the edge of a cell.
    fn seen_at(table: &mut Table, id: u8, place: Option<Cell>, now: Instant) -> Vec<(u8, Match)> {
        table.around(&[id; 32], place, now).unwrap();
        seen(table, id, now)
    }

    // Phone 1 stays, phone 3 waits 500 metres away, phone 2 walks from one to the
    // other at second 0 and everybody keeps asking: when does each list change?
    fn crossing(now: Instant, extra: impl Fn(&mut Table, u64, Instant)) -> [Option<u64>; 2] {
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        table.store([3; 32], update("Three", "C"), now).unwrap();
        table.around(&[3; 32], north(500.0), now).unwrap();
        let start = now + Duration::from_secs(20);
        let mut changed = [None; 2];
        for s in 0..=60 {
            let now = start + Duration::from_secs(s);
            table.around(&[2; 32], north(500.0), now).unwrap();
            extra(&mut table, s, now);
            let left = !seen(&mut table, 1, now).iter().any(|p| p.0 == 2);
            let come = seen(&mut table, 3, now).iter().any(|p| p.0 == 2);
            for (change, happened) in changed.iter_mut().zip([left, come]) {
                match change {
                    None if happened => *change = Some(s),
                    Some(_) => assert!(happened, "changed twice"),
                    None => {}
                }
            }
        }
        changed
    }

    #[test]
    fn crossing_a_cell_shows_after_a_random_delay() {
        let now = Instant::now();
        let mut delays = Vec::new();
        for _ in 0..200 {
            let [left, come] = crossing(now, |_, _, _| {});
            // The same moment for everybody: more observers learn nothing more.
            assert_eq!(left, come);
            delays.push(left.expect("never left"));
        }
        assert!(delays.iter().all(|s| (15..=45).contains(s)), "{delays:?}");
        // Asking every second must not draw again: the average would shift.
        let average = delays.iter().sum::<u64>() as f64 / delays.len() as f64;
        assert!((27.0..=34.0).contains(&average), "{average}");
        assert!(delays.iter().any(|s| *s < 20) && delays.iter().any(|s| *s > 40));
    }

    #[test]
    fn an_observer_cannot_skip_the_delay() {
        let now = Instant::now();
        for _ in 0..50 {
            // Pausing, resuming and stepping back and forth between requests.
            let [left, come] = crossing(now, |table, s, now| {
                for id in [1, 3] {
                    table.store([id; 32], paused(), now).unwrap();
                    table.store([id; 32], update("Spy", "S"), now).unwrap();
                    let base = if id == 1 { 0.0 } else { 500.0 };
                    let step = if s % 2 == 0 { 5.0 } else { 0.0 };
                    table.around(&[id; 32], north(base + step), now).unwrap();
                }
            });
            assert!((15..=45).contains(&left.unwrap()) && left == come);
        }
    }

    #[test]
    fn a_fix_that_wavers_at_the_edge_reveals_no_crossing() {
        let start = Instant::now();
        // Two adjacent cells, only the first within reach of phone 1.
        let near = |meters| here().unwrap().around().any(|c| Some(c) == north(meters));
        let last = (0..300).map(f64::from).take_while(|m| near(*m)).last();
        let edge = |inside: bool| north(last.unwrap() + if inside { -3.0 } else { 3.0 });
        for _ in 0..50 {
            let mut table = crowd(&[("One", "A")], start);
            table.store([2; 32], update("Two", "B"), start).unwrap();
            table.around(&[2; 32], edge(true), start).unwrap();
            let mut shown = true;
            for s in 1..=80 {
                let now = start + Duration::from_secs(s);
                // Across at 9, back and across again until 27, then it stays outside.
                let inside = s < 9 || (s < 27 && s / 3 % 2 == 0);
                table.around(&[2; 32], edge(inside), now).unwrap();
                let shows = !seen(&mut table, 1, now).is_empty();
                assert!(shows || s >= 9 + 15, "{s} s");
                assert!(!shows || s <= 27 + 45, "{s} s");
                shown = shows;
            }
            assert!(!shown);
        }
    }

    #[test]
    fn starting_pausing_and_blocking_are_immediate() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = ([1; 32], [2; 32]);
        assert_eq!(seen(&mut table, 1, now).len(), 1);
        table.store(b, paused(), now).unwrap();
        assert!(seen(&mut table, 1, now).is_empty());
        table.store(b, update("Two", "B"), now).unwrap();
        table.around(&b, here(), now).unwrap();
        assert_eq!(seen(&mut table, 1, now).len(), 1);
        // Even while a crossing is still on its way.
        let later = now + Duration::from_secs(10);
        table.around(&b, north(500.0), later).unwrap();
        assert_eq!(seen(&mut table, 1, later).len(), 1);
        table.block(&a, &who(&table, &a, 2), later).unwrap();
        assert!(seen(&mut table, 1, later).is_empty());
        assert!(seen(&mut table, 2, later).is_empty());
        table.unblock(&a, &who(&table, &a, 2), later).unwrap();
        table.store(b, paused(), later).unwrap();
        assert!(seen(&mut table, 1, later).is_empty());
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
            assert!(table.bonds.is_empty());
        }
    }
}
