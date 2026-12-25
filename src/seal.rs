//! Encryption of what must not be readable in a copy of the database, and the file
//! that holds the keys.
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, Generate, Key, KeyInit, Payload},
};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

const NONCE: usize = 24;

/// Where a sealed value belongs. It is authenticated together with the value, which
/// cannot be opened anywhere else.
#[derive(Clone, Copy)]
pub enum Place<'a> {
    Proof(i32),
    Name(i64),
    MetSong(i64, &'a [u8]),
    Message(i64, i64),
    BlockedName(i64, &'a [u8]),
    BlockedSong(i64, &'a [u8]),
    ReportedName(i64),
    ReportedText(i64),
    ReportedMessages(i64),
    ClosedName(i64, i64),
    ClosedMessages(i64, i64),
}

impl Place<'_> {
    // The rows are spelled as in SEALED, in rotate.rs.
    fn label(self) -> String {
        match self {
            Place::Proof(version) => label("keys", "proof", &version.to_string()),
            Place::Name(id) => label("profiles", "name", &id.to_string()),
            Place::MetSong(viewer, handle) => {
                label("contacts", "song", &format!("{viewer}/{}", hex(handle)))
            }
            Place::Message(chat, number) => label("messages", "text", &format!("{chat}/{number}")),
            Place::BlockedName(owner, handle) => {
                label("blocks", "name", &format!("{owner}/{}", hex(handle)))
            }
            Place::BlockedSong(owner, handle) => {
                label("blocks", "song", &format!("{owner}/{}", hex(handle)))
            }
            Place::ReportedName(id) => label("reports", "name", &id.to_string()),
            Place::ReportedText(id) => label("reports", "text", &id.to_string()),
            Place::ReportedMessages(id) => label("reports", "messages", &id.to_string()),
            Place::ClosedName(viewer, chat) => label("closed", "name", &format!("{viewer}/{chat}")),
            Place::ClosedMessages(viewer, chat) => {
                label("closed", "messages", &format!("{viewer}/{chat}"))
            }
        }
    }
}

pub fn label(table: &str, column: &str, row: &str) -> String {
    format!("{table}.{column} {row}")
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Lowercase only, like everything VYBE writes.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };
    text.as_bytes()
        .chunks(2)
        .map(|pair| match pair {
            [high, low] => Some(digit(*high)? << 4 | digit(*low)?),
            _ => None,
        })
        .collect()
}

/// Altered, moved from another row or sealed with a key that is not in the file.
#[derive(Debug, PartialEq)]
pub struct Broken(pub String);

/// The keys by version. The latest seals, the others only open.
#[derive(Clone, PartialEq)]
pub struct Keys(BTreeMap<i32, Key<XChaCha20Poly1305>>);

impl Keys {
    pub fn generate() -> Self {
        Self(BTreeMap::from([(1, Key::<XChaCha20Poly1305>::generate())]))
    }

    pub fn latest(&self) -> i32 {
        self.0.last_key_value().map_or(0, |(version, _)| *version)
    }

    pub fn versions(&self) -> impl Iterator<Item = i32> {
        self.0.keys().copied()
    }

    pub fn add(&mut self) {
        let version = self.latest() + 1;
        self.0.insert(version, Key::<XChaCha20Poly1305>::generate());
    }

    /// Splits off the keys that are no longer in use.
    pub fn retire(&mut self) -> Self {
        let latest = self.0.split_off(&self.latest());
        Self(std::mem::replace(&mut self.0, latest))
    }

    /// Always with the latest key. The nonce is random, and new for every value.
    pub fn seal(&self, place: Place, text: &str) -> Vec<u8> {
        self.seal_at(&place.label(), text.as_bytes())
    }

    pub fn seal_at(&self, label: &str, text: &[u8]) -> Vec<u8> {
        let (_, key) = self.0.last_key_value().expect("Nessuna chiave");
        let nonce = XNonce::generate();
        let payload = Payload {
            msg: text,
            aad: label.as_bytes(),
        };
        let sealed = XChaCha20Poly1305::new(key).encrypt(&nonce, payload);
        // Fails only beyond 256 GB.
        [&nonce[..], &sealed.expect("Testo troppo lungo")].concat()
    }

    pub fn open(&self, version: i32, place: Place, sealed: &[u8]) -> Result<String, Broken> {
        let label = place.label();
        let text = self.open_at(version, &label, sealed)?;
        String::from_utf8(text).map_err(|_| Broken(label))
    }

    pub fn open_at(&self, version: i32, label: &str, sealed: &[u8]) -> Result<Vec<u8>, Broken> {
        let open = || {
            let key = self.0.get(&version)?;
            let (nonce, msg) = sealed.split_at_checked(NONCE)?;
            let nonce = XNonce::try_from(nonce).ok()?;
            let aad = label.as_bytes();
            let cipher = XChaCha20Poly1305::new(key);
            cipher.decrypt(&nonce, Payload { msg, aad }).ok()
        };
        open().ok_or_else(|| Broken(label.into()))
    }

    // Errors never quote the file.
    fn parse(text: &str) -> Result<Self, String> {
        let mut keys = BTreeMap::new();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let entry = line.split_once(' ').and_then(|(version, key)| {
                let version = version.parse::<i32>().ok().filter(|v| *v > 0)?;
                let key = unhex(key.trim())?;
                let key = Key::<XChaCha20Poly1305>::try_from(&key[..]).ok()?;
                Some((version, key))
            });
            let (version, key) = entry.ok_or(format!("riga {} non valida", index + 1))?;
            if keys.insert(version, key).is_some() {
                return Err(format!("versione {version} ripetuta"));
            }
        }
        if keys.is_empty() {
            return Err("nessuna chiave".into());
        }
        Ok(Self(keys))
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        Self::parse(&text)
    }

    /// Never over an existing file: it could be the only copy of a key.
    pub fn create(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(path)?;
        file.write_all(
            b"# Chiave dei dati di VYBE. Conservala separata dai backup del database.\n",
        )?;
        for (version, key) in &self.0 {
            writeln!(file, "{version} {}", hex(key))?;
        }
        file.sync_all()
    }

    /// In one step, so that a crash leaves either the old file or the new one.
    pub fn replace(&self, path: &Path) -> io::Result<()> {
        let next = beside(path, "nuova");
        match fs::remove_file(&next) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => self.create(&next)?,
        }
        fs::rename(next, path)
    }
}

pub fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn altered_or_moved_values_are_refused() {
        let mut keys = Keys::generate();
        let place = Place::Message(3, 7);
        let sealed = keys.seal(place, "Ciao");
        assert_eq!(keys.open(1, place, &sealed), Ok("Ciao".into()));
        assert_ne!(sealed, keys.seal(place, "Ciao"), "same nonce");
        for index in 0..sealed.len() {
            let mut altered = sealed.clone();
            altered[index] ^= 1;
            assert!(keys.open(1, place, &altered).is_err(), "byte {index}");
        }
        assert!(keys.open(1, place, &sealed[..NONCE - 1]).is_err());
        for other in [
            Place::Message(3, 8),
            Place::Message(37, 0),
            Place::Name(3),
            Place::ReportedText(3),
            Place::ReportedMessages(3),
            Place::ClosedMessages(3, 7),
        ] {
            assert!(keys.open(1, other, &sealed).is_err(), "{}", other.label());
        }
        // The version belongs to the value as well.
        keys.add();
        assert!(keys.open(1, place, &sealed).is_ok());
        assert!(keys.open(2, place, &sealed).is_err());
        assert!(keys.open(3, place, &sealed).is_err());
    }

    #[test]
    fn a_key_file_is_checked_and_never_overwritten() {
        let key = "ab".repeat(32);
        let good = format!("# note\n\n1 {key}\n2 {key}\n");
        assert_eq!(Keys::parse(&good).ok().unwrap().latest(), 2);
        for bad in [
            "",
            "# note",
            &key,
            &format!("0 {key}"),
            &format!("1 {key}ab"),
            &format!("1 {}", key.to_uppercase()),
            &format!("1 {key}\n1 {key}"),
        ] {
            let error = Keys::parse(bad).err().expect(bad);
            assert!(!error.contains("abab"), "{error}");
        }
        let dir = std::env::temp_dir().join(format!("vybe-chiave-{}", std::process::id()));
        let path = dir.join("chiave");
        let mut keys = Keys::generate();
        keys.create(&path).unwrap();
        assert!(Keys::generate().create(&path).is_err());
        let sealed = keys.seal(Place::Name(1), "Ada");
        keys.add();
        keys.replace(&path).unwrap();
        let read = Keys::read(&path).unwrap();
        assert_eq!(read.versions().collect::<Vec<_>>(), [1, 2]);
        assert_eq!(read.open(1, Place::Name(1), &sealed), Ok("Ada".into()));
        fs::remove_dir_all(dir).unwrap();
    }
}
