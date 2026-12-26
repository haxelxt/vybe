//! Who is in range, how close their taste is, and the requests about people.
use crate::{
    app::App,
    blocks::{self, Blocked},
    chats::{self, Chat},
    closed::{self, Closed},
    contacts::{self, Appearance},
    database::Result,
    grid::{Cell, Trail},
    now::Now,
    playback::{Song, Table, valid},
    profile::{Hash, hash, lock},
    reports::Reason,
    seal::unhex,
    updates::{Held, digest},
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{HashSet, VecDeque},
    time::Instant,
};

const SHOWN: usize = 60;
const TEXT: usize = 280;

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
fn artists(credit: &str) -> Vec<String> {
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

/// What of a song is compared, worked out once when it arrives.
#[derive(Default)]
pub struct Taste {
    pub artists: Vec<String>,
    title: String,
}

impl Taste {
    pub fn of(song: &Song) -> Self {
        Self {
            artists: artists(&song.artist),
            title: title(&song.title),
        }
    }
}

// Uses only the viewer's own history, so nobody else's past listens leak.
fn compare(mine: Option<&Taste>, recent: &VecDeque<String>, theirs: &Taste) -> Match {
    let credits = &theirs.artists;
    if let Some(mine) = mine
        && mine.artists.iter().any(|a| credits.contains(a))
    {
        return if mine.title == theirs.title {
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

#[derive(Serialize)]
pub struct Around {
    // False without a fresh position or while sharing is paused.
    pub visible: bool,
    // Too many different cells: nothing to see until some time has passed.
    pub limited: bool,
    pub people: Vec<Person>,
    /// Names what the phone has after this answer. It sends it back to get only what
    /// changed since.
    pub version: String,
    /// Every chat there is now, by person, or None if none changed. The phone drops
    /// those that are missing.
    pub order: Option<Vec<String>>,
    /// Only those that are new to the phone or changed, with all their messages.
    pub chats: Vec<Chat>,
    /// None if nothing changed, only for a phone that says it understands.
    pub blocked: Option<Vec<Blocked>>,
    /// Conversations that are gone, whose people can still be reported. None as above.
    pub closed: Option<Vec<Closed>>,
}

/// What the phone says it has already.
pub struct Since<'a> {
    pub code: &'a str,
    /// Whether it keeps its lists when they are None. The first apps do not.
    pub partial: bool,
}

// Somebody in range, before the viewer gets a handle for them.
struct Near {
    id: i64,
    avatar: u8,
    song: Song,
    affinity: Match,
}

#[derive(Serialize)]
pub struct Person {
    pub person: String,
    pub avatar: u8,
    pub title: String,
    pub artist: String,
    #[serde(rename = "match")]
    affinity: Match,
}

impl Table {
    /// Takes a phone off the grid, before its trail changes or goes away.
    pub fn hide(&mut self, id: i64) {
        self.unlist(id);
        if let Some(trail) = self.listeners.get_mut(&id).and_then(|p| p.trail.as_mut()) {
            trail.hide();
        }
    }

    fn unlist(&mut self, id: i64) {
        let trail = self.listeners.get(&id).and_then(|p| p.trail.as_ref());
        for cell in trail.into_iter().flat_map(Trail::cells) {
            if let Some(people) = self.cells.get_mut(&cell) {
                people.remove(&id);
                if people.is_empty() {
                    self.cells.remove(&cell);
                }
            }
        }
    }

    // An impossible move changes nothing, not even how long the old cell lasts.
    fn settle(&mut self, id: i64, cell: Cell, now: Instant) {
        let Some(phone) = self.listeners.get(&id) else {
            return;
        };
        if phone.trail.as_ref().is_some_and(|t| !t.fresh(now)) {
            self.hide(id);
        }
        let next = match self.listeners.get(&id).and_then(|p| p.trail.as_ref()) {
            Some(trail) => trail.follow(cell, now),
            None => Some(Trail::new(cell, now)),
        };
        let Some(mut next) = next else {
            return;
        };
        self.unlist(id);
        if let Some(phone) = self.listeners.get_mut(&id) {
            next.cross(phone.budget.look(cell, now).then_some(cell), now);
            for cell in next.cells() {
                self.cells.entry(cell).or_default().insert(id);
            }
            phone.trail = Some(next);
        }
    }

    // Where somebody counts as being.
    fn cell(&self, id: i64, now: Instant) -> Option<Cell> {
        self.listeners.get(&id)?.trail.as_ref()?.seen_in(now)
    }

    // The first in range and not hidden, closest taste first. None if not visible. The
    // table is locked meanwhile: with thousands around, only those shown are copied.
    fn people(&self, me: i64, hidden: &HashSet<i64>, now: Instant) -> Option<Vec<Near>> {
        let here = self.cell(me, now)?;
        let viewer = self.listeners.get(&me)?;
        let mine = viewer.playing(now).map(|_| &viewer.taste);
        let mut found: Vec<_> = here
            .around()
            .filter_map(|cell| Some((cell, self.cells.get(&cell)?)))
            .flat_map(|(cell, people)| people.iter().map(move |id| (cell, *id)))
            .filter_map(|(cell, id)| {
                let p = self.listeners.get(&id)?;
                let song = p.playing(now)?;
                let here = p.trail.as_ref().and_then(|t| t.seen_in(now)) == Some(cell);
                if id == me || !here || hidden.contains(&id) {
                    return None;
                }
                let affinity = compare(mine, &viewer.recent, &p.taste);
                Some((Reverse((affinity, p.listen)), id, p.avatar, song))
            })
            .collect();
        // Nobody shares a listen: the order is always the same.
        if found.len() > SHOWN {
            found.select_nth_unstable_by_key(SHOWN, |p| p.0);
            found.truncate(SHOWN);
        }
        found.sort_unstable_by_key(|p| p.0);
        let near = found
            .into_iter()
            .map(|(Reverse((affinity, _)), id, avatar, song)| Near {
                id,
                avatar,
                song: song.clone(),
                affinity,
            });
        Some(near.collect())
    }

    /// Whether the other is in range and listening.
    pub fn sees(&self, me: i64, other: i64, now: Instant) -> bool {
        let (Some(here), Some(there)) = (self.cell(me, now), self.cell(other, now)) else {
            return false;
        };
        let other = self.listeners.get(&other).filter(|_| me != other);
        other.is_some_and(|p| p.playing(now).is_some()) && here.around().any(|c| c == there)
    }

    // The place of the phone, if it says so and is sharing, then what it can see.
    fn look(
        &mut self,
        id: i64,
        place: Option<Cell>,
        hidden: &HashSet<i64>,
        now: Instant,
    ) -> (bool, Option<Vec<Near>>) {
        if let Some(cell) = place
            && self.listeners.get(&id).is_some_and(|p| p.sharing)
        {
            self.settle(id, cell, now);
        }
        let trail = self.listeners.get(&id).and_then(|p| p.trail.as_ref());
        let limited = trail.is_some_and(|t| t.limited(now));
        (limited, self.people(id, hidden, now))
    }
}

impl App {
    pub async fn around(
        &self,
        key: &Hash,
        place: Option<Cell>,
        since: Option<Since<'_>>,
        now: Now,
    ) -> Result<Around> {
        let me = self.enter(key, now).await?;
        let mut tx = self.db.begin().await?;
        // From here nobody can block them, or write to them, until the list is ready.
        if lock(&mut tx, &[me.id]).await?.is_empty() {
            return Err(StatusCode::NOT_FOUND.into());
        }
        let hidden = blocks::hidden(&mut tx, me.id).await?;
        let (limited, near, known) = {
            let mut table = self.table.lock().unwrap();
            let phone = table.enter(me.id, me.avatar, me.sharing, now.tick);
            let known = since.and_then(|s| Some((phone.updates.since(s.code)?, s)));
            let (limited, near) = table.look(me.id, place, &hidden, now.tick);
            (limited, near, known)
        };
        let visible = near.is_some();
        let mut near = near.unwrap_or_default();
        // Whoever is deleting their profile right now is no longer there, nor is whoever
        // was just excluded.
        let ids: Vec<_> = near.iter().map(|p| p.id).collect();
        let existing: HashSet<i64> = sqlx::query_scalar(
            "SELECT p.id FROM profiles p JOIN accounts a ON a.id = p.id
             WHERE p.id = ANY($1) AND NOT a.excluded ORDER BY p.id FOR KEY SHARE OF p",
        )
        .bind(ids)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();
        near.retain(|p| existing.contains(&p.id));
        let seen = near
            .iter()
            .map(|p| Appearance {
                person: p.id,
                avatar: p.avatar,
                song: Some(p.song.clone()),
            })
            .collect();
        let handles = contacts::meet(&mut tx, &self.keys, me.id, seen, now).await?;
        let people = near.into_iter().zip(handles).map(|(p, person)| Person {
            person,
            avatar: p.avatar,
            title: p.song.title,
            artist: p.song.artist,
            affinity: p.affinity,
        });
        let heads = chats::heads(&mut tx, &self.keys, me.id).await?;
        let blocked = blocks::list(&mut tx, &self.keys, me.id).await?;
        let closed = closed::list(&mut tx, &self.keys, me.id, now).await?;
        let held = Held {
            heads,
            blocked: digest(&blocked),
            closed: digest(&closed),
        };
        let had = known.as_ref().map(|(had, _)| &**had);
        let partial = known.as_ref().is_some_and(|(_, since)| since.partial);
        let unchanged = had.is_some_and(|had| had.heads == held.heads);
        let order = held.heads.iter().map(|head| head.person.clone());
        let order = (!unchanged).then(|| order.collect());
        let changed = held.heads.iter();
        let changed = changed.filter(|head| had.is_none_or(|had| !had.heads.contains(head)));
        let changed = changed.cloned().collect();
        let same_blocked = partial && had.is_some_and(|had| had.blocked == held.blocked);
        let same_closed = partial && had.is_some_and(|had| had.closed == held.closed);
        let mut around = Around {
            visible,
            limited,
            people: people.collect(),
            version: String::new(),
            order,
            chats: chats::read(&mut tx, &self.keys, me.id, changed).await?,
            blocked: (!same_blocked).then_some(blocked),
            closed: (!same_closed).then_some(closed),
        };
        tx.commit().await?;
        around.version = match known {
            Some((had, since)) if *had == held => since.code.into(),
            _ => {
                let mut table = self.table.lock().unwrap();
                // Excluded meanwhile: a version nobody knows, so everything next time.
                let phone = table.listeners.get_mut(&me.id);
                phone.map(|p| p.updates.send(held)).unwrap_or_default()
            }
        };
        Ok(around)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    place: Option<Cell>,
    // The version of the last answer that arrived. Without one, everything.
    since: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Note {
    text: String,
    // 32 random digits, the same when the same message is sent again.
    code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    reason: Reason,
}

// A header and not a field of the body: the first servers refuse fields they do not know.
const PARTIAL: &str = "vybe-partial";

async fn around(
    State(app): State<App>,
    headers: HeaderMap,
    Json(look): Json<Look>,
) -> Result<Json<Around>> {
    let key = hash(&headers)?;
    let since = look.since.as_deref().map(|code| Since {
        code,
        partial: headers.contains_key(PARTIAL),
    });
    Ok(Json(app.around(&key, look.place, since, Now::new()).await?))
}

async fn note(
    State(app): State<App>,
    Path(person): Path<String>,
    headers: HeaderMap,
    Json(note): Json<Note>,
) -> Result<StatusCode> {
    let key = hash(&headers)?;
    let code = unhex(&note.code).filter(|code| code.len() == 16);
    let code = code.ok_or(StatusCode::BAD_REQUEST)?;
    if !valid(&note.text, TEXT) {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    app.write(&key, &person, &note.text, &code, Now::new())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ignore(
    State(app): State<App>,
    Path(person): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    app.ignore(&hash(&headers)?, &person, Now::new()).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn block(
    State(app): State<App>,
    Path(person): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    app.block(&hash(&headers)?, &person, Now::new()).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn unblock(
    State(app): State<App>,
    Path(person): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    app.unblock(&hash(&headers)?, &person, Now::new()).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn report(
    State(app): State<App>,
    Path(person): Path<String>,
    headers: HeaderMap,
    Json(report): Json<Report>,
) -> Result<StatusCode> {
    let key = hash(&headers)?;
    let (_, blocked) = app.report(&key, &person, report.reason, Now::new()).await?;
    Ok(match blocked {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(blocks::Full) => StatusCode::INSUFFICIENT_STORAGE,
    })
}

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/me/nearby", post(around))
        .route("/api/people/{person}/note", post(note))
        .route("/api/people/{person}/ignore", post(ignore))
        .route("/api/people/{person}/block", post(block))
        .route("/api/people/{person}/unblock", post(unblock))
        .route("/api/people/{person}/report", post(report))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{grid::PLACE_TTL, playback::Update};
    use serde_json::json;
    use std::{collections::HashMap, time::Duration};

    pub const LAT: f64 = 45.4642;
    pub const LON: f64 = 9.19;
    // The longest a crossing can stay hidden.
    pub const SETTLED: Duration = Duration::from_secs(45);

    pub fn spot(lat: f64, lon: f64) -> Option<Cell> {
        serde_json::from_value(json!({"lat":lat,"lon":lon})).unwrap()
    }

    pub fn here() -> Option<Cell> {
        north(0.0)
    }

    pub fn north(meters: f64) -> Option<Cell> {
        spot(LAT + meters / 111_195.0, LON)
    }

    pub fn update(title: &str, artist: &str) -> Update {
        serde_json::from_value(json!({"name":"Echo","avatar":1,"adult":true,"sharing":true,
            "song":{"title":title,"artist":artist}}))
        .unwrap()
    }

    pub fn paused() -> Update {
        serde_json::from_value(
            json!({"name":"Echo","avatar":1,"adult":true,"sharing":false,"song":null}),
        )
        .unwrap()
    }

    // Metres north and east of the usual place.
    pub fn at(north: f64, east: f64) -> Option<Cell> {
        const METER: f64 = 1.0 / 111_195.0;
        spot(
            LAT + north * METER,
            LON + east * METER / LAT.to_radians().cos(),
        )
    }

    // Phones 1, 2, 3… in the same place, each with its own song. All have looked around.
    fn crowd(songs: &[(&str, &str)], now: Instant) -> Table {
        let mut table = Table::default();
        for (id, (title, artist)) in (1..).zip(songs) {
            table.store(id, &update(title, artist), now);
            around(&mut table, id, here(), now);
        }
        table
    }

    #[derive(Debug, PartialEq)]
    struct View {
        visible: bool,
        limited: bool,
        // Without what only the database knows: who they are, instead of a handle.
        people: Vec<(i64, u8, String, Match)>,
    }

    fn around(table: &mut Table, id: i64, place: Option<Cell>, now: Instant) -> View {
        let (limited, near) = table.look(id, place, &HashSet::new(), now);
        let people = near.iter().flatten();
        View {
            visible: near.is_some(),
            limited,
            people: people
                .map(|p| (p.id, p.avatar, p.song.title.clone(), p.affinity))
                .collect(),
        }
    }

    fn seen(table: &mut Table, id: i64, now: Instant) -> Vec<(i64, Match)> {
        let view = around(table, id, None, now);
        view.people.iter().map(|p| (p.0, p.3)).collect()
    }

    // Phone 1 stays, phone 3 waits 500 metres away, phone 2 walks from one to the
    // other at second 0 and everybody keeps asking: when does each list change?
    fn crossing(now: Instant, extra: impl Fn(&mut Table, u64, Instant)) -> [Option<u64>; 2] {
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        table.store(3, &update("Three", "C"), now);
        around(&mut table, 3, north(500.0), now);
        let start = now + Duration::from_secs(20);
        let mut changed = [None; 2];
        for s in 0..=60 {
            let now = start + Duration::from_secs(s);
            around(&mut table, 2, north(500.0), now);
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
        table.store(1, &update("Intro", "the xx"), now);
        assert_eq!(
            seen(&mut table, 1, now),
            [
                (2, Match::Song),
                (4, Match::Recent),
                (5, Match::None),
                (3, Match::None)
            ]
        );
        table.store(1, &update("Wait", "M83"), now);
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
            around(&mut table, 2, north(meters), now);
            now += SETTLED;
            table.store(1, &update("One", "A"), now);
            table.store(2, &update("Two", "B"), now);
            assert_eq!(seen(&mut table, 1, now).len(), count, "{meters} m");
            assert_eq!(seen(&mut table, 2, now).len(), count, "{meters} m");
        }
        // Pausing drops the position: nobody is seen without being visible.
        table.store(2, &paused(), now);
        assert!(seen(&mut table, 1, now).is_empty());
        assert!(!around(&mut table, 2, here(), now).visible);
        let later = now + PLACE_TTL;
        table.store(2, &update("Two", "B"), later);
        around(&mut table, 2, here(), later);
        assert!(!around(&mut table, 1, None, later).visible);
    }

    // Phone 1 closes VYBE at second 0 and keeps listening: its song and the requests in the
    // background go on without a position. Phone 2 stays with VYBE open. Until this second.
    fn closed(seconds: u64, now: Instant) -> (Table, Instant) {
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        for s in (30..=seconds).step_by(30) {
            let now = now + Duration::from_secs(s);
            table.store(1, &update("One", "A"), now);
            table.store(2, &update("Two", "B"), now);
            around(&mut table, 1, None, now);
            around(&mut table, 2, here(), now);
            table.sweep(now);
        }
        (table, now + Duration::from_secs(seconds))
    }

    #[test]
    fn with_the_app_closed_a_place_lasts_half_an_hour() {
        let (mut table, now) = closed(30 * 60 - 1, Instant::now());
        assert_eq!(seen(&mut table, 2, now).len(), 1);
        assert!(around(&mut table, 1, None, now).visible);
        // Neither the song nor the requests without a position make it last longer.
        let now = now + Duration::from_secs(1);
        assert!(seen(&mut table, 2, now).is_empty());
        assert!(!around(&mut table, 1, None, now).visible);
        // Opening VYBE again shows it at once.
        assert!(around(&mut table, 1, here(), now).visible);
        assert_eq!(seen(&mut table, 2, now).len(), 1);
    }

    #[test]
    fn pausing_with_the_app_closed_hides_at_once() {
        let (mut table, now) = closed(20 * 60, Instant::now());
        assert_eq!(seen(&mut table, 2, now).len(), 1);
        table.store(1, &paused(), now);
        assert!(seen(&mut table, 2, now).is_empty());
        // Resuming does not bring the old place back.
        table.store(1, &update("One", "A"), now);
        assert!(seen(&mut table, 2, now).is_empty());
        assert!(!around(&mut table, 1, None, now).visible);
    }

    #[test]
    fn a_long_silence_does_not_allow_a_jump() {
        // Rome is about 480 kilometres away: more than an hour and a half at full speed.
        let rome = spot(41.9, 12.49);
        // While the old place is shown, once it is not, and until it is forgotten.
        for (minutes, shown) in [(29, true), (31, false), (59, false)] {
            let (mut table, now) = closed(minutes * 60, Instant::now());
            assert_eq!(around(&mut table, 1, rome, now).visible, shown);
            let later = now + SETTLED;
            table.store(1, &update("One", "A"), later);
            table.store(3, &update("Three", "C"), later);
            around(&mut table, 3, rome, later);
            assert!(seen(&mut table, 3, later).is_empty(), "{minutes} min");
            // The attempt does not make the old place last longer.
            let expiry = now + Duration::from_secs(60);
            assert!(!around(&mut table, 1, None, expiry).visible);
        }
        let (mut table, now) = closed(60 * 60, Instant::now());
        assert!(around(&mut table, 1, rome, now).visible);
    }

    #[test]
    fn whoever_walked_away_leaves_the_old_place_when_they_return() {
        let (mut table, now) = closed(20 * 60, Instant::now());
        // Still shown where it was, until VYBE is opened elsewhere and the crossing is due.
        assert_eq!(seen(&mut table, 2, now).len(), 1);
        around(&mut table, 1, north(1000.0), now);
        assert_eq!(seen(&mut table, 2, now).len(), 1);
        assert!(seen(&mut table, 2, now + SETTLED).is_empty());
    }

    #[test]
    fn closing_the_app_does_not_reset_the_limit() {
        let start = Instant::now();
        // Seconds of silence, then cells seen again for free and new ones to pay for.
        for silence in [29 * 60, 31 * 60] {
            let mut table = Table::default();
            let mut now = start;
            let mut step = 0;
            // Straight ahead, nine new cells every time, until the limit.
            loop {
                table.store(1, &update("One", "A"), now);
                around(&mut table, 1, north(f64::from(step) * 300.0), now);
                now += SETTLED;
                if around(&mut table, 1, None, now).limited {
                    break;
                }
                step += 1;
                assert!(step < 100);
            }
            now += Duration::from_secs(silence);
            // What came back meanwhile, and nothing for having been silent.
            let mut spent = 0;
            for _ in 0..100 {
                table.store(1, &update("One", "A"), now);
                step += 1;
                around(&mut table, 1, north(f64::from(step) * 300.0), now);
                now += Duration::from_secs(4);
                let trail = table.listeners[&1].trail.as_ref().unwrap();
                if trail.cells().last() != north(f64::from(step) * 300.0) {
                    break;
                }
                spent += 9;
            }
            assert!((72..=90).contains(&spent), "{silence} s: {spent}");
        }
    }

    #[test]
    fn using_the_app_does_not_keep_a_song_alive() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        for (seconds, count) in [(60, 1), (99, 1), (100, 0)] {
            let later = now + Duration::from_secs(seconds);
            around(&mut table, 2, None, later);
            assert_eq!(seen(&mut table, 1, later).len(), count, "{seconds} s");
        }
    }

    // How it used to be: every song read again for every request, everybody copied.
    fn compare_before(mine: Option<&Song>, recent: &VecDeque<String>, theirs: &Song) -> Match {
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

    fn people_before(
        table: &mut Table,
        me: i64,
        hidden: &HashSet<i64>,
        now: Instant,
    ) -> Option<Vec<Near>> {
        let viewer = table.listeners.get_mut(&me)?;
        let here = viewer.trail.as_ref()?.seen_in(now)?;
        let mine = viewer.current(now).cloned();
        let recent = viewer.recent.clone();
        let mut found: Vec<_> = here
            .around()
            .filter_map(|cell| Some((cell, table.cells.get(&cell)?)))
            .flat_map(|(cell, people)| people.iter().map(move |id| (cell, *id)))
            .filter_map(|(cell, id)| {
                let p = table.listeners.get_mut(&id)?;
                let (listen, avatar) = (p.listen, p.avatar);
                let here = p.trail.as_ref().and_then(|t| t.seen_in(now)) == Some(cell);
                if id == me || !here || hidden.contains(&id) {
                    return None;
                }
                let song = p.current(now)?;
                let near = Near {
                    id,
                    avatar,
                    affinity: compare_before(mine.as_ref(), &recent, song),
                    song: song.clone(),
                };
                Some((listen, near))
            })
            .collect();
        found.sort_by_key(|(listen, p)| Reverse((p.affinity, *listen)));
        Some(found.into_iter().map(|(_, p)| p).collect())
    }

    // Hundreds of phones that walk, pause, change song and fall silent at random.
    #[test]
    fn the_list_is_the_same_as_with_the_old_algorithm() {
        const PHONES: u32 = 400;
        const TITLES: [&str; 6] = [
            "Intro",
            "intro (Live)",
            "Intro - Remastered 2011",
            "Outro [Demo]",
            "Outro",
            "ÉTOILE",
        ];
        const ARTISTS: [&str; 7] = [
            "M83",
            "The xx feat. M83",
            "the XX",
            "Björk, Arca",
            "ARCA & Rosalía",
            "Franco Battiato",
            "Ólafur",
        ];
        type Seen = Vec<(i64, u8, String, String, Match)>;
        let flat = |people: Option<Vec<Near>>| -> Option<Seen> {
            let one = |p: Near| (p.id, p.avatar, p.song.title, p.song.artist, p.affinity);
            Some(people?.into_iter().map(one).collect())
        };
        let mut random = 5_u32;
        let mut next = |limit: u32| {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (random >> 16) % limit
        };
        let start = Instant::now();
        let mut table = Table::default();
        // The recent artists, as they used to be worked out at every update.
        let mut recent: HashMap<i64, VecDeque<String>> = HashMap::new();
        let (mut full, mut empty, mut invisible) = (0, 0, 0);
        let (mut near, mut far) = (0, 0);
        let mut kinds = [0; 4];
        let mut spent = [Duration::ZERO; 2];
        for round in 0..60 {
            let now = start + Duration::from_secs(round * 7);
            for _ in 0..if round == 0 { 2000 } else { 150 } {
                let id = i64::from(next(PHONES));
                // Most of them together, some alone.
                let spread = if id % 5 == 0 { 3000 } else { 260 };
                let place = at(f64::from(next(spread)), f64::from(next(spread)));
                match next(12) {
                    0 => table.store(id, &paused(), now),
                    1 => {
                        table.remove(id);
                        recent.remove(&id);
                    }
                    2..=6 => drop(around(&mut table, id, place, now)),
                    _ => {
                        let mut update = update(
                            TITLES[next(6) as usize],
                            &format!(
                                "{}{}",
                                ARTISTS[next(7) as usize],
                                ["", "!"][next(2) as usize]
                            ),
                        );
                        update.avatar = next(4) as u8;
                        table.store(id, &update, now);
                        let recent = recent.entry(id).or_default();
                        for artist in artists(&update.song.unwrap().artist) {
                            recent.retain(|known| *known != artist);
                            recent.push_front(artist);
                        }
                    }
                }
            }
            for (id, phone) in &table.listeners {
                let before = recent.get(id).cloned().unwrap_or_default();
                assert_eq!(phone.recent, before, "round {round}, phone {id}");
            }
            for _ in 0..25 {
                let me = i64::from(next(PHONES));
                let hidden: HashSet<_> = (0..next(40)).map(|_| i64::from(next(PHONES))).collect();
                let clock = Instant::now();
                let new = flat(table.people(me, &hidden, now));
                let middle = Instant::now();
                let old = flat(people_before(&mut table, me, &hidden, now));
                spent[0] += middle - clock;
                spent[1] += middle.elapsed();
                full += i32::from(old.as_ref().is_some_and(|p| p.len() > SHOWN));
                empty += i32::from(old.as_ref().is_some_and(Vec::is_empty));
                invisible += i32::from(old.is_none());
                for person in old.iter().flatten() {
                    kinds[person.4 as usize] += 1;
                }
                let first = old.map(|people| people.into_iter().take(SHOWN).collect::<Vec<_>>());
                assert_eq!(new, first, "round {round}, phone {me}");
                // Somebody hidden is still seen: blocks are checked elsewhere.
                let all = people_before(&mut table, me, &HashSet::new(), now).unwrap_or_default();
                let all: HashSet<_> = all.iter().map(|p| p.id).collect();
                for other in 0..i64::from(PHONES) {
                    let sees = table.sees(me, other, now);
                    assert_eq!(
                        sees,
                        all.contains(&other),
                        "round {round}, {me} and {other}"
                    );
                    if sees { near += 1 } else { far += 1 }
                }
            }
        }
        println!("elenco: {:?} ora, {:?} prima", spent[0], spent[1]);
        // Every case was there.
        assert!(
            full > 100 && empty > 10 && invisible > 10,
            "{full} {empty} {invisible}"
        );
        assert!(kinds.iter().all(|k| *k > 100), "{kinds:?}");
        assert!(near > 1000 && far > 1000, "{near} {far}");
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
                    let (a, b) = (3, 4);
                    for id in [a, b] {
                        table.store(id, &update("Three", "C"), now);
                    }
                    for id in 1..=2 {
                        table.store(id, &paused(), now);
                    }
                    around(&mut table, b, spot(lat, lon), now);
                    answers.push(around(&mut table, a, spot(LAT + y, LON + x), now));
                }
            }
            answers
        };
        let target = sweep(45.4642, 9.19);
        assert!(target.iter().any(|a| !a.people.is_empty()));
        assert!(target.iter().any(|a| a.people.is_empty()));
        // About 40 metres away, in the same cell.
        assert_eq!(spot(45.4642, 9.19), spot(45.4639, 9.1903));
        assert!(target == sweep(45.4639, 9.1903));
    }

    #[test]
    fn impossible_moves_are_ignored() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let a = 1;
        // Another city, one second later: still where it was.
        let later = now + Duration::from_secs(1);
        around(&mut table, a, spot(41.9, 12.49), later);
        assert_eq!(seen(&mut table, 2, later).len(), 1);
        // Small steps in the same second do not add up to a long one.
        for step in 1..=20 {
            around(&mut table, a, north(f64::from(step) * 100.0), later);
        }
        let minute = now + Duration::from_secs(60);
        around(&mut table, 2, north(2000.0), minute);
        for (id, title) in [(1, "One"), (2, "Two")] {
            table.store(id, &update(title, "A"), minute);
        }
        let minute = minute + SETTLED;
        assert!(seen(&mut table, 2, minute).is_empty());
        // The same distance is fine once there was time to cover it.
        around(&mut table, a, north(2000.0), minute);
        let minute = minute + SETTLED;
        assert_eq!(seen(&mut table, 2, minute).len(), 1);
    }

    #[test]
    fn pausing_does_not_allow_a_jump() {
        let now = Instant::now();
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        table.store(2, &paused(), now);
        table.store(2, &update("Two", "B"), now);
        let view = around(&mut table, 2, spot(41.9, 12.49), now);
        assert!(!view.visible && view.people.is_empty());
        assert!(seen(&mut table, 1, now).is_empty());
        assert!(around(&mut table, 2, here(), now).visible);
        assert_eq!(seen(&mut table, 1, now).len(), 1);
    }

    #[test]
    fn the_grid_follows_moves_pauses_and_expiry() {
        let now = Instant::now();
        let after = |s: u64| now + Duration::from_secs(s);
        let mut table = crowd(&[("One", "A"), ("Two", "B")], now);
        let (a, b) = (1, 2);
        assert_eq!(
            (table.cells.len(), table.cells[&here().unwrap()].len()),
            (1, 2)
        );
        around(&mut table, a, north(500.0), after(10));
        assert_eq!(table.cells.len(), 2);
        table.store(a, &paused(), after(10));
        assert_eq!(table.cells.len(), 1);
        // The hidden cell is only kept for an hour, to tell a jump.
        table.sweep(after(3609));
        assert!(table.cells.is_empty() && table.listeners[&a].trail.is_some());
        table.sweep(after(3610));
        assert!(table.listeners.values().all(|p| p.trail.is_none()));
        // Whoever goes silent for a day leaves nothing, not even the recent artists.
        table.store(b, &update("Two", "B"), after(3610));
        table.sweep(after(24 * 60 * 60 + 10));
        assert!(table.listeners.keys().eq([&b]));
        table.remove(b);
        assert!(table.listeners.is_empty() && table.cells.is_empty());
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
                    let id = n as i64 + 1;
                    table.store(id, &update(&n.to_string(), "A"), now);
                    around(&mut table, id, *place, now);
                }
            }
            if seconds % 8 == 0 {
                table.store(spy, &paused(), now);
            }
            table.store(spy, &update("Spy", "S"), now);
            let people = around(&mut table, spy, spots[found], now).people;
            if people.iter().any(|p| p.2 == found.to_string()) {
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
                    table.store(1, &update("One", "A"), now);
                    let view = around(&mut table, 1, place, now);
                    assert!(view.visible && !view.limited, "{error} m, {seconds} s");
                }
            }
        }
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
                    table.store(id, &paused(), now);
                    table.store(id, &update("Spy", "S"), now);
                    let base = if id == 1 { 0.0 } else { 500.0 };
                    let step = if s % 2 == 0 { 5.0 } else { 0.0 };
                    around(table, id, north(base + step), now);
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
            table.store(2, &update("Two", "B"), start);
            around(&mut table, 2, edge(true), start);
            let mut shown = true;
            for s in 1..=80 {
                let now = start + Duration::from_secs(s);
                // Across at 9, back and across again until 27, then it stays outside.
                let inside = s < 9 || (s < 27 && s / 3 % 2 == 0);
                around(&mut table, 2, edge(inside), now);
                let shows = !seen(&mut table, 1, now).is_empty();
                assert!(shows || s >= 9 + 15, "{s} s");
                assert!(!shows || s <= 27 + 45, "{s} s");
                shown = shows;
            }
            assert!(!shown);
        }
    }
}
