//! Which chats each phone already has, to send only the others. Only in memory: after
//! a restart every phone starts again from all of them.
use crate::{chats::Head, contacts::random, seal::hex};
use std::sync::Arc;

struct Version {
    code: String,
    heads: Arc<Vec<Head>>,
}

/// At most two versions of the list of chats: the last one the phone is known to have
/// and the last one sent, whose answer may have been lost.
#[derive(Default)]
pub struct Updates(Vec<Version>);

impl Updates {
    /// What the phone has, if it names a version that is still known.
    pub fn since(&mut self, code: &str) -> Option<Arc<Vec<Head>>> {
        let index = self.0.iter().position(|v| v.code == code)?;
        // It got this one: it will never go back to those before.
        self.0.drain(..index);
        Some(self.0[0].heads.clone())
    }

    /// The code of the new version. The one before it stays until the phone names this.
    pub fn send(&mut self, heads: Vec<Head>) -> String {
        let code = hex(&random());
        self.0.truncate(1);
        self.0.push(Version {
            code: code.clone(),
            heads: Arc::new(heads),
        });
        code
    }
}
