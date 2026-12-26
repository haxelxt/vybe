//! What each phone already has, to send only the rest. Only in memory: after a restart
//! every phone starts again from everything.
use crate::{chats::Head, contacts::random, seal::hex};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// The chats, and only a hash of the two lists that are sent whole or not at all.
#[derive(PartialEq)]
pub struct Held {
    pub heads: Vec<Head>,
    pub blocked: [u8; 32],
    pub closed: [u8; 32],
}

pub fn digest(list: &impl Serialize) -> [u8; 32] {
    Sha256::digest(serde_json::to_vec(list).expect("Elenco non serializzabile")).into()
}

struct Version {
    code: String,
    held: Arc<Held>,
}

/// At most two versions of what a phone has: the last one the phone is known to have
/// and the last one sent, whose answer may have been lost.
#[derive(Default)]
pub struct Updates(Vec<Version>);

impl Updates {
    /// What the phone has, if it names a version that is still known.
    pub fn since(&mut self, code: &str) -> Option<Arc<Held>> {
        let index = self.0.iter().position(|v| v.code == code)?;
        // It got this one: it will never go back to those before.
        self.0.drain(..index);
        Some(self.0[0].held.clone())
    }

    /// The code of the new version. The one before it stays until the phone names this.
    pub fn send(&mut self, held: Held) -> String {
        let code = hex(&random());
        self.0.truncate(1);
        self.0.push(Version {
            code: code.clone(),
            held: Arc::new(held),
        });
        code
    }
}
