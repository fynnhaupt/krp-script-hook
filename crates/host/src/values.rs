//! The values of a script's shared state, under their keys.

use std::collections::BTreeMap;
use std::rc::Rc;

/// What a value counts on top of its key and its bytes, so that many empty ones aren't free.
const PER_VALUE: usize = 64;

#[derive(Debug, Default)]
pub struct Values {
    values: BTreeMap<String, Rc<[u8]>>,
    size: usize,
}

impl Values {
    /// Sets a value, if all together have at most this many bytes then. Returns whether it is
    /// another one than before.
    pub fn set(&mut self, key: &str, value: &[u8], most: usize) -> Result<bool, String> {
        let before = self.values.get(key);
        if before.is_some_and(|before| **before == *value) {
            return Ok(false);
        }
        let freed = before.map_or(0, |before| size(key, before));
        let size = self.size - freed + size(key, value);
        if size > most {
            return Err(format!("the values have {size} bytes, more than {most}"));
        }
        self.size = size;
        self.values.insert(key.into(), value.into());
        Ok(true)
    }

    /// Returns whether there was one.
    pub fn remove(&mut self, key: &str) -> bool {
        let before = self.values.remove(key);
        self.size -= before.as_ref().map_or(0, |before| size(key, before));
        before.is_some()
    }

    pub fn get(&self, key: &str) -> Option<&Rc<[u8]>> {
        self.values.get(key)
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.values.keys()
    }
}

fn size(key: &str, value: &[u8]) -> usize {
    key.len() + value.len() + PER_VALUE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_changes_only_when_it_is_another_one() {
        let mut values = Values::default();
        assert_eq!(values.set("lap", b"1", 1000), Ok(true));
        assert_eq!(values.set("lap", b"1", 1000), Ok(false));
        assert_eq!(values.set("lap", b"", 1000), Ok(true));
        assert_eq!(values.get("lap").map(|value| value.len()), Some(0));
        assert!(values.remove("lap") && !values.remove("lap"));
        assert!(values.get("lap").is_none());
    }

    #[test]
    fn what_is_too_much_changes_nothing() {
        let mut values = Values::default();
        values.set("a", &[1; 400], 1000).unwrap();
        values.set("b", &[1; 400], 1000).unwrap();
        let error = values.set("b", &[2; 500], 1000).unwrap_err();
        assert_eq!(error, "the values have 1030 bytes, more than 1000");
        assert_eq!(values.get("b").map(|value| value[0]), Some(1));
        // What it replaces doesn't count
        assert_eq!(values.set("b", &[2; 470], 1000), Ok(true));
        values.remove("a");
        assert_eq!(values.set("c", &[2; 390], 1000), Ok(true));
        assert!(values.set("d", &[], 1000).is_err());
    }
}
