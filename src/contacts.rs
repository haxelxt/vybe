//! How a viewer refers to the people they met: random, different for every viewer
//! and, after an hour apart, for every meeting.
use crate::playback::{Device, Song};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

// Apart for this long, the next meeting is with somebody new.
const APART: Duration = Duration::from_secs(60 * 60);
// How long somebody met can still be blocked and reported.
const RETENTION: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const SWEEP: Duration = Duration::from_secs(60);
// Beyond these the oldest meetings go first, a hundredth at a time.
const PER_VIEWER: usize = 2_000;
const TOTAL: usize = 100_000;

/// One meeting, with only what the viewer saw then: using an old handle must not
/// tell anything newer.
pub struct Contact {
    pub handle: String,
    // Only to keep lists in a stable order.
    pub since: u64,
    pub avatar: u8,
    pub song: Option<Song>,
    seen: Instant,
    // Blocked under another handle: this one must not come back either.
    retired: bool,
}

/// Whether a note, a chat or a block of theirs ties a viewer to a person.
type Tied<'a> = &'a dyn Fn(&Device, &Device) -> bool;
type People = HashMap<Device, Vec<Contact>>;

/// Kept apart from the profiles: a missing one would tell that somebody has not
/// used VYBE for a day.
#[derive(Default)]
pub struct Contacts {
    // For every person the newest meeting is the last.
    met: HashMap<Device, People>,
    total: usize,
    meetings: u64,
    swept: Option<Instant>,
}

fn random() -> String {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).expect("Nessuna fonte di numeri casuali");
    crate::nearby::hex(&bytes)
}

fn count(people: &People) -> usize {
    people.values().map(Vec::len).sum()
}

impl Contacts {
    /// The people a viewer met, each with the latest meeting.
    pub fn of(&self, viewer: &Device) -> impl Iterator<Item = (&Device, &Contact)> {
        let people = self.met.get(viewer).into_iter().flatten();
        people.filter_map(|(person, all)| Some((person, all.last()?)))
    }

    /// Somebody appears to the viewer, with a song if in the list and without one
    /// if they wrote. From here on the viewer can block and report them.
    pub fn meet(
        &mut self,
        viewer: Device,
        person: Device,
        (avatar, song): (u8, Option<Song>),
        tied: Tied,
        now: Instant,
    ) -> String {
        let all = self.met.entry(viewer).or_default().get_mut(&person);
        if let Some(contact) = all.and_then(|all| all.last_mut())
            && contact.current(tied(&viewer, &person), now)
        {
            contact.seen = now;
            contact.avatar = avatar;
            contact.song = song.or(contact.song.take());
            return contact.handle.clone();
        }
        self.make_room(&viewer, tied);
        self.meetings += 1;
        self.total += 1;
        let handle = random();
        let contact = Contact {
            handle: handle.clone(),
            since: self.meetings,
            avatar,
            song,
            seen: now,
            retired: false,
        };
        let people = self.met.entry(viewer).or_default();
        people.entry(person).or_default().push(contact);
        handle
    }

    /// Only among the viewer's own: somebody else's handle is worth nothing. The
    /// flag is false for a handle left from an earlier meeting.
    pub fn find(
        &self,
        viewer: &Device,
        handle: &str,
        tied: Tied,
        now: Instant,
    ) -> Option<(Device, bool, &Contact)> {
        self.met.get(viewer)?.iter().find_map(|(person, all)| {
            let index = all.iter().position(|contact| contact.handle == handle)?;
            let tied = index + 1 == all.len() && tied(viewer, person);
            let contact = &all[index];
            let current = index + 1 == all.len() && contact.current(tied, now);
            contact
                .kept(tied, now)
                .then_some((*person, current, contact))
        })
    }

    /// The next meeting with this person gets a new handle.
    pub fn retire(&mut self, viewer: &Device, person: &Device) {
        let people = self.met.get_mut(viewer);
        if let Some(contact) = people.and_then(|p| p.get_mut(person)?.last_mut()) {
            contact.retired = true;
        }
    }

    pub fn sweep(&mut self, tied: Tied, now: Instant) {
        if self
            .swept
            .is_some_and(|last| now.duration_since(last) < SWEEP)
        {
            return;
        }
        self.swept = Some(now);
        for viewer in self.met.keys().copied().collect::<Vec<_>>() {
            self.keep(&viewer, tied, |contact| contact.kept(false, now));
        }
    }

    // The latest meeting with somebody tied to the viewer stays in any case.
    fn keep(&mut self, viewer: &Device, tied: Tied, wanted: impl Fn(&Contact) -> bool) {
        let Some(people) = self.met.get_mut(viewer) else {
            return;
        };
        people.retain(|person, all| {
            let last = all.last().map(|contact| contact.since);
            let tied = tied(viewer, person);
            let before = all.len();
            all.retain(|c| wanted(c) || (tied && Some(c.since) == last));
            self.total -= before - all.len();
            !all.is_empty()
        });
        if people.is_empty() {
            self.met.remove(viewer);
        }
    }

    fn make_room(&mut self, viewer: &Device, tied: Tied) {
        let mine = self.met.get(viewer).map_or(0, count);
        let (viewers, limit) = if mine >= PER_VIEWER {
            (vec![*viewer], PER_VIEWER)
        } else if self.total >= TOTAL {
            (self.met.keys().copied().collect(), TOTAL)
        } else {
            return;
        };
        let mut ages: Vec<_> = viewers
            .iter()
            .filter_map(|viewer| self.met.get(viewer))
            .flat_map(|people| people.iter())
            .flat_map(|(_, all)| all.iter().map(|c| (c.seen, c.since)))
            .collect();
        let (_, oldest, _) = ages.select_nth_unstable(limit / 100);
        let oldest = *oldest;
        for viewer in viewers {
            self.keep(&viewer, tied, |c| (c.seen, c.since) > oldest);
        }
    }
}

impl Contact {
    fn current(&self, tied: bool, now: Instant) -> bool {
        !self.retired && (tied || now.duration_since(self.seen) < APART)
    }

    fn kept(&self, tied: bool, now: Instant) -> bool {
        tied || now.duration_since(self.seen) < RETENTION
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::block;

    #[test]
    fn room_is_made_by_forgetting_the_oldest_meetings() {
        let start = Instant::now();
        let (viewer, other) = (block(0).person, block(1).person);
        let friend = block(5).person;
        let tied = |_: &Device, person: &Device| *person == friend;
        let mut contacts = Contacts::default();
        let meet = |contacts: &mut Contacts, viewer, n: usize| {
            let now = start + Duration::from_secs(n as u64);
            contacts.meet(viewer, block(n).person, (0, None), &tied, now)
        };
        let now = start + Duration::from_secs(PER_VIEWER as u64);
        let kept = meet(&mut contacts, other, 2);
        let handles: Vec<_> = (2..PER_VIEWER + 3)
            .map(|n| meet(&mut contacts, viewer, n))
            .collect();
        assert!(count(&contacts.met[&viewer]) <= PER_VIEWER);
        let known = |handle: &str| contacts.find(&viewer, handle, &tied, now).is_some();
        // The very oldest are gone, not the one with a chat nor the recent ones.
        assert!(!known(&handles[0]) && known(&handles[3]) && known(&handles[100]));
        assert!(known(handles.last().unwrap()));
        assert!(contacts.find(&other, &kept, &tied, now).is_some());
    }

    #[test]
    fn everybody_together_has_a_limit_too() {
        let now = Instant::now();
        let mut contacts = Contacts::default();
        for n in 0..TOTAL + 1500 {
            let viewer = block(1_000_000 + n / 1000).person;
            contacts.meet(viewer, block(n).person, (0, None), &|_, _| false, now);
        }
        let total: usize = contacts.met.values().map(count).sum();
        assert_eq!(total, contacts.total);
        assert!(total <= TOTAL && total > TOTAL * 9 / 10);
    }

    #[test]
    fn sweeping_frees_the_memory() {
        let now = Instant::now();
        let mut contacts = Contacts::default();
        contacts.meet([1; 32], [2; 32], (0, None), &|_, _| false, now);
        contacts.sweep(&|_, _| true, now + RETENTION);
        assert_eq!(contacts.met.len(), 1);
        contacts.sweep(&|_, _| false, now + RETENTION + SWEEP);
        assert!(contacts.met.is_empty());
    }
}
