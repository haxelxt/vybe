//! Blocks last until whoever set them lifts them, whatever happens to the profiles.
use crate::playback::{Device, Song};
use std::collections::HashMap;

// Reaching a limit refuses new blocks: the existing ones are never dropped.
pub const PER_PERSON: usize = 200;
const TOTAL: usize = 20_000;

/// Only what the blocker could already see, to recognise the person later.
pub struct Block {
    pub person: Device,
    pub handle: String,
    pub avatar: u8,
    pub name: Option<String>,
    pub song: Option<Song>,
}

/// By whoever set them: each person can only lift their own.
#[derive(Default)]
pub struct Blocks {
    by: HashMap<Device, Vec<Block>>,
    total: usize,
}

#[derive(Debug, PartialEq)]
pub struct Full;

impl Blocks {
    pub fn of(&self, id: &Device) -> &[Block] {
        self.by.get(id).map_or(&[], Vec::as_slice)
    }

    pub fn between(&self, a: &Device, b: &Device) -> bool {
        let has =
            |by: &Device, person: &Device| self.of(by).iter().any(|block| block.person == *person);
        has(a, b) || has(b, a)
    }

    pub fn add(&mut self, by: Device, block: Block) -> Result<(), Full> {
        let mine = self.of(&by);
        if mine.iter().any(|known| known.handle == block.handle) {
            return Ok(());
        }
        if mine.len() >= PER_PERSON || self.total >= TOTAL {
            return Err(Full);
        }
        self.by.entry(by).or_default().push(block);
        self.total += 1;
        Ok(())
    }

    /// The person behind a lifted block.
    pub fn remove(&mut self, by: &Device, handle: &str) -> Option<Device> {
        let mine = self.by.get_mut(by)?;
        let block = mine.remove(mine.iter().position(|block| block.handle == handle)?);
        if mine.is_empty() {
            self.by.remove(by);
        }
        self.total -= 1;
        Some(block.person)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn block(number: usize) -> Block {
        let mut person = [0; 32];
        person[..8].copy_from_slice(&number.to_le_bytes());
        Block {
            person,
            handle: format!("handle {number}"),
            avatar: 0,
            name: None,
            song: None,
        }
    }

    #[test]
    fn limits_refuse_new_blocks_and_keep_the_old_ones() {
        let mut blocks = Blocks::default();
        let phone = |n: usize| block(n + 1_000_000).person;
        for n in 0..TOTAL {
            assert_eq!(blocks.add(phone(n / PER_PERSON), block(n)), Ok(()));
        }
        // One person's limit, then everybody's.
        assert_eq!(blocks.add(phone(0), block(TOTAL)), Err(Full));
        assert_eq!(blocks.add(phone(TOTAL), block(0)), Err(Full));
        // Blocking the same person again is not a new block.
        assert_eq!(blocks.add(phone(0), block(0)), Ok(()));
        for n in 0..TOTAL {
            assert!(blocks.between(&block(n).person, &phone(n / PER_PERSON)));
        }
        assert!(blocks.remove(&phone(1), "handle 0").is_none());
        assert_eq!(blocks.remove(&phone(0), "handle 0"), Some(block(0).person));
        assert_eq!(blocks.add(phone(1), block(TOTAL)), Err(Full));
        assert_eq!(blocks.add(phone(TOTAL), block(0)), Ok(()));
    }
}
