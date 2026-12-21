use super::{BUDGET, Image, Key, TileStats};
use gpui_kit::App;
use std::collections::HashMap;

// Bound negative cache entries too, even over long pans with no coverage.
const CAPACITY: usize = 512;

struct Entry {
    image: Option<Image>,
    used: u64,
}

#[derive(Default)]
pub(super) struct Cache {
    entries: HashMap<Key, Entry>,
    clock: u64,
}

fn cost(image: &Image) -> usize {
    image.as_bytes(0).map_or(0, <[u8]>::len)
}

impl Cache {
    pub(super) fn get(&mut self, key: Key) -> Option<Option<Image>> {
        let entry = self.entries.get_mut(&key)?;
        self.clock += 1;
        entry.used = self.clock;
        Some(entry.image.clone())
    }

    pub(super) fn put(
        &mut self,
        key: Key,
        image: Option<Image>,
        cx: &mut App,
        stats: &mut TileStats,
    ) {
        let bytes = image.as_ref().map_or(0, cost);
        while self.entries.len() >= CAPACITY || stats.decoded_bytes + bytes > BUDGET {
            let Some((&oldest, _)) = self.entries.iter().min_by_key(|(_, entry)| entry.used) else {
                return;
            };
            if let Some(entry) = self.entries.remove(&oldest) {
                Self::release(entry, cx, stats);
            }
        }
        self.clock += 1;
        if let Some(old) = self.entries.insert(
            key,
            Entry {
                image,
                used: self.clock,
            },
        ) {
            Self::release(old, cx, stats);
        }
        stats.decoded_bytes += bytes;
    }

    pub(super) fn clear(&mut self, cx: &mut App, stats: &mut TileStats) {
        for (_, entry) in self.entries.drain() {
            Self::release(entry, cx, stats);
        }
    }

    fn release(entry: Entry, cx: &mut App, stats: &mut TileStats) {
        if let Some(image) = entry.image {
            stats.decoded_bytes -= cost(&image);
            stats.evictions += 1;
            cx.drop_image(image, None);
        }
    }
}
