//! One moment, for what lives in memory and for what must outlive a restart.
use std::{
    ops::Add,
    time::{Duration, Instant},
};
use time::OffsetDateTime;

#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub tick: Instant,
    pub time: OffsetDateTime,
}

impl Now {
    pub fn new() -> Self {
        let time = OffsetDateTime::now_utc();
        // As precise as the database, or a value read back would differ.
        let micros = time.nanosecond() / 1000 * 1000;
        Self {
            tick: Instant::now(),
            time: time.replace_nanosecond(micros).unwrap_or(time),
        }
    }
}

impl Add<Duration> for Now {
    type Output = Self;

    fn add(self, later: Duration) -> Self {
        Self {
            tick: self.tick + later,
            time: self.time + later,
        }
    }
}
