//! Keeps the things used last, up to a size in bytes.

use std::collections::HashMap;

pub(crate) struct Cache<V> {
    most: usize,
    used: usize,
    /// Counts up with every use, to find what was not used for longest.
    clock: u64,
    items: HashMap<String, Item<V>>,
}

struct Item<V> {
    value: V,
    bytes: usize,
    last_used: u64,
}

impl<V: Clone> Cache<V> {
    pub fn new(most: usize) -> Self {
        Cache { most, used: 0, clock: 0, items: HashMap::new() }
    }

    pub fn get(&mut self, key: &str) -> Option<V> {
        self.clock += 1;
        let item = self.items.get_mut(key)?;
        item.last_used = self.clock;
        Some(item.value.clone())
    }

    /// The newest item always stays, even when it is too large alone. Someone
    /// is working with it.
    pub fn put(&mut self, key: String, value: V, bytes: usize) {
        self.clock += 1;
        self.used += bytes;
        if let Some(old) = self.items.insert(key, Item { value, bytes, last_used: self.clock }) {
            self.used -= old.bytes;
        }
        while self.used > self.most && self.items.len() > 1 {
            let oldest = self.items.iter().min_by_key(|(_, i)| i.last_used).map(|(k, _)| k.clone());
            let Some(gone) = oldest.and_then(|k| self.items.remove(&k)) else { break };
            self.used -= gone.bytes;
        }
    }

    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.items.retain(|k, _| keep(k));
        self.used = self.items.values().map(|i| i.bytes).sum();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgets_what_was_used_longest_ago() {
        let mut c = Cache::new(100);
        for key in ["a", "b"] {
            c.put(key.into(), key, 40);
        }
        assert_eq!(c.get("a"), Some("a"));
        c.put("c".into(), "c", 40);
        assert_eq!((c.get("a"), c.get("b"), c.get("c")), (Some("a"), None, Some("c")));
        c.put("big".into(), "big", 500);
        assert_eq!((c.get("a"), c.get("big")), (None, Some("big")));
        c.put("big".into(), "small", 5);
        c.put("d".into(), "d", 90);
        assert_eq!((c.get("big"), c.get("d")), (Some("small"), Some("d")));
        c.retain(|k| k == "d");
        assert_eq!((c.get("big"), c.used), (None, 90));
    }
}
