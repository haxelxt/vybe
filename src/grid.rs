//! Positions as cells of about 100 metres: nothing more precise is ever kept.
use serde::Deserialize;
use std::{
    collections::{HashMap, VecDeque},
    f64::consts::PI,
    time::{Duration, Instant},
};

const EARTH: f64 = 6_371_000.0;
const SIDE: f64 = 100.0;
const ROWS: u32 = (PI * EARTH / SIDE) as u32;
// Phones report their position only while VYBE is on screen: whoever closes it to listen
// stays in the lists this long, even after walking away.
pub const PLACE_TTL: Duration = Duration::from_secs(30 * 60);
// How long the last cell can still disprove a jump, even while hidden.
const TRAIL_TTL: Duration = Duration::from_secs(60 * 60);
// A fast train, in metres per second, plus the error of two GPS fixes.
const SPEED: f64 = 300.0 / 3.6;
const SLACK: f64 = 300.0;
// Cells a phone may look at: at once, and more with every hour. Each position shows
// nine of them. Walking for an hour takes fewer, even with fixes 100 metres off;
// four square kilometres take 400.
const CELLS: f64 = 80.0;
const CELLS_PER_HOUR: f64 = 320.0;
// Looking again within this time is free.
const REMEMBERED: Duration = Duration::from_secs(60 * 60);
// A shown cell can always disprove a jump, and looking from it was paid for.
const _: () = assert!(PLACE_TTL.as_secs() < TRAIL_TTL.as_secs());
const _: () = assert!(PLACE_TTL.as_secs() < REMEMBERED.as_secs());

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Place {
    lat: f64,
    lon: f64,
}

/// Never sent back. Exact coordinates do not outlive the parsing of a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "Place")]
pub struct Cell {
    row: u32,
    column: u32,
}

impl TryFrom<Place> for Cell {
    type Error = &'static str;

    fn try_from(place: Place) -> Result<Self, Self::Error> {
        if !(place.lat.abs() <= 90.0 && place.lon.abs() <= 180.0) {
            return Err("INVALID_PLACE");
        }
        let row = ((place.lat + 90.0) / 180.0 * f64::from(ROWS)) as u32;
        let row = row.min(ROWS - 1);
        let columns = columns(row);
        let column = ((place.lon + 180.0) / 360.0 * f64::from(columns)) as u32;
        // 180° east and west are the same meridian.
        Ok(Self {
            row,
            column: column % columns,
        })
    }
}

fn latitude(row: f64) -> f64 {
    (row / f64::from(ROWS) - 0.5) * PI
}

// Meridians converge: each row has as many columns as fit at its narrower edge,
// rounded down so that rows share the same columns for tens of kilometres. Cells
// get at most 1/64 wider.
fn columns(row: u32) -> u32 {
    let row = f64::from(row);
    let narrow = latitude(row).cos().min(latitude(row + 1.0).cos());
    let exact = ((2.0 * PI * EARTH * narrow / SIDE) as u32).max(1);
    let spare = exact.ilog2().saturating_sub(6);
    exact >> spare << spare
}

impl Cell {
    /// The cell itself and the eight around it. Where the number of columns
    /// changes, every cell of the next row less than one column away: anyone
    /// within 100 metres is always included.
    pub fn around(self) -> impl Iterator<Item = Cell> {
        let (n, column) = (i64::from(columns(self.row)), i64::from(self.column));
        (self.row.saturating_sub(1)..=(self.row + 1).min(ROWS - 1)).flat_map(move |row| {
            let m = i64::from(columns(row));
            let wide = n.min(m);
            let first = (m * (column * wide - n)).div_euclid(n * wide);
            let last = (m * ((column + 1) * wide + n) - 1).div_euclid(n * wide);
            (first..=last.min(first + m - 1)).map(move |column| Cell {
                row,
                column: column.rem_euclid(m) as u32,
            })
        })
    }

    // Between the centres of the two cells.
    fn meters(self, other: Cell) -> f64 {
        let center = |cell: Cell| {
            let turn = (f64::from(cell.column) + 0.5) / f64::from(columns(cell.row));
            (latitude(f64::from(cell.row) + 0.5), turn * 2.0 * PI)
        };
        let ((a, from), (b, to)) = (center(self), center(other));
        let lat = ((b - a) / 2.0).sin().powi(2);
        let lon = ((to - from) / 2.0).sin().powi(2);
        2.0 * EARTH * (lat + a.cos() * b.cos() * lon).sqrt().min(1.0).asin()
    }
}

// Crossing the edge of a cell shows later, by a time drawn once for each crossing.
const DELAY: Duration = Duration::from_secs(15);
const DELAY_SPREAD: Duration = Duration::from_secs(30);

fn delay() -> Duration {
    let mut bytes = [0; 4];
    getrandom::fill(&mut bytes).expect("Nessuna fonte di numeri casuali");
    DELAY + DELAY_SPREAD.mul_f64(f64::from(u32::from_le_bytes(bytes)) / f64::from(u32::MAX))
}

/// From when a phone counts as being in a cell, or in none beyond its budget.
#[derive(Clone, Copy)]
struct Crossing {
    to: Option<Cell>,
    due: Instant,
}

/// The last credible cell of a phone, and those the others are told about.
#[derive(Clone)]
pub struct Trail {
    cell: Cell,
    at: Instant,
    // Metres it may cover at once, on top of those the elapsed time allows.
    slack: f64,
    // False after a pause: the cell only serves to disprove a jump.
    shown: bool,
    // In order. The last one due is where the phone counts as being, for its own
    // list and for everybody else's.
    crossings: VecDeque<Crossing>,
}

impl Trail {
    pub fn new(cell: Cell, now: Instant) -> Self {
        Self {
            cell,
            at: now,
            slack: SLACK,
            shown: true,
            crossings: VecDeque::new(),
        }
    }

    pub fn fresh(&self, now: Instant) -> bool {
        self.shown && now.duration_since(self.at) < PLACE_TTL
    }

    pub fn expired(&self, now: Instant) -> bool {
        now.duration_since(self.at) >= TRAIL_TTL
    }

    fn place(&self, now: Instant) -> Option<&Crossing> {
        let last = self.crossings.iter().rfind(|c| c.due <= now);
        last.filter(|_| self.fresh(now))
    }

    pub fn seen_in(&self, now: Instant) -> Option<Cell> {
        self.place(now)?.to
    }

    /// The phone may not look at any more cells: it sees nobody and nobody sees it.
    pub fn limited(&self, now: Instant) -> bool {
        self.place(now).is_some_and(|place| place.to.is_none())
    }

    /// Every cell the phone is in or about to be.
    pub fn cells(&self) -> impl Iterator<Item = Cell> {
        self.crossings.iter().filter_map(|c| c.to)
    }

    /// The first position after a pause or a long silence is no crossing.
    pub fn cross(&mut self, to: Option<Cell>, now: Instant) {
        if let Some(current) = self.crossings.iter().rposition(|c| c.due <= now) {
            self.crossings.drain(..current);
        }
        let due = match self.crossings.back() {
            Some(last) if last.to == to => return,
            Some(_) => now + delay(),
            None => now,
        };
        self.crossings.push_back(Crossing { to, due });
    }

    pub fn hide(&mut self) {
        self.shown = false;
        self.crossings.clear();
    }

    /// None if nobody could have got there in the meantime. The slack is spent by
    /// moving and comes back with time, or many short jumps would make a long one.
    pub fn follow(&self, cell: Cell, now: Instant) -> Option<Self> {
        if self.expired(now) {
            return Some(Self::new(cell, now));
        }
        let reach = self.slack + SPEED * now.duration_since(self.at).as_secs_f64();
        let left = reach - self.cell.meters(cell);
        (left >= 0.0).then(|| Self {
            slack: left.min(SLACK),
            crossings: self.crossings.clone(),
            ..Self::new(cell, now)
        })
    }
}

/// How much of the map a phone may still explore. Belongs to the profile: neither a
/// pause nor an old position fills it up.
pub struct Budget {
    left: f64,
    at: Instant,
    looked: HashMap<Cell, Instant>,
}

impl Budget {
    pub fn new(now: Instant) -> Self {
        Self {
            left: CELLS,
            at: now,
            looked: HashMap::new(),
        }
    }

    pub fn forget(&mut self, now: Instant) {
        self.looked
            .retain(|_, last| now.duration_since(*last) < REMEMBERED);
    }

    /// Pays for the cells visible from here, or for none if they are too many.
    pub fn look(&mut self, cell: Cell, now: Instant) -> bool {
        let hours = now.duration_since(self.at).as_secs_f64() / 3600.0;
        self.left = (self.left + hours * CELLS_PER_HOUR).min(CELLS);
        self.at = now;
        self.forget(now);
        let unseen = cell.around().filter(|c| !self.looked.contains_key(c));
        let cost = unseen.count() as f64;
        if cost > self.left {
            return false;
        }
        self.left -= cost;
        self.looked.extend(cell.around().map(|c| (c, now)));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(lat: f64, lon: f64) -> Cell {
        Cell::try_from(Place { lat, lon }).unwrap()
    }

    fn near(a: Cell, b: Cell) -> bool {
        a.around().any(|c| c == b)
    }

    const METER: f64 = 180.0 / (PI * EARTH);

    #[test]
    fn everyone_within_100_metres_is_near_and_nobody_far_away() {
        // The number of columns changes near 45.1° north.
        let edge = (0..).find(|r| columns(150_000 + r) != columns(150_001 + r));
        let edge = latitude(f64::from(150_001 + edge.unwrap())).to_degrees();
        for start in [0.0, 45.4642, edge - 2000.0 * METER, -33.87, 69.65, 89.5] {
            for step in 0..500 {
                // Many positions inside a cell, across the 180° meridian too.
                let lat = start + f64::from(step) * 7.3 * METER;
                let lon = 179.99 + f64::from(step) * 11.7 * METER / lat.to_radians().cos();
                let here = cell(lat, if lon > 180.0 { lon - 360.0 } else { lon });
                for angle in 0..24 {
                    let (sin, cos) = (f64::from(angle) * PI / 12.0).sin_cos();
                    let there = |meters: f64| {
                        let lat = lat + meters * cos * METER;
                        let lon = lon + meters * sin * METER / lat.to_radians().cos();
                        cell(lat, if lon > 180.0 { lon - 360.0 } else { lon })
                    };
                    assert!(near(here, there(99.0)), "{lat} {angle}");
                    // Farther only where the number of columns changes.
                    assert!(!near(here, there(370.0)), "{lat} {angle}");
                    assert!(
                        start != 45.4642 || !near(here, there(290.0)),
                        "{lat} {angle}"
                    );
                }
            }
        }
    }

    #[test]
    fn being_near_is_mutual_and_counted_once() {
        for lat in [-90.0, -89.9995, -89.998, 0.0, 45.4642, 89.997, 90.0] {
            for lon in [-180.0, -179.9999, 0.0, 9.19, 180.0] {
                let here = cell(lat, lon);
                let around: Vec<_> = here.around().collect();
                assert!(around.contains(&here), "{lat} {lon}");
                for (i, other) in around.iter().enumerate() {
                    assert!(near(*other, here), "{lat} {lon}");
                    assert!(!around[..i].contains(other), "{lat} {lon}");
                }
            }
        }
        assert_eq!(cell(10.0, 180.0), cell(10.0, -180.0));
        assert_eq!(cell(45.4642, 9.19).around().count(), 9);
    }

    #[test]
    fn a_trail_allows_trains_and_gps_errors_but_not_teleports() {
        let now = Instant::now();
        let after = |s: u64| now + Duration::from_secs(s);
        let north = |meters: f64| cell(45.4642 + meters * METER, 9.19);
        let mut trail = Trail::new(north(0.0), now);
        // Two hours by train, and a fix that keeps jumping between cells.
        for s in (3..7200).step_by(3) {
            let error = if s % 2 == 0 { 100.0 } else { 0.0 };
            trail = trail
                .follow(north(s as f64 * 75.0 + error), after(s))
                .unwrap();
        }
        let trail = Trail::new(north(0.0), now);
        assert!(trail.follow(north(1000.0), after(1)).is_none());
        assert!(trail.follow(north(1000.0), after(10)).is_some());
        // After an hour of silence nothing is left to compare with.
        assert!(trail.follow(cell(-33.87, 151.2), after(3599)).is_none());
        assert!(trail.follow(cell(-33.87, 151.2), after(3600)).is_some());
    }
}
