//! A byte-budget cache with least-recently-used eviction and counters.
//!
//! [ByteCache] holds values the caller can rebuild (rendered pages, laid-out
//! paragraphs) under a fixed budget of bytes the caller states per entry.
//! Inserting past the budget evicts the least recently used entries and
//! hands them back, so a caller can recycle their storage (an offscreen
//! surface of the same size) instead of dropping it. Every lookup counts a
//! hit or a miss, so a host can report cache behaviour, and the counters
//! survive [ByteCache::clear] (a purge after resource loss or a memory
//! warning).
//!
//! The cache knows nothing about what it holds: the byte figure is the
//! caller's estimate (pixels × 4 for an RGBA image), and policy (what to
//! cache, when to rebuild a stale entry) stays with the caller.

use std::collections::HashMap;
use std::hash::Hash;

/// What a [ByteCache] has done so far and holds now.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CacheStats {
    /// Lookups through [ByteCache::get] that found an entry.
    pub hits: u64,
    /// Lookups through [ByteCache::get] that found none.
    pub misses: u64,
    /// Entries stored by [ByteCache::insert] (replacements included).
    pub inserts: u64,
    /// Entries pushed out to make room (not replacements, removals or purges).
    pub evictions: u64,
    /// Inserts refused because one entry alone exceeds the budget.
    pub refused: u64,
    /// Entries dropped by [ByteCache::clear].
    pub purged: u64,
    /// Entries and bytes held now.
    pub entries: usize,
    /// Bytes held now, as stated by the callers of [ByteCache::insert].
    pub bytes: usize,
    /// The most bytes ever held at once.
    pub peak_bytes: usize,
    /// The budget in bytes.
    pub budget: usize,
}

#[derive(Debug)]
struct Entry<V> {
    value: V,
    bytes: usize,
    used: u64,
}

/// A map from `K` to `V` holding at most `budget` bytes, evicting the
/// least recently used entries first.
#[derive(Debug)]
pub struct ByteCache<K, V> {
    entries: HashMap<K, Entry<V>>,
    tick: u64,
    stats: CacheStats,
}

impl<K: Eq + Hash + Clone, V> ByteCache<K, V> {
    /// An empty cache that holds at most `budget` bytes.
    pub fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            tick: 0,
            stats: CacheStats {
                budget,
                ..CacheStats::default()
            },
        }
    }

    fn touch(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }

    /// Look `key` up, counting a hit or a miss; a hit becomes the most
    /// recently used entry.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let tick = self.touch();
        match self.entries.get_mut(key) {
            Some(e) => {
                self.stats.hits += 1;
                e.used = tick;
                Some(&e.value)
            }
            None => {
                self.stats.misses += 1;
                None
            }
        }
    }

    /// Look `key` up without counting or changing its recency (drawing a
    /// frame from what [ByteCache::get] already brought up to date).
    pub fn peek(&self, key: &K) -> Option<&V> {
        self.entries.get(key).map(|e| &e.value)
    }

    /// True if `key` is held (not counted).
    pub fn contains(&self, key: &K) -> bool {
        self.entries.contains_key(key)
    }

    /// Store `value` under `key` as `bytes` bytes, the most recently used
    /// entry. Returns the values it pushed out: a value it replaced under
    /// the same key first, then evicted ones, least recently used first.
    /// `Err(value)` (nothing changes) if `bytes` alone exceeds the budget.
    pub fn insert(&mut self, key: K, value: V, bytes: usize) -> Result<Vec<V>, V> {
        if bytes > self.stats.budget {
            self.stats.refused += 1;
            return Err(value);
        }
        let mut out = Vec::new();
        if let Some(old) = self.entries.remove(&key) {
            self.stats.bytes -= old.bytes;
            out.push(old.value);
        }
        out.extend(self.make_room(bytes));
        let used = self.touch();
        self.entries.insert(key, Entry { value, bytes, used });
        self.stats.inserts += 1;
        self.stats.bytes += bytes;
        self.stats.peak_bytes = self.stats.peak_bytes.max(self.stats.bytes);
        self.stats.entries = self.entries.len();
        Ok(out)
    }

    /// Evict least recently used entries until `bytes` more fit in the budget
    /// (all of them if `bytes` alone exceeds it), and return their values. To
    /// be called before making a value, so that it can be built in an evicted
    /// one's storage and the two never exist together;
    /// [ByteCache::insert] by itself makes room only after the fact.
    pub fn make_room(&mut self, bytes: usize) -> Vec<V> {
        let mut out = Vec::new();
        while self.stats.bytes.saturating_add(bytes) > self.stats.budget {
            let Some(v) = self.evict_one() else { break };
            out.push(v);
        }
        out
    }

    fn evict_one(&mut self) -> Option<V> {
        let key = self
            .entries
            .iter()
            .min_by_key(|(_, e)| e.used)
            .map(|(k, _)| k.clone())?;
        let e = self.entries.remove(&key)?;
        self.stats.bytes -= e.bytes;
        self.stats.evictions += 1;
        self.stats.entries = self.entries.len();
        Some(e.value)
    }

    /// Remove `key` (not counted as an eviction).
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let e = self.entries.remove(key)?;
        self.stats.bytes -= e.bytes;
        self.stats.entries = self.entries.len();
        Some(e.value)
    }

    /// Drop every entry (resource loss, a memory warning) and return the
    /// values. The counters keep their totals; `purged` counts the entries.
    pub fn clear(&mut self) -> Vec<V> {
        let n = self.entries.len();
        self.stats.purged += n as u64;
        self.stats.bytes = 0;
        self.stats.entries = 0;
        self.entries.drain().map(|(_, e)| e.value).collect()
    }

    /// Change the budget, evicting least recently used entries until the
    /// held bytes fit. Returns the evicted values.
    pub fn set_budget(&mut self, budget: usize) -> Vec<V> {
        self.stats.budget = budget;
        let mut out = Vec::new();
        while self.stats.bytes > budget {
            let Some(v) = self.evict_one() else { break };
            out.push(v);
        }
        out
    }

    /// The keys held now, least recently used first.
    pub fn keys_by_age(&self) -> Vec<K> {
        let mut v: Vec<(&K, u64)> = self.entries.iter().map(|(k, e)| (k, e.used)).collect();
        v.sort_by_key(|(_, u)| *u);
        v.into_iter().map(|(k, _)| k.clone()).collect()
    }

    /// The number of entries held.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache holds no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// A copy of the counters and current totals.
    pub fn stats(&self) -> CacheStats {
        self.stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_least_recently_used_and_counts() {
        let mut c: ByteCache<u32, &str> = ByteCache::new(100);
        assert_eq!(c.insert(1, "a", 40), Ok(vec![]));
        assert_eq!(c.insert(2, "b", 40), Ok(vec![]));
        assert_eq!(c.get(&1), Some(&"a")); // 2 is now the oldest
        assert_eq!(c.get(&3), None);
        assert_eq!(c.insert(3, "c", 40), Ok(vec!["b"]));
        assert_eq!(c.keys_by_age(), vec![1, 3]);
        let s = c.stats();
        assert_eq!((s.hits, s.misses, s.evictions, s.inserts), (1, 1, 1, 3));
        assert_eq!(
            (s.entries, s.bytes, s.peak_bytes, s.budget),
            (2, 80, 80, 100)
        );
    }

    #[test]
    fn replacement_is_returned_first_and_is_not_an_eviction() {
        let mut c: ByteCache<u32, u32> = ByteCache::new(100);
        c.insert(1, 10, 50).unwrap();
        c.insert(2, 20, 50).unwrap();
        // Replace 1 with a bigger value: the old 1 comes back, then 2 is evicted.
        assert_eq!(c.insert(1, 11, 60), Ok(vec![10, 20]));
        assert_eq!(c.stats().evictions, 1);
        assert_eq!(c.stats().bytes, 60);
    }

    #[test]
    fn oversized_entries_are_refused_and_nothing_changes() {
        let mut c: ByteCache<u32, u32> = ByteCache::new(100);
        c.insert(1, 10, 50).unwrap();
        assert_eq!(c.insert(2, 20, 101), Err(20));
        assert_eq!(c.stats().refused, 1);
        assert_eq!(c.len(), 1);
        assert_eq!(c.stats().bytes, 50);
    }

    #[test]
    fn clear_keeps_totals_and_peek_does_not_count() {
        let mut c: ByteCache<u32, u32> = ByteCache::new(100);
        c.insert(1, 10, 30).unwrap();
        c.insert(2, 20, 30).unwrap();
        assert_eq!(c.peek(&1), Some(&10));
        assert!(c.contains(&2));
        assert_eq!((c.stats().hits, c.stats().misses), (0, 0));
        let mut gone = c.clear();
        gone.sort();
        assert_eq!(gone, vec![10, 20]);
        let s = c.stats();
        assert_eq!(
            (s.entries, s.bytes, s.purged, s.inserts, s.peak_bytes),
            (0, 0, 2, 2, 60)
        );
        assert!(c.is_empty());
    }

    #[test]
    fn room_is_made_before_the_value_exists() {
        let mut c: ByteCache<u32, u32> = ByteCache::new(100);
        for k in 0..4 {
            c.insert(k, k, 25).unwrap();
        }
        c.get(&0);
        assert_eq!(c.make_room(30), vec![1, 2]);
        assert_eq!(c.make_room(30), vec![], "there is room now");
        assert_eq!((c.stats().bytes, c.stats().evictions), (50, 2));
        assert_eq!(c.make_room(usize::MAX), vec![3, 0]);
    }

    #[test]
    fn shrinking_the_budget_evicts_oldest() {
        let mut c: ByteCache<u32, u32> = ByteCache::new(100);
        for k in 0..4 {
            c.insert(k, k, 25).unwrap();
        }
        assert_eq!(c.set_budget(50), vec![0, 1]);
        assert_eq!(c.remove(&3), Some(3));
        assert_eq!(c.stats().bytes, 25);
        assert_eq!(c.stats().evictions, 2);
    }
}
