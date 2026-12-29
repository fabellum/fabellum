// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Resident bytes are measured from decoded RGBA data. Stage and overlay
//! handles keep their entries alive while the active view exceeds the budget.

use super::Stamp;
use std::{
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

const CHECK_INTERVAL: Duration = Duration::from_secs(1);
const RETRY_DELAY: Duration = Duration::from_secs(5);

struct Failure {
    stamp: Option<Stamp>,
    checked: Instant,
    failed: Instant,
}

struct Entry<T> {
    texture: Rc<T>,
    bytes: usize,
    used: u64,
    stamp: Option<Stamp>,
    checked: Instant,
}

pub(super) struct Cache<T> {
    entries: HashMap<String, Entry<T>>,
    failures: HashMap<String, Failure>,
    bytes: usize,
    budget: usize,
    clock: u64,
}

impl<T> Cache<T> {
    pub fn new(budget: usize) -> Self {
        Self {
            failures: HashMap::new(),
            entries: HashMap::new(),
            bytes: 0,
            budget,
            clock: 0,
        }
    }

    pub fn insert(&mut self, path: String, texture: T, bytes: usize) -> Rc<T> {
        self.clock += 1;
        let texture = Rc::new(texture);
        self.failures.remove(&path);
        let entry = Entry {
            texture: Rc::clone(&texture),
            bytes,
            used: self.clock,
            stamp: Stamp::of(&path),
            checked: Instant::now(),
        };
        if let Some(old) = self.entries.insert(path, entry) {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
        texture
    }

    pub fn get(&self, path: &str) -> Option<&T> {
        self.entries.get(path).map(|entry| entry.texture.as_ref())
    }

    pub fn lookup(
        &mut self,
        path: &str,
        now: Instant,
        probe: impl FnOnce(&str) -> Option<Stamp>,
    ) -> Option<Rc<T>> {
        let entry = self.entries.get_mut(path)?;
        if now.duration_since(entry.checked) >= CHECK_INTERVAL {
            entry.checked = now;
            if Stamp::changed_since(entry.stamp, probe(path)) {
                self.bytes -= entry.bytes;
                self.entries.remove(path);
                return None;
            }
        }
        self.clock += 1;
        entry.used = self.clock;
        Some(Rc::clone(&entry.texture))
    }

    pub fn failed(&mut self, path: &str, now: Instant) {
        // Bound negative entries too, even with a stream of unique bad paths.
        if self.failures.len() >= 1024 {
            self.failures
                .retain(|_, f| now.duration_since(f.failed) < RETRY_DELAY);
            if self.failures.len() >= 1024 {
                return;
            }
        }
        self.failures.insert(
            path.to_owned(),
            Failure {
                stamp: Stamp::of(path),
                checked: now,
                failed: now,
            },
        );
    }

    pub fn blocked(&mut self, path: &str, now: Instant) -> bool {
        let Some(f) = self.failures.get_mut(path) else {
            return false;
        };
        if now.duration_since(f.failed) < RETRY_DELAY {
            if now.duration_since(f.checked) < CHECK_INTERVAL {
                return true;
            }
            f.checked = now;
            if Stamp::of(path) == f.stamp {
                return true;
            }
        }
        self.failures.remove(path);
        false
    }

    pub fn trim(&mut self) {
        if self.bytes <= self.budget {
            return;
        }
        let mut idle: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| Rc::strong_count(&entry.texture) == 1)
            .map(|(key, entry)| (entry.used, key.clone()))
            .collect();
        idle.sort_unstable_by_key(|(used, _)| *used);
        for (_, key) in idle {
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes -= entry.bytes;
            }
            if self.bytes <= self.budget {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_file_retries_after_delay_or_on_creation() {
        let mut cache = Cache::<u8>::new(4);
        let path = std::env::temp_dir().join(format!("fbl-retry-{}", std::process::id()));
        let path = path.to_str().unwrap();
        let now = Instant::now();
        cache.failed(path, now);
        assert!(cache.blocked(path, now + CHECK_INTERVAL));
        assert!(!cache.blocked(path, now + RETRY_DELAY));
        cache.failed(path, now);
        std::fs::write(path, b"fixed").unwrap();
        assert!(!cache.blocked(path, now + CHECK_INTERVAL));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn budget_evicts_the_oldest_inactive_texture_and_allows_reload() {
        let mut cache = Cache::new(12);
        let stage = cache.insert("stage".into(), 1, 4);
        cache.insert("old".into(), 2, 4);
        cache.insert("recent".into(), 3, 4);
        cache.lookup("old", Instant::now(), |_| None);
        cache.insert("new".into(), 4, 4);
        cache.trim();
        assert_eq!(cache.get("recent"), None);
        assert_eq!(cache.get("stage"), Some(&1));
        assert_eq!(cache.get("old"), Some(&2));
        drop(stage);
        let reloaded = cache.insert("recent".into(), 5, 12);
        cache.trim();
        assert_eq!(*reloaded, 5);
        assert_eq!(cache.get("stage"), None);
        assert_eq!(cache.get("old"), None);
        assert_eq!(cache.get("new"), None);
    }

    #[test]
    fn oversized_active_images_survive_only_while_visible() {
        let mut cache = Cache::new(4);
        let visible = cache.insert("preview".into(), 1, 8);
        cache.trim();
        assert_eq!(cache.get("preview"), Some(&1));
        drop(visible);
        cache.trim();
        assert_eq!(cache.get("preview"), None);
    }

    #[test]
    fn repeated_frames_avoid_metadata_and_a_later_change_invalidates() {
        let mut cache = Cache::new(10);
        cache.insert("preview".into(), 1, 4);
        let now = Instant::now();
        for _ in 0..120 {
            assert!(
                cache
                    .lookup("preview", now, |_| panic!("unexpected stat"))
                    .is_some()
            );
        }
        let later = now + Duration::from_secs(2);
        assert!(
            cache
                .lookup("preview", later, |_| Some(Stamp(std::time::UNIX_EPOCH)))
                .is_none()
        );
    }
}
