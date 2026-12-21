use super::{Controller, scope};
use crate::{geo::Layout, tiles::Raster};
use gpui_kit::{Context, PathPromptOptions};
use std::path::PathBuf;

impl Controller {
    pub(crate) fn choose_map(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.picker.is_some() || self.desktop.is_none() {
            return;
        }
        let generation = self.generation;
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose offline MBTiles".into()),
        });
        self.picker = Some(cx.spawn(async move |this, cx| {
            let result = paths.await;
            let _ = this.update(cx, |this, cx| {
                this.picker = None;
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(Some(mut files))) if files.len() == 1 => {
                        this.use_map(files.remove(0), cx);
                    }
                    Ok(Ok(_)) => {}
                    _ => {
                        this.error = Some("The file picker could not open.".into());
                        cx.notify();
                    }
                }
            });
        }));
    }

    fn use_map(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        let mut prefs = snapshot.preferences.clone();
        // A newly selected file can replace another package at the same path.
        self.tiles.begin_selection(cx);
        self.write(cx, move |desktop, scope| {
            prefs.map_path = desktop.select_map(scope, &path)?;
            desktop.preferences(scope, prefs)
        });
    }

    pub(crate) fn clear_map(&mut self, cx: &mut Context<Self>) {
        self.save_preferences(
            |prefs| {
                prefs.map_path.clear();
                prefs.disable_online_map = true;
            },
            cx,
        );
    }

    pub(crate) fn raster(
        &mut self,
        layout: Layout,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> Raster {
        let (Some(desktop), Some(snapshot)) = (self.desktop.clone(), self.snapshot()) else {
            return Raster::default();
        };
        let online = snapshot.preferences.map_path.is_empty();
        if self.busy
            || online
                && (!expanded || snapshot.synthetic || snapshot.preferences.disable_online_map)
        {
            self.tiles.stop_online(cx);
            return Raster::default();
        }
        let scope = scope(snapshot);
        self.tiles.show(layout, online, desktop, scope, cx)
    }

    #[cfg(any(test, feature = "window-check"))]
    pub(crate) fn use_test_map(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.use_map(path, cx);
    }

    #[cfg(any(test, feature = "window-check"))]
    pub(crate) fn tile_stats(&self) -> crate::tiles::TileStats {
        self.tiles.stats
    }
}
