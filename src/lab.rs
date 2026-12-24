use crate::rooms::{Member, Song};
use std::collections::HashMap;
pub const NAMES: [&str; 7] = ["Alex", "Giulia", "Luca", "Maya", "Nico", "Sofia", "Elia"];
pub fn seed(members: &mut HashMap<String, Member>) {
    let songs = [
        ("Midnight City", "M83"),
        ("After Hours", "The Weeknd"),
        ("505", "Arctic Monkeys"),
        ("BIRDS OF A FEATHER", "Billie Eilish"),
        ("Instant Crush", "Daft Punk"),
        ("Pink + White", "Frank Ocean"),
        ("Luna piena", "centomilacarie"),
    ];

    for (i, (title, artist)) in songs.into_iter().enumerate() {
        let mut member = Member::new(
            NAMES[i].into(),
            Some(Song {
                title: title.into(),
                artist: artist.into(),
                cover: i as u8,
            }),
        );
        member.order = i as u64 + 1;
        members.insert(format!("lab-{i}"), member);
    }
}
