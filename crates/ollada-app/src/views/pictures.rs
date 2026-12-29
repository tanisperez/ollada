//! The images in memory: the one on screen and the ones next to it, read in the background. Moving
//! to the next one is then immediate.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::*;
use ollada_core::{Edit, Item, View};
use ollada_image::{ImageError, Loaded, Want, cut};

use crate::state::levels;

use super::root::{AppView, Mode};

/// Images read at the same time: a key held down leaves one behind, and the last still starts.
const WORKERS: usize = 2;
/// An image that takes longer than this to read shows a ring. A faster one would only flicker.
pub(super) const SLOW: Duration = Duration::from_millis(200);

/// A piece of a copy of an image, ready for the graphics card.
struct Tile {
    /// Left, top, width and height, in pixels of the copy.
    part: [u32; 4],
    covers: [u32; 4],
    image: Arc<RenderImage>,
}

/// The same image at one size.
pub(super) struct Level {
    pub width: u32,
    height: u32,
    tiles: Vec<Tile>,
}

impl Level {
    fn new(pixels: ollada_image::Pixels) -> Self {
        let (width, height) = pixels.dimensions();
        let tiles = cut::cut(pixels)
            .into_iter()
            .map(|piece| Tile {
                part: piece.part,
                covers: piece.covers,
                image: render_image(piece.pixels),
            })
            .collect();
        Level {
            width,
            height,
            tiles,
        }
    }

    /// Draws it with its corner at `origin` and `size` large, in device pixels of the window.
    pub(super) fn paint(&self, origin: (f32, f32), size: (f32, f32), window: &mut Window) {
        let scale = window.scale_factor();
        // On whole pixels: at 100% each one of the image is one of the screen.
        let origin = (origin.0.round(), origin.1.round());
        let x = |x: u32| origin.0 + x as f32 * size.0 / self.width as f32;
        let y = |y: u32| origin.1 + y as f32 * size.1 / self.height as f32;
        let area = |[left, top, width, height]: [u32; 4]| {
            Bounds::from_corners(
                point(px(x(left) / scale), px(y(top) / scale)),
                point(px(x(left + width) / scale), px(y(top + height) / scale)),
            )
        };
        let clip = window.content_mask().bounds;
        for tile in &self.tiles {
            let bounds = area(tile.covers);
            if !bounds.intersects(&clip) {
                continue;
            }
            // The pixel it shares with its neighbors helps to mix them but does not show.
            let shown = match self.tiles.len() {
                1 => bounds,
                _ => rounded(area(tile.part), scale),
            };
            window.with_content_mask(Some(ContentMask { bounds: shown }), |window| {
                let image = tile.image.clone();
                if let Err(error) =
                    window.paint_image(bounds, bounds, Corners::default(), image, 0, false)
                {
                    log::warn!("an image was not drawn: {error}");
                }
            });
        }
    }
}

/// The nearest whole pixels of the screen, so two pieces meet without a gap.
fn rounded(bounds: Bounds<Pixels>, scale: f32) -> Bounds<Pixels> {
    let whole = |value: Pixels| px((f32::from(value) * scale).round() / scale);
    Bounds::from_corners(
        point(whole(bounds.left()), whole(bounds.top())),
        point(whole(bounds.right()), whole(bounds.bottom())),
    )
}

pub(super) fn render_image(pixels: ollada_image::Pixels) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
}

/// An image ready to draw.
pub(super) struct Picture {
    /// The size of the file, before the changes.
    pub original: (u32, u32),
    pub size: (u32, u32),
    levels: Vec<Level>,
    frames: Vec<(Level, Duration)>,
    pub transparent: bool,
    complete: bool,
}

impl Picture {
    /// Slow: it goes with the reading, in the background.
    fn new(loaded: Loaded) -> Self {
        Picture {
            original: loaded.original,
            size: loaded.size,
            levels: loaded.levels.into_iter().map(Level::new).collect(),
            frames: loaded
                .frames
                .into_iter()
                .map(|frame| (Level::new(frame.pixels), frame.time))
                .collect(),
            transparent: loaded.transparent,
            complete: loaded.complete,
        }
    }

    pub(super) fn moves(&self) -> bool {
        !self.frames.is_empty()
    }

    /// The copy to draw at `scale`. A moving image has only its frames.
    pub(super) fn level(&self, scale: f32, frame: usize) -> &Level {
        if let Some((level, _)) = self.frames.get(frame) {
            return level;
        }
        let widths = self.levels.iter().map(|level| level.width);
        &self.levels[levels::best(widths, self.size.0, scale)]
    }

    fn enough(&self, scale: f32) -> bool {
        self.complete || levels::enough(self.levels[0].width, self.size.0, scale)
    }

    fn images(&self) -> Vec<Arc<RenderImage>> {
        self.levels
            .iter()
            .chain(self.frames.iter().map(|(level, _)| level))
            .flat_map(|level| level.tiles.iter().map(|tile| tile.image.clone()))
            .collect()
    }
}

/// A file as it was with some changes: when any of it differs, it is another image.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Key {
    path: PathBuf,
    modified: Option<SystemTime>,
    edit: Edit,
    color: bool,
}

/// What came out of reading an image.
enum Slot {
    Ready(Rc<Picture>),
    Failed(Rc<ImageError>),
}

/// The images of the window.
#[derive(Default)]
pub(super) struct Pictures {
    kept: HashMap<Key, Slot>,
    reading: Vec<Key>,
    /// The last one drawn. After a change it stays until the new one is ready.
    shown: Option<(PathBuf, Rc<Picture>)>,
    /// Whether the one on screen is taking long.
    pub slow: bool,
    /// The way the user goes: that neighbor is read first.
    pub backwards: bool,
    moving: Option<Moving>,
}

/// An animation on screen.
struct Moving {
    picture: Rc<Picture>,
    frame: usize,
    _task: Task<()>,
}

/// What there is of the image on screen.
pub(super) enum Current {
    Picture(Rc<Picture>),
    Failed(Rc<ImageError>),
    Reading,
}

impl AppView {
    pub(super) fn edit_of(&self, item: &Item) -> Edit {
        self.edits.get(&item.path).copied().unwrap_or_default()
    }

    fn key(&self, item: &Item) -> Key {
        Key {
            path: item.path.clone(),
            modified: item.modified,
            edit: self.edit_of(item),
            color: self.settings.color_profile,
        }
    }

    /// The image on screen, or what it was before the last change while the new one is read.
    pub(super) fn current_picture(&self) -> Current {
        let Some(item) = self.gallery.current() else {
            return Current::Reading;
        };
        match self.pictures.kept.get(&self.key(item)) {
            Some(Slot::Ready(picture)) => Current::Picture(picture.clone()),
            Some(Slot::Failed(error)) => Current::Failed(error.clone()),
            None => match &self.pictures.shown {
                Some((path, picture)) if *path == item.path => Current::Picture(picture.clone()),
                _ => Current::Reading,
            },
        }
    }

    /// The image on screen when it is ready with all its changes.
    pub(super) fn ready_picture(&self) -> Option<Rc<Picture>> {
        match self.pictures.kept.get(&self.key(self.gallery.current()?)) {
            Some(Slot::Ready(picture)) => Some(picture.clone()),
            _ => None,
        }
    }

    pub(super) fn animation_frame(&self) -> usize {
        self.pictures
            .moving
            .as_ref()
            .map_or(0, |moving| moving.frame)
    }

    /// How the image on screen shows. `None` until its size is known.
    pub(super) fn view(&self) -> Option<View> {
        let size = match self.current_picture() {
            Current::Picture(picture) => picture.size,
            Current::Failed(_) => return None,
            Current::Reading => self.thumbnail_size(self.gallery.current()?)?,
        };
        let window = self.stage.get();
        (window.0 > 0.0 && window.1 > 0.0).then_some(View {
            image: (size.0 as f32, size.1 as f32),
            window,
            zoom: self.zoom,
            enlarge: self.settings.enlarge_small,
            center: self.center,
        })
    }

    /// The next image to read and how much of it: the one on screen, then its neighbors.
    fn wanted(&self) -> Option<(Key, Want)> {
        let stage = self.stage.get();
        if self.mode != Mode::Image || stage.0 <= 0.0 || stage.1 <= 0.0 {
            return None;
        }
        let whole = Want::Fit(stage.0.ceil() as u32, stage.1.ceil() as u32);
        let current = self.key(self.gallery.current()?);
        let free = |key: &Key| !self.pictures.reading.contains(key);
        match self.pictures.kept.get(&current) {
            None => {
                // At a fixed zoom, the reduced copy would only be read to throw it away.
                let want = match self.zoom {
                    ollada_core::Zoom::Factor(scale) if scale >= 0.5 => levels::wanted(scale),
                    _ => whole,
                };
                return free(&current).then_some((current, want));
            }
            Some(Slot::Ready(picture)) => {
                if let Some(view) = self.view()
                    && !picture.enough(view.scale())
                    && free(&current)
                {
                    let shown = view.shown();
                    let want = match self.zoom {
                        // The window grew: another reduced copy, not the whole image.
                        ollada_core::Zoom::Fit => {
                            Want::Fit(shown.0.ceil() as u32, shown.1.ceil() as u32)
                        }
                        _ => levels::wanted(view.scale()),
                    };
                    return Some((current, want));
                }
            }
            Some(Slot::Failed(_)) => {}
        }
        self.neighbors()
            .into_iter()
            .find(|key| !self.pictures.kept.contains_key(key) && free(key))
            .map(|key| (key, whole))
    }

    /// The images next to the one on screen, first the one the user goes to.
    fn neighbors(&self) -> Vec<Key> {
        let first = if self.pictures.backwards { -1 } else { 1 };
        [first, -first]
            .into_iter()
            .filter_map(|by| self.gallery.neighbor(by, self.settings.wrap))
            .filter(|index| *index != self.gallery.index())
            .map(|index| self.key(&self.gallery.items()[index]))
            .collect()
    }

    /// Reads what is missing. It is called whenever the image, its changes, the zoom or the size
    /// of the window change.
    pub(super) fn read_pictures(&mut self, cx: &mut Context<Self>) {
        self.forget_pictures(cx);
        self.animate(cx);
        while self.pictures.reading.len() < WORKERS
            && let Some((key, want)) = self.wanted()
        {
            self.pictures.reading.push(key.clone());
            let asked = key.clone();
            let read = cx.background_spawn(async move {
                let started = std::time::Instant::now();
                let loaded = ollada_image::load(&asked.path, want, &asked.edit, asked.color)?;
                let picture = Picture::new(loaded);
                log::debug!("read {want:?} in {} ms", started.elapsed().as_millis());
                Ok::<_, ImageError>(picture)
            });
            cx.spawn(async move |this, cx| {
                let result = read.await;
                let _ = this.update(cx, |view, cx| {
                    view.pictures.reading.retain(|other| *other != key);
                    let slot = match result {
                        Ok(picture) => Slot::Ready(Rc::new(picture)),
                        Err(error) => {
                            log::info!("an image cannot be read: {error}");
                            Slot::Failed(Rc::new(error))
                        }
                    };
                    if let Some(Slot::Ready(old)) = view.pictures.kept.insert(key, slot) {
                        view.free(vec![old], cx);
                    }
                    view.read_pictures(cx);
                    cx.notify();
                });
            })
            .detach();
        }
        self.watch_slow(cx);
    }

    /// Says that an image takes long, after a moment.
    fn watch_slow(&mut self, cx: &mut Context<Self>) {
        let waiting = self.mode == Mode::Image
            && !self.gallery.is_empty()
            && matches!(self.current_picture(), Current::Reading);
        if !waiting {
            self.pictures.slow = false;
            self.slow_task = None;
        } else if self.slow_task.is_none() {
            self.slow_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SLOW).await;
                let _ = this.update(cx, |view, cx| {
                    view.pictures.slow = true;
                    cx.notify();
                });
            }));
        }
    }

    /// Lets go of the images far from the one on screen, and of the old states of this one.
    fn forget_pictures(&mut self, cx: &mut Context<Self>) {
        let current = self.gallery.current().map(|item| self.key(item));
        // The one on screen now becomes the one that stays while a change is read.
        if let Some(key) = &current
            && let Some(Slot::Ready(picture)) = self.pictures.kept.get(key)
        {
            let new = Some((key.path.clone(), picture.clone()));
            if let Some((_, old)) = std::mem::replace(&mut self.pictures.shown, new) {
                self.free(vec![old], cx);
            }
        }
        let mut near = self.neighbors();
        near.extend(current);
        let gone: Vec<Rc<Picture>> = self
            .pictures
            .kept
            .extract_if(|key, _| !near.contains(key))
            .filter_map(|(_, slot)| match slot {
                Slot::Ready(picture) => Some(picture),
                Slot::Failed(_) => None,
            })
            .collect();
        self.free(gone, cx);
    }

    /// Reads the image on screen again, after an error.
    pub(super) fn retry_picture(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = self.gallery.current().map(|item| self.key(item)) {
            self.pictures.kept.remove(&key);
        }
        self.refresh(cx);
        self.read_pictures(cx);
        cx.notify();
    }

    /// Gives back the memory of the graphics card, except for what still shows.
    fn free(&self, pictures: Vec<Rc<Picture>>, cx: &mut Context<Self>) {
        let in_use = |picture: &Rc<Picture>| {
            let shown = self.pictures.shown.iter().map(|(_, picture)| picture);
            let kept = self.pictures.kept.values().filter_map(|slot| match slot {
                Slot::Ready(picture) => Some(picture),
                Slot::Failed(_) => None,
            });
            shown.chain(kept).any(|other| Rc::ptr_eq(other, picture))
        };
        let images: Vec<_> = pictures
            .iter()
            .filter(|picture| !in_use(picture))
            .flat_map(|picture| picture.images())
            .collect();
        if !images.is_empty() {
            cx.defer(move |cx| {
                for image in images {
                    cx.drop_image(image, None);
                }
            });
        }
    }

    /// Moves the animation on screen, if there is one. Out of sight it stops.
    fn animate(&mut self, cx: &mut Context<Self>) {
        let picture = self
            .ready_picture()
            .filter(|picture| self.mode == Mode::Image && picture.moves());
        let Some(picture) = picture else {
            self.pictures.moving = None;
            return;
        };
        if let Some(moving) = &self.pictures.moving
            && Rc::ptr_eq(&moving.picture, &picture)
        {
            return;
        }
        let times: Vec<Duration> = picture.frames.iter().map(|(_, time)| *time).collect();
        let task = cx.spawn(async move |this, cx| {
            for (frame, time) in times.iter().enumerate().cycle() {
                cx.background_executor().timer(*time).await;
                let next = (frame + 1) % times.len();
                let told = this.update(cx, |view, cx| {
                    if let Some(moving) = &mut view.pictures.moving {
                        moving.frame = next;
                    }
                    cx.notify();
                });
                if told.is_err() {
                    return;
                }
            }
        });
        self.pictures.moving = Some(Moving {
            picture,
            frame: 0,
            _task: task,
        });
    }
}
