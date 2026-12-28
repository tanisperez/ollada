//! The small pictures of the strip and of the grid: read in the background, only for what is on
//! screen, and kept in memory up to a limit.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use gpui_kit::*;
use ollada_core::{Edit, Item};
use ollada_image::{cut, decode};

use super::pictures::render_image;
use super::root::AppView;

/// The side of a thumbnail: the largest cell of the grid.
const SIDE: u32 = 384;
/// Thumbnails in memory, some 400 KB each, besides the ones on screen.
const LIMIT: usize = 240;
/// Files read at the same time.
const WORKERS: usize = 4;

/// A file as it was, with its pending changes.
type Key = (PathBuf, Option<SystemTime>, Edit);

#[derive(Clone)]
pub(super) enum Thumbnail {
    /// Waiting for its turn or being read.
    Pending,
    Ready(Arc<RenderImage>, (u32, u32)),
    Failed,
}

/// The thumbnails of the window.
#[derive(Default)]
pub(super) struct Thumbnails {
    kept: HashMap<Key, (Thumbnail, u64)>,
    /// The last one asked for goes first: it is on screen now.
    waiting: Vec<Key>,
    working: usize,
    /// The frames drawn so far.
    clock: u64,
}

impl Thumbnails {
    /// A new frame starts: what it does not ask for is no longer on screen.
    pub(super) fn next_frame(&mut self) {
        self.clock += 1;
    }

    /// Whether something was drawn in this frame or the one before, which may be the last
    /// finished.
    fn on_screen(&self, used: u64) -> bool {
        used + 1 >= self.clock
    }
}

impl AppView {
    fn thumbnail_key(&self, item: &Item) -> Key {
        (item.path.clone(), item.modified, self.edit_of(item))
    }

    /// The thumbnail of an image, asking for it the first time.
    pub(super) fn thumbnail(&mut self, item: &Item, cx: &mut Context<Self>) -> Thumbnail {
        let key = self.thumbnail_key(item);
        let clock = self.thumbnails.clock;
        if let Some((thumbnail, used)) = self.thumbnails.kept.get_mut(&key) {
            *used = clock;
            return thumbnail.clone();
        }
        self.thumbnails
            .kept
            .insert(key.clone(), (Thumbnail::Pending, clock));
        self.thumbnails.waiting.push(key);
        self.read_thumbnails(cx);
        Thumbnail::Pending
    }

    /// The size of an image whose thumbnail is ready, known before the image is read.
    pub(super) fn thumbnail_size(&self, item: &Item) -> Option<(u32, u32)> {
        match self.thumbnails.kept.get(&self.thumbnail_key(item)) {
            Some((Thumbnail::Ready(_, size), _)) => Some(*size),
            _ => None,
        }
    }

    fn read_thumbnails(&mut self, cx: &mut Context<Self>) {
        while self.thumbnails.working < WORKERS
            && let Some(key) = self.thumbnails.waiting.pop()
        {
            // Scrolled away before its turn: it is asked for again if it comes back.
            let gone = self
                .thumbnails
                .kept
                .get(&key)
                .is_some_and(|(_, used)| !self.thumbnails.on_screen(*used));
            if gone {
                self.thumbnails.kept.remove(&key);
                continue;
            }
            self.thumbnails.working += 1;
            let (path, _, edit) = key.clone();
            let color = self.settings.color_profile;
            let read = cx.background_spawn(async move {
                let loaded = decode::thumbnail(&path, SIDE, &edit, color)?;
                let size = loaded.size;
                let small = loaded.levels.into_iter().next().map(cut::cut);
                let pixels = small.into_iter().flatten().next().map(|piece| piece.pixels);
                Ok::<_, ollada_image::ImageError>((pixels.map(render_image), size))
            });
            cx.spawn(async move |this, cx| {
                let result = read.await;
                let _ = this.update(cx, |view, cx| {
                    view.thumbnails.working -= 1;
                    let thumbnail = match result {
                        Ok((Some(picture), size)) => Thumbnail::Ready(picture, size),
                        Ok((None, _)) => Thumbnail::Failed,
                        Err(error) => {
                            log::debug!("an image has no thumbnail: {error}");
                            Thumbnail::Failed
                        }
                    };
                    if let Some((kept, _)) = view.thumbnails.kept.get_mut(&key) {
                        *kept = thumbnail;
                    }
                    view.forget_thumbnails(cx);
                    view.read_thumbnails(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Lets go of the ones not seen for longest, in memory and in the graphics card.
    fn forget_thumbnails(&mut self, cx: &mut Context<Self>) {
        let clock = self.thumbnails.clock;
        let kept = &mut self.thumbnails.kept;
        if kept.len() <= LIMIT {
            return;
        }
        let mut used: Vec<u64> = kept.values().map(|(_, used)| *used).collect();
        used.sort_unstable();
        // A quarter at once, so it does not run for every picture.
        let oldest = used[LIMIT / 4];
        let mut gone = Vec::new();
        kept.retain(|_, (thumbnail, used)| {
            let keep =
                *used > oldest || *used + 1 >= clock || matches!(thumbnail, Thumbnail::Pending);
            if !keep && let Thumbnail::Ready(picture, _) = thumbnail {
                gone.push(picture.clone());
            }
            keep
        });
        cx.defer(move |cx| {
            for picture in gone {
                cx.drop_image(picture, None);
            }
        });
    }

    /// The color profile is applied or not from now on.
    pub(super) fn reset_thumbnails(&mut self, cx: &mut Context<Self>) {
        let old = std::mem::take(&mut self.thumbnails.kept);
        self.thumbnails.waiting.clear();
        cx.defer(move |cx| {
            for (thumbnail, _) in old.into_values() {
                if let Thumbnail::Ready(picture, _) = thumbnail {
                    cx.drop_image(picture, None);
                }
            }
        });
    }
}
