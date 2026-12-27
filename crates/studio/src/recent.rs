//! Keeps the last few results, so asking again is quick.

use std::sync::{Mutex, MutexGuard};

/// A crash in one command must not lock the others out.
pub fn lock<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The oldest is dropped when there are more than `most`.
pub struct Recent<K, V> {
    most: usize,
    /// Newest last.
    all: Mutex<Vec<(K, V)>>,
}

impl<K: PartialEq, V: Clone> Recent<K, V> {
    pub fn new(most: usize) -> Self {
        Recent { most, all: Mutex::new(vec![]) }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        let mut all = lock(&self.all);
        let at = all.iter().position(|(k, _)| k == key)?;
        let found = all.remove(at);
        let value = found.1.clone();
        all.push(found);
        Some(value)
    }

    pub fn put(&self, key: K, value: V) {
        let mut all = lock(&self.all);
        all.retain(|(k, _)| *k != key);
        if all.len() >= self.most {
            all.remove(0);
        }
        all.push((key, value));
    }

    pub fn clear(&self) {
        lock(&self.all).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_one_unused_longest() {
        let r = Recent::new(2);
        r.put(1, "a");
        r.put(2, "b");
        assert_eq!(r.get(&1), Some("a"));
        r.put(3, "c");
        assert_eq!((r.get(&1), r.get(&2), r.get(&3)), (Some("a"), None, Some("c")));
        r.put(3, "d");
        assert_eq!((r.get(&1), r.get(&3)), (Some("a"), Some("d")));
        r.clear();
        assert_eq!(r.get(&1), None);
    }
}
