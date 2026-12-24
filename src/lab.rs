use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const NAMES: [&str; 7] = ["Alex", "Giulia", "Luca", "Maya", "Nico", "Sofia", "Elia"];
const START: [(i32, i32); 7] = [
    (0, 0),
    (-12, -4),
    (14, 10),
    (32, -46),
    (-75, 52),
    (125, -35),
    (-425, 100),
];

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Song {
    title: String,
    artist: String,
    cover: usize,
}

use std::time::{Duration, Instant};

struct Person {
    automatic: bool,
    last_playing: Option<Instant>,
    active: bool,
    position: (i32, i32),
    song: Song,
    revision: u64,
    hearts: BTreeSet<usize>,
}

pub struct Lab(Vec<Person>);

#[derive(Serialize)]
pub struct Listener {
    id: usize,
    song: Song,
    revision: u64,
    liked: bool,
    band: &'static str,
}

#[derive(Serialize)]
pub struct View {
    automatic: bool,
    waiting: bool,
    names: &'static [&'static str],
    active: bool,
    position: (i32, i32),
    song: Song,
    hearts: Vec<usize>,
    nearby: Vec<Listener>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Automatic,
    Playback {
        song: Option<Song>,
    },
    Share {
        song: Song,
    },
    Visibility {
        active: bool,
    },
    Move {
        x: i32,
        y: i32,
    },
    ResetPosition,
    Heart {
        target: usize,
        revision: u64,
        liked: bool,
    },
}

pub type Outcome<T> = Result<T, &'static str>;

fn distance2(a: &Person, b: &Person) -> i32 {
    (a.position.0 - b.position.0).pow(2) + (a.position.1 - b.position.1).pow(2)
}

impl Default for Lab {
    fn default() -> Self {
        let songs = [
            ("Midnight City", "M83"),
            ("After Hours", "The Weeknd"),
            ("505", "Arctic Monkeys"),
            ("BIRDS OF A FEATHER", "Billie Eilish"),
            ("Instant Crush", "Daft Punk"),
            ("Pink + White", "Frank Ocean"),
            ("Luna piena", "centomilacarie"),
        ];
        Self(
            songs
                .into_iter()
                .enumerate()
                .map(|(i, (title, artist))| Person {
                    automatic: false,
                    last_playing: None,
                    active: true,
                    position: START[i],
                    revision: 1,
                    hearts: BTreeSet::new(),
                    song: Song {
                        title: title.into(),
                        artist: artist.into(),
                        cover: i,
                    },
                })
                .collect(),
        )
    }
}

impl Person {
    fn waiting(&self) -> bool {
        self.automatic && self.last_playing.is_none()
    }
    fn reset_listen(&mut self) {
        self.hearts.clear();
        self.revision += 1;
        self.last_playing = None;
    }
}
impl Lab {
    pub fn run(&mut self, id: usize, radius: i32, command: Option<Action>) -> Outcome<View> {
        if !matches!(radius, 20 | 150 | 1000) {
            return Err("Raggio non valido");
        }
        for p in &mut self.0 {
            if p.last_playing
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(12))
            {
                p.reset_listen();
            }
        }
        let me = self.0.get_mut(id).ok_or("Profilo inesistente")?;
        let incoming = matches!(command, Some(Action::Playback { .. }));
        if incoming && (!me.automatic || !me.active) {
            return Err("Sincronizzazione disattivata");
        }
        match command {
            Some(Action::Automatic) => {
                if !me.automatic {
                    me.reset_listen();
                    me.automatic = true;
                }
            }
            Some(Action::Playback { song: None }) => {
                if !me.waiting() {
                    me.reset_listen();
                }
            }
            Some(Action::Visibility { active }) => {
                me.active = active;
                if !active {
                    if me.automatic {
                        me.reset_listen();
                    }
                    for p in &mut self.0 {
                        p.hearts.remove(&id);
                    }
                }
            }
            Some(Action::ResetPosition) => me.position = START[id],
            Some(Action::Move { x, y }) => {
                if !(-2000..=2000).contains(&x) || !(-2000..=2000).contains(&y) {
                    return Err("Posizione fuori dalla simulazione");
                }
                me.position = (x, y);
            }
            Some(Action::Share { mut song })
            | Some(Action::Playback {
                song: Some(mut song),
            }) => {
                for field in [&mut song.title, &mut song.artist] {
                    *field = field.trim().to_owned();
                    if field.is_empty()
                        || field.chars().count() > 64
                        || field.chars().any(char::is_control)
                    {
                        return Err("Inserisci titolo e artista (1–64 caratteri)");
                    }
                }
                if song.cover > 6 {
                    return Err("Copertina non valida");
                }
                if me.song != song || me.automatic != incoming {
                    me.song = song;
                    me.reset_listen();
                }
                me.automatic = incoming;
                me.last_playing = incoming.then(Instant::now);
            }
            Some(Action::Heart {
                target,
                revision,
                liked,
            }) => {
                let other = self.0.get(target).ok_or("Profilo inesistente")?;
                let me = &self.0[id];
                if id == target
                    || (liked
                        && (!me.active
                            || other.waiting()
                            || !other.active
                            || distance2(me, other) > radius * radius))
                {
                    return Err("Profilo non disponibile nel radar");
                }
                if revision != other.revision {
                    return Err("Il brano è cambiato. Riprova.");
                }
                let hearts = &mut self.0[target].hearts;
                if liked {
                    hearts.insert(id);
                } else {
                    hearts.remove(&id);
                }
            }
            None => {}
        }
        let me = &self.0[id];
        let nearby = self
            .0
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                *i != id
                    && me.active
                    && p.active
                    && !p.waiting()
                    && distance2(me, p) <= radius * radius
            })
            .map(|(i, p)| Listener {
                id: i,
                song: p.song.clone(),
                revision: p.revision,
                liked: p.hearts.contains(&id),
                band: match distance2(me, p) {
                    0..=400 => "Entro 20 m",
                    401..=22500 => "Entro 150 m",
                    _ => "Entro 1 km",
                },
            })
            .collect();
        Ok(View {
            automatic: me.automatic,
            waiting: me.waiting(),
            names: &NAMES,
            active: me.active,
            position: me.position,
            song: me.song.clone(),
            hearts: me.hearts.iter().copied().collect(),
            nearby,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_updates_and_manual_override() {
        let mut lab = Lab::default();
        let packet = |title: &str| {
            Some(Action::Playback {
                song: Some(Song {
                    title: title.into(),
                    artist: "Test".into(),
                    cover: 0,
                }),
            })
        };
        assert!(lab.run(0, 150, packet("A")).is_err());
        assert!(lab.run(0, 150, Some(Action::Automatic)).unwrap().waiting);
        lab.run(0, 150, packet("A")).unwrap();
        let revision = lab.0[0].revision;
        let like = || {
            Some(Action::Heart {
                target: 0,
                revision,
                liked: true,
            })
        };
        lab.run(1, 150, like()).unwrap();
        assert_eq!(lab.run(0, 150, packet("A")).unwrap().hearts, vec![1]);
        assert!(lab.run(0, 150, packet("B")).unwrap().hearts.is_empty());
        assert!(lab.run(1, 150, like()).is_err());
        lab.run(0, 150, Some(Action::Playback { song: None }))
            .unwrap();
        assert!(
            !lab.run(1, 150, None)
                .unwrap()
                .nearby
                .iter()
                .any(|p| p.id == 0)
        );
        lab.run(0, 150, packet("B")).unwrap();
        lab.0[0].last_playing = Some(Instant::now() - Duration::from_secs(13));
        assert!(lab.run(0, 150, None).unwrap().waiting);
        lab.run(0, 150, Some(Action::Visibility { active: false }))
            .unwrap();
        assert!(lab.run(0, 150, packet("C")).is_err());
        lab.run(0, 150, Some(Action::Visibility { active: true }))
            .unwrap();
        let song = lab.0[0].song.clone();
        lab.run(0, 150, Some(Action::Share { song })).unwrap();
        assert!(lab.run(0, 150, packet("C")).is_err());
    }
    fn heart(liked: bool) -> Option<Action> {
        Some(Action::Heart {
            target: 1,
            revision: 1,
            liked,
        })
    }
    #[test]
    fn circles_include_boundary_and_follow_movement() {
        let mut lab = Lab::default();
        for (r, n) in [(20, 2), (150, 5), (1000, 6)] {
            assert_eq!(lab.run(0, r, None).unwrap().nearby.len(), n);
            lab.run(1, r, Some(Action::Move { x: r, y: 0 })).unwrap();
            assert!(lab.run(0, r, heart(true)).is_ok());
            lab.run(1, r, Some(Action::Move { x: r, y: 1 })).unwrap();
            assert!(lab.run(0, r, heart(true)).is_err());
            assert!(
                !lab.run(0, r, None)
                    .unwrap()
                    .nearby
                    .iter()
                    .any(|p| p.id == 1)
            );
            lab.run(1, r, Some(Action::ResetPosition)).unwrap();
        }
    }
    #[test]
    fn hearts_are_unique_reversible_and_bound_to_playback() {
        let mut lab = Lab::default();
        for liked in [true, true, false, true] {
            lab.run(0, 20, heart(liked)).unwrap();
            assert_eq!(
                lab.run(1, 20, None).unwrap().hearts.len(),
                usize::from(liked)
            );
        }
        let song = lab.run(0, 20, None).unwrap().song;
        assert!(
            lab.run(1, 20, Some(Action::Share { song }))
                .unwrap()
                .hearts
                .is_empty()
        );
        assert!(lab.run(0, 20, heart(true)).is_err());
    }
    #[test]
    fn invisible_and_self_reactions_are_blocked() {
        let mut lab = Lab::default();
        assert!(lab.run(1, 150, heart(true)).is_err());
        assert!(
            lab.run(1, 150, Some(Action::Visibility { active: false }))
                .unwrap()
                .nearby
                .is_empty()
        );
        assert!(lab.run(0, 150, heart(true)).is_err());
        assert_eq!(lab.run(0, 150, None).unwrap().nearby.len(), 4);
        assert!(lab.run(0, 2000, None).is_err());
        assert!(lab.run(10, 20, None).is_err());
    }
    #[test]
    fn ritiro_fuori_radar() {
        for (id, action) in [
            (1, Action::Move { x: 200, y: 0 }),
            (1, Action::Visibility { active: false }),
            (0, Action::Visibility { active: false }),
        ] {
            let mut lab = Lab::default();
            lab.run(0, 150, heart(true)).unwrap();
            lab.run(2, 150, heart(true)).unwrap();
            lab.run(id, 150, Some(action)).unwrap();
            assert!(lab.run(0, 150, heart(true)).is_err());
            lab.run(0, 150, heart(false)).unwrap();
            assert_eq!(lab.run(1, 150, None).unwrap().hearts, vec![2]);
        }
    }

    #[test]
    fn invisibilita_ritira_tutte_le_note_inviate() {
        let mut lab = Lab::default();
        for target in [1, 6] {
            lab.run(
                0,
                1000,
                Some(Action::Heart {
                    target,
                    revision: 1,
                    liked: true,
                }),
            )
            .unwrap();
        }
        lab.run(0, 20, Some(Action::Visibility { active: false }))
            .unwrap();
        assert!(lab.0.iter().all(|p| !p.hearts.contains(&0)));
    }

    #[test]
    fn ritiro_superato_preserva_la_nuova_nota() {
        let mut lab = Lab::default();
        let song = lab.0[0].song.clone();
        lab.run(1, 150, Some(Action::Share { song })).unwrap();
        lab.run(
            0,
            150,
            Some(Action::Heart {
                target: 1,
                revision: 2,
                liked: true,
            }),
        )
        .unwrap();
        assert!(lab.run(0, 150, heart(false)).is_err());
        assert_eq!(lab.run(1, 150, None).unwrap().hearts, vec![0]);
    }

    #[test]
    fn ordine_indipendente_dalla_posizione() {
        let mut lab = Lab::default();
        for x in [19, 1] {
            lab.run(1, 20, Some(Action::Move { x, y: 0 })).unwrap();
            let ids: Vec<_> = lab
                .run(0, 20, None)
                .unwrap()
                .nearby
                .into_iter()
                .map(|p| p.id)
                .collect();
            assert_eq!(ids, [1, 2]);
        }
    }
}
