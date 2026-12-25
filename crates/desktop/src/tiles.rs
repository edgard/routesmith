//! One raster reader and decoder per session. A moving viewport retains
//! only the latest request while the single in-flight batch finishes.
mod cache;
mod decode;
#[cfg(test)]
mod tests;

use crate::{
    controller::Controller,
    geo::{Layout, Tile},
};
use cache::Cache;
use gpui_kit::{
    App, Bounds, Context, DedicatedExecutor, Pixels, RenderImage, Task, Window, point, px, size,
};
use routesmith_application::{
    Desktop, Scope, Snapshot,
    maps::{MAX_TILES, RasterSource},
};
use std::{sync::Arc, time::Duration};

type Key = [u32; 3];
type Image = Arc<RenderImage>;
const BUDGET: usize = 64 * 1024 * 1024;

#[derive(Clone, Default)]
pub(crate) struct Raster {
    pub(crate) credit: Option<String>,
    pub(crate) images: Vec<(Tile, Image)>,
}

fn placement(tile: Tile, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let side = px(tile.size as f32);
    let offset = point(px(tile.x as f32), px(tile.y as f32));
    Bounds::new(bounds.origin + offset, size(side, side))
}

impl Raster {
    pub(crate) fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        for (tile, image) in &self.images {
            let rect = placement(*tile, bounds);
            let _ = window.paint_image(bounds, rect, Default::default(), image.clone(), 0, false);
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct TileStats {
    pub(crate) snapshot_reads: usize,
    pub(crate) tile_reads: usize,
    pub(crate) decoded: usize,
    pub(crate) decoded_bytes: usize,
    pub(crate) evictions: usize,
    pub(crate) discarded: usize,
    pub(crate) scope_validation: Duration,
}

#[derive(Default)]
pub(crate) struct Tiles {
    scope: Option<Scope>,
    source: Option<RasterSource>,
    layout: Option<Layout>,
    visible: Vec<Tile>,
    generation: u64,
    settled: bool,
    failed: bool,
    selecting: bool,
    online: Option<Arc<()>>,
    credit: Option<String>,
    cache: Cache,
    worker: Option<DedicatedExecutor>,
    task: Option<Task<()>>,
    pub(crate) stats: TileStats,
}

impl Tiles {
    pub(crate) fn reconcile(&mut self, snapshot: Option<&Snapshot>, cx: &mut App) {
        self.selecting = false;
        if self.scope.as_ref().is_some_and(|s| {
            snapshot
                .is_none_or(|current| current.account != s.account || current.version != s.version)
        }) {
            self.clear(cx);
        }
    }

    pub(crate) fn begin_selection(&mut self, cx: &mut App) {
        self.clear(cx);
        self.selecting = true;
    }

    pub(crate) fn online_active(&self) -> bool {
        self.online.is_some()
    }

    pub(crate) fn stop_online(&mut self, cx: &mut App) {
        if self.online.is_some() {
            self.clear(cx);
        }
    }

    fn clear(&mut self, cx: &mut App) {
        self.online = None;
        self.generation += 1;
        self.layout = None;
        self.visible.clear();
        self.scope = None;
        self.source = None;
        self.credit = None;
        self.cache.clear(cx, &mut self.stats);
    }

    pub(crate) fn show(
        &mut self,
        layout: Layout,
        online: bool,
        desktop: Arc<Desktop>,
        scope: Scope,
        cx: &mut Context<Controller>,
    ) -> Raster {
        // A rejected replacement must not show tiles from the previous atlas.
        // Its saved path stays intact until a fresh snapshot or explicit removal.
        if self.selecting {
            return Raster {
                credit: Some("Local map unavailable · Tracks only".into()),
                images: Vec::new(),
            };
        }
        if self.layout != Some(layout) {
            self.generation += 1;
            self.layout = Some(layout);
            self.online = online.then(|| Arc::new(()));
            self.visible = if online {
                layout.street_tiles()
            } else {
                layout.tiles()
            };
            self.settled = false;
            self.failed = false;
        }
        if self.visible.is_empty() || self.visible.len() > MAX_TILES {
            return Raster::default();
        }
        let mut missing = Vec::new();
        let mut images = Vec::new();
        for tile in &self.visible {
            match self.cache.get(tile.key) {
                Some(Some(image)) => images.push((*tile, image)),
                None if !self.settled && !missing.contains(&tile.key) => missing.push(tile.key),
                _ => {}
            }
        }
        if !self.settled && self.task.is_none() {
            if missing.is_empty() {
                self.settled = true;
            } else {
                self.request(desktop, scope, missing, cx);
            }
        }
        let credit = match self.credit.as_ref() {
            _ if online && self.settled && images.is_empty() => {
                "Map unavailable · Tracks only".into()
            }
            _ if online && images.is_empty() => "Loading OpenStreetMap".into(),
            _ if online => "© OpenStreetMap contributors".into(),
            _ if self.failed => "Local map unavailable · Tracks only".into(),
            _ if images.is_empty() && !self.settled => "Loading local map".into(),
            _ if images.is_empty() => "No local tiles here · Tracks only".into(),
            Some(text) if images.len() < self.visible.len() => format!("Partial map · {text}"),
            Some(text) => text.clone(),
            None => return Raster::default(),
        };
        Raster {
            credit: Some(credit),
            images,
        }
    }

    fn request(
        &mut self,
        desktop: Arc<Desktop>,
        scope: Scope,
        missing: Vec<Key>,
        cx: &mut Context<Controller>,
    ) {
        let online = self.online.as_ref().map(Arc::downgrade);
        let street_maps = online.is_some();
        let mut missing = missing;
        // Paint a few cells at a time and abandon stale viewports between requests.
        let more = online.is_some() && missing.len() > 8;
        if more {
            missing.truncate(8);
        }
        let delay = (online.is_some() && self.source.is_none())
            .then(|| cx.background_executor().timer(Duration::from_millis(220)));
        self.scope = Some(scope.clone());
        self.stats.snapshot_reads += 1;
        self.stats.tile_reads += missing.len();
        let generation = self.generation;
        let worker = self.worker.get_or_insert_with(|| {
            DedicatedExecutor::new(&cx.background_executor().scheduler_executor())
        });
        let read = worker.spawn(async move {
            if let Some(delay) = delay {
                delay.await;
            }
            let batch = if let Some(active) = online {
                desktop.online_tiles(&scope, &missing, || active.strong_count() == 0)
            } else {
                desktop.tile_bytes(&scope, &missing)
            };
            batch.map(|batch| decode::batch(batch, missing))
        });
        self.task = Some(cx.spawn(async move |owner, cx| {
            let result = read.await;
            let _ = owner.update(cx, |controller, cx| {
                let tiles = &mut controller.tiles;
                tiles.task = None;
                if generation != tiles.generation {
                    tiles.stats.discarded += 1;
                } else {
                    tiles.finish(result, cx);
                    if more && !tiles.failed {
                        tiles.settled = false;
                    }
                }
                if street_maps && !controller.busy {
                    controller.measure_cache(cx);
                }
                cx.notify();
            });
        }));
    }

    fn finish(&mut self, result: Result<decode::Batch, String>, cx: &mut App) {
        self.settled = true;
        let Ok(batch) = result else {
            if self.online.is_none() {
                self.cache.clear(cx, &mut self.stats);
                self.credit = None;
            }
            self.failed = true;
            return;
        };
        self.stats.scope_validation += batch.scope_validation;
        if self.source.as_ref().is_some_and(|s| *s != batch.source) {
            // The file changed at the selected path. Refill even cells that
            // had been cached, without mixing them with the new package.
            self.cache.clear(cx, &mut self.stats);
            self.settled = false;
        }
        self.source = Some(batch.source);
        self.credit = Some(batch.credit);
        for (key, image) in batch.images {
            if image.is_some() {
                self.stats.decoded += 1;
            }
            self.cache.put(key, image, cx, &mut self.stats);
        }
    }
}
