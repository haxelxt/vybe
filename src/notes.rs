use super::{Error, Member, Room, Song, random};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TTL: Duration = Duration::from_secs(900);
const LIMIT: usize = 5;
const UNAVAILABLE: Error = (StatusCode::CONFLICT, "NOTE_UNAVAILABLE");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Confirmation {
    pub(super) listen: String,
}

struct Note {
    sender: String,
    recipient: String,
    target_listen: String,
    outgoing: String,
    incoming: String,
    from_song: Song,
    for_song: Song,
    deadline: Instant,
    expires: u64,
    resolved: bool,
}

#[derive(Default)]
pub(super) struct Notes {
    items: Vec<Note>,
    // Ogni coppia mantiene gli pseudonimi anche dopo la fine degli ascolti.
    pairs: BTreeMap<(String, String), (String, String)>,
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.min(b).to_owned(), a.max(b).to_owned())
}

impl Notes {
    pub(super) fn pairs(&self) -> usize {
        self.pairs.len()
    }
    pub(super) fn revealed(&self, a: &Member, b: &Member) -> bool {
        self.pairs.contains_key(&pair(&a.internal, &b.internal))
    }
    pub(super) fn expire(&mut self) {
        let now = Instant::now();
        self.items.retain(|n| n.deadline > now);
    }
    pub(super) fn leave(&mut self, id: &str) {
        self.items
            .retain(|n| n.resolved || (n.sender != id && n.recipient != id));
    }
    pub(super) fn pending(&self, me: &Member, listen: &str) -> bool {
        self.items
            .iter()
            .any(|n| !n.resolved && n.sender == me.internal && n.target_listen == listen)
    }
    fn resolve(&mut self, a: &Member, b: &Member) {
        let names = if a.internal < b.internal {
            (&a.name, &b.name)
        } else {
            (&b.name, &a.name)
        };
        self.pairs.insert(
            pair(&a.internal, &b.internal),
            (names.0.clone(), names.1.clone()),
        );
        for n in &mut self.items {
            if (n.sender == a.internal && n.recipient == b.internal)
                || (n.sender == b.internal && n.recipient == a.internal)
            {
                n.resolved = true;
            }
        }
    }
    pub(super) fn withdraw(&mut self, me: &Member, reference: &str) -> Result<(), Error> {
        let index = self
            .items
            .iter()
            .position(|n| !n.resolved && n.sender == me.internal && n.outgoing == reference)
            .ok_or(UNAVAILABLE)?;
        self.items.remove(index);
        Ok(())
    }
    pub(super) fn view(&self, me: &Member) -> Value {
        let mut received = Vec::new();
        let mut sent = Vec::new();
        let mut resolved = Vec::new();
        for n in &self.items {
            let mine = n.sender == me.internal;
            if !mine && n.recipient != me.internal {
                continue;
            }
            let mut item =
                json!({"for_song":n.for_song,"from_song":n.from_song,"expires_at":n.expires});
            if n.resolved {
                let key = pair(&n.sender, &n.recipient);
                let names = &self.pairs[&key];
                item["nickname"] = json!(if me.internal == key.0 {
                    &names.1
                } else {
                    &names.0
                });
                item["outgoing"] = json!(mine);
                resolved.push(item);
            } else if mine {
                item["ref"] = json!(n.outgoing);
                sent.push(item);
            } else {
                item["ref"] = json!(n.incoming);
                received.push(item);
            }
        }
        let mut names: Vec<_> = self
            .pairs
            .iter()
            .filter_map(|((a, b), (first, second))| {
                if a == &me.internal {
                    Some(second)
                } else if b == &me.internal {
                    Some(first)
                } else {
                    None
                }
            })
            .collect();
        names.sort();
        json!({"received":received,"sent":sent,"resolved":resolved,"names":names})
    }
}

impl Room {
    fn mark_sender(&mut self, key: &str) {
        let member = self.members.get_mut(key).unwrap();
        if !member.sent {
            member.sent = true;
            self.senders += 1;
        }
    }
    pub(super) fn reciprocate(&mut self, key: &str, reference: &str) -> Result<(), Error> {
        let me = &self.members[key];
        let note = self
            .notes
            .items
            .iter()
            .find(|n| !n.resolved && n.recipient == me.internal && n.incoming == reference)
            .ok_or(UNAVAILABLE)?;
        let other = self
            .members
            .values()
            .find(|m| m.internal == note.sender)
            .ok_or(UNAVAILABLE)?;
        self.notes.resolve(me, other);
        self.mark_sender(key);
        Ok(())
    }
    pub(super) fn send_note(
        &mut self,
        key: &str,
        listen: &str,
        confirmation: Confirmation,
    ) -> Result<(), Error> {
        let me = &self.members[key];
        let from_song = me
            .song
            .as_ref()
            .ok_or((StatusCode::CONFLICT, "SHARE_REQUIRED"))?;
        if confirmation.listen != me.listen {
            return Err((StatusCode::CONFLICT, "YOUR_SONG_CHANGED"));
        }
        let (target, for_song) = self
            .members
            .values()
            .find(|m| m.internal != me.internal && m.listen == listen)
            .and_then(|m| m.song.as_ref().map(|song| (m, song)))
            .ok_or((StatusCode::CONFLICT, "LISTEN_CHANGED"))?;
        if self.notes.pending(me, listen) {
            return Err((StatusCode::CONFLICT, "NOTE_PENDING"));
        }
        let known = self.notes.revealed(me, target);
        let reciprocal = self
            .notes
            .items
            .iter()
            .any(|n| !n.resolved && n.sender == target.internal && n.recipient == me.internal);
        // Il limite si applica solo se la nuova nota rimarrà in attesa.
        if !known
            && !reciprocal
            && self
                .notes
                .items
                .iter()
                .filter(|n| !n.resolved && n.sender == me.internal)
                .count()
                >= LIMIT
        {
            return Err((StatusCode::CONFLICT, "NOTE_LIMIT"));
        }
        let expires = (SystemTime::now() + TTL)
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        self.notes.items.push(Note {
            sender: me.internal.clone(),
            recipient: target.internal.clone(),
            target_listen: listen.to_owned(),
            outgoing: random::<16>(),
            incoming: random::<16>(),
            from_song: from_song.clone(),
            for_song: for_song.clone(),
            deadline: Instant::now() + TTL,
            expires: expires.min(self.expires),
            resolved: known,
        });
        if reciprocal {
            self.notes.resolve(me, target);
        }
        self.mark_sender(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms::{Action, Shared, run, tests::setup};
    use axum::http::HeaderMap;

    struct Party {
        state: Shared,
        code: String,
        sender: HeaderMap,
        first: HeaderMap,
        second: HeaderMap,
    }

    impl Party {
        fn new() -> Self {
            let (state, code, sender) = setup();
            let join = |name: &str| {
                let reply = state
                    .lock()
                    .unwrap()
                    .get_mut(&code)
                    .unwrap()
                    .enter(&code, name.into())
                    .unwrap()
                    .0;
                let mut h = HeaderMap::new();
                h.insert(
                    "authorization",
                    format!("Bearer {}", reply["token"].as_str().unwrap())
                        .parse()
                        .unwrap(),
                );
                h
            };
            let first = join("Bob");
            let second = join("Cam");
            let p = Self {
                state,
                code,
                sender,
                first,
                second,
            };
            p.play(&p.sender, 0);
            p
        }
        fn act(&self, user: &HeaderMap, action: Action) -> Value {
            run(self.state.clone(), user.clone(), action).unwrap().0
        }
        fn play(&self, user: &HeaderMap, i: usize) -> String {
            self.act(
                user,
                Action::Manual(Some(Song {
                    title: i.to_string(),
                    artist: "Test".into(),
                    cover: 0,
                })),
            )["me"]["listen"]
                .as_str()
                .unwrap()
                .into()
        }
        fn send(&self, target: &HeaderMap, i: usize) -> Result<Value, Error> {
            let listen = self.act(&self.sender, Action::View)["me"]["listen"]
                .as_str()
                .unwrap()
                .into();
            run(
                self.state.clone(),
                self.sender.clone(),
                Action::Send(self.play(target, i), Confirmation { listen }),
            )
            .map(|v| v.0)
        }
        fn incoming(&self) -> String {
            self.act(&self.first, Action::View)["notes"]["received"][0]["ref"]
                .as_str()
                .unwrap()
                .into()
        }
        fn expire_first(&self) {
            self.state
                .lock()
                .unwrap()
                .get_mut(&self.code)
                .unwrap()
                .notes
                .items[0]
                .deadline = Instant::now();
        }
    }

    #[test]
    fn nessun_identificativo_personale_nelle_viste_anonime() {
        let p = Party::new();
        let first = p.send(&p.first, 1).unwrap();
        let next = p.send(&p.first, 2).unwrap();
        let received = p.act(&p.first, Action::View);
        let observer = p.act(&p.second, Action::View);
        let rooms = p.state.lock().unwrap();
        for response in [first, next, received, observer] {
            let text = response.to_string();
            for (token, member) in &rooms[&p.code].members {
                assert!(!text.contains(token));
                assert!(!text.contains(&member.internal));
                assert!(!text.contains(&member.name));
                assert!(!response["notes"].to_string().contains(&member.listen));
            }
        }
    }

    #[test]
    fn scadenza_delle_copie_non_revoca_i_nomi() {
        let p = Party::new();
        let sent = p.send(&p.first, 1).unwrap();
        let outgoing = sent["notes"]["sent"][0]["ref"].as_str().unwrap();
        p.act(&p.first, Action::Return(p.incoming()));
        assert_eq!(
            run(
                p.state.clone(),
                p.sender.clone(),
                Action::Withdraw(outgoing.into())
            )
            .unwrap_err(),
            UNAVAILABLE
        );
        p.expire_first();
        let after = p.act(&p.sender, Action::View);
        assert_eq!(after["notes"]["resolved"], json!([]));
        assert_eq!(after["notes"]["names"], json!(["Bob"]));
        assert_eq!(after["totals"]["pairs"], 1);
    }

    #[test]
    fn limite_globale_ritiro_scadenza_e_risoluzione() {
        let p = Party::new();
        for i in 1..=5 {
            p.send(&p.first, i).unwrap();
        }
        assert_eq!(p.send(&p.second, 6).unwrap_err().1, "NOTE_LIMIT");
        let sent = p.act(&p.sender, Action::View);
        p.act(
            &p.sender,
            Action::Withdraw(sent["notes"]["sent"][0]["ref"].as_str().unwrap().into()),
        );
        p.send(&p.second, 6).unwrap();
        p.expire_first();
        p.send(&p.second, 7).unwrap();
        let reply = p.incoming();
        p.act(&p.first, Action::Manual(None));
        let result = p.act(&p.first, Action::Return(reply));
        assert_eq!(result["notes"]["received"], json!([]));
        assert_eq!(result["notes"]["resolved"].as_array().unwrap().len(), 3);
        assert_eq!(result["notes"]["names"], json!(["Ada"]));
        for i in 8..=10 {
            p.send(&p.second, i).unwrap();
        }
        let known = p.send(&p.first, 11).unwrap();
        assert_eq!(known["notes"]["sent"].as_array().unwrap().len(), 5);
        assert_eq!(known["totals"]["pairs"], 1);
        assert_eq!(known["totals"]["senders"], 2);
        p.act(&p.second, Action::Leave);
        let after = p.act(&p.sender, Action::View);
        assert_eq!(after["notes"]["sent"], json!([]));
        assert_eq!(after["totals"]["pairs"], 1);
    }

    #[test]
    fn note_invalide_non_rivelano() {
        for cause in ["scadenza", "ritiro", "uscita"] {
            let p = Party::new();
            let sent = p.send(&p.first, 1).unwrap();
            let incoming = p.incoming();
            let mine = sent["me"]["listen"].as_str().unwrap().to_string();
            match cause {
                "scadenza" => p.expire_first(),
                "ritiro" => {
                    p.act(
                        &p.sender,
                        Action::Withdraw(sent["notes"]["sent"][0]["ref"].as_str().unwrap().into()),
                    );
                }
                _ => {
                    p.act(&p.sender, Action::Leave);
                }
            }
            assert_eq!(
                run(p.state.clone(), p.first.clone(), Action::Return(incoming)).unwrap_err(),
                UNAVAILABLE
            );
            if cause != "uscita" {
                let listen = p.play(&p.first, 1);
                let view = p.act(&p.first, Action::Send(mine, Confirmation { listen }));
                assert_eq!(view["notes"]["names"], json!([]));
                assert_eq!(view["notes"]["sent"].as_array().unwrap().len(), 1);
            }
        }
    }
}
