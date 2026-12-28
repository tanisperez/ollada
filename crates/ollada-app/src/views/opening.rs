//! Opening images and folders, reading the folder again and going from one image to another.

use std::path::{Path, PathBuf};

use gpui_kit::*;
use ollada_core::{Edit, Gallery, Item, Sorting, Zoom};
use ollada_image::folder;
use rust_i18n::t;

use crate::state::launch::{self, Target};
use crate::state::recents;
use crate::state::settings::OpenZoom;

use super::root::{AppView, Mode};

impl AppView {
    pub(super) fn open_target(&mut self, target: Target, cx: &mut Context<Self>) {
        self.close_tool(cx);
        self.failure = None;
        match target {
            Target::Image(path) => self.open_image(path, cx),
            Target::Images(paths) => self.open_images(paths, cx),
            Target::Folder(path) => self.open_folder(path, cx),
        }
    }

    /// Shows an image at once and reads its folder meanwhile.
    fn open_image(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let folder = path.parent().map(Path::to_path_buf);
        let same = folder.is_some() && folder == self.folder;
        self.set_folder(folder.clone(), cx);
        self.mode = Mode::Image;
        if !same {
            self.gallery = Gallery::new(Vec::new(), self.settings.sort);
            self.folders.clear();
        }
        self.listing = true;
        let first = cx.background_spawn({
            let path = path.clone();
            async move { folder::item(&path).unwrap_or_else(|_| missing(&path)) }
        });
        let rest = folder.map(|folder| cx.background_spawn(async move { folder::read(&folder) }));
        self.opening = Some(cx.spawn(async move |this, cx| {
            let item = first.await;
            let _ = this.update(cx, |view, cx| {
                view.gallery.insert(item.clone());
                view.gallery.show(&item.path);
                view.image_changed(cx);
            });
            let contents = match rest {
                Some(rest) => rest.await,
                None => Ok(folder::Contents::default()),
            };
            let _ = this.update(cx, |view, cx| {
                view.listing = false;
                match contents {
                    Ok(mut contents) => {
                        // An image whose name does not say so was still asked for.
                        if !contents.images.iter().any(|other| other.path == item.path) {
                            contents.images.push(item);
                        }
                        view.set_contents(contents, cx);
                    }
                    Err(error) => log::warn!("a folder cannot be read: {error}"),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn open_images(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.set_folder(None, cx);
        self.mode = Mode::Image;
        self.folders.clear();
        self.gallery = Gallery::new(Vec::new(), self.settings.sort);
        self.listing = true;
        let first = paths.first().cloned();
        let read = cx.background_spawn(async move { items(&paths) });
        self.opening = Some(cx.spawn(async move |this, cx| {
            let items = read.await;
            let _ = this.update(cx, |view, cx| {
                view.listing = false;
                view.gallery = Gallery::new(items, view.settings.sort);
                if let Some(first) = first {
                    view.gallery.show(&first);
                }
                view.image_changed(cx);
            });
        }));
        cx.notify();
    }

    pub(super) fn open_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.set_folder(Some(path.clone()), cx);
        self.set_mode(Mode::Grid, cx);
        self.folders.clear();
        self.gallery = Gallery::new(Vec::new(), self.settings.sort);
        self.grid_scroll.set_offset(Point::default());
        self.listing = true;
        let read = cx.background_spawn(async move { folder::read(&path) });
        self.opening = Some(cx.spawn(async move |this, cx| {
            let contents = read.await;
            let _ = this.update(cx, |view, cx| {
                view.listing = false;
                match contents {
                    Ok(contents) => {
                        view.folders = contents.folders;
                        view.gallery = Gallery::new(contents.images, view.settings.sort);
                        view.image_changed(cx);
                    }
                    Err(error) => {
                        log::warn!("a folder cannot be read: {error}");
                        view.failure = Some(error.to_string());
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn set_folder(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(folder) = &folder {
            self.recents.add(folder);
            self.save_recents(cx);
        }
        self.folder = folder;
    }

    pub(super) fn save_recents(&self, cx: &mut Context<Self>) {
        let recents = self.recents.clone();
        cx.background_spawn(async move { recents::save(&recents) })
            .detach();
    }

    /// Reads the folder again, keeping the image on screen.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.listing || (self.gallery.is_empty() && self.folder.is_none()) {
            return;
        }
        let folder = self.folder.clone();
        let paths: Vec<PathBuf> = match folder {
            Some(_) => self.gallery.current().map(|item| item.path.clone()),
            None => None,
        }
        .into_iter()
        .chain(
            self.gallery
                .items()
                .iter()
                .filter(|_| folder.is_none())
                .map(|item| item.path.clone()),
        )
        .collect();
        let read = cx.background_spawn(async move {
            let known = items(&paths);
            match folder {
                None => Ok(folder::Contents {
                    images: known,
                    folders: Vec::new(),
                }),
                Some(folder) => folder::read(&folder).map(|mut contents| {
                    // The one on screen may have a name that does not say it is an image.
                    contents.images.extend(
                        known
                            .into_iter()
                            .filter(|item| ollada_core::Format::of(&item.path).is_none()),
                    );
                    contents
                }),
            }
        });
        self.opening = Some(cx.spawn(async move |this, cx| {
            let contents = read.await;
            let _ = this.update(cx, |view, cx| match contents {
                Ok(contents) => {
                    view.failure = None;
                    view.set_contents(contents, cx);
                }
                // A disk that is gone: what was read stays.
                Err(error) => log::info!("the folder cannot be read again: {error}"),
            });
        }));
    }

    fn set_contents(&mut self, contents: folder::Contents, cx: &mut Context<Self>) {
        let before = self.gallery.items().to_vec();
        self.gallery.refresh(contents.images);
        if before == self.gallery.items() && self.folders == contents.folders {
            return;
        }
        self.folders = contents.folders;
        self.film_follows();
        self.read_pictures(cx);
        self.read_info(cx);
        cx.notify();
    }

    /// Another image is on screen.
    pub(super) fn image_changed(&mut self, cx: &mut Context<Self>) {
        self.close_tool(cx);
        self.pictures.slow = false;
        self.slow_task = None;
        self.zoom = match self.settings.open_zoom {
            OpenZoom::Fit => Zoom::Fit,
            OpenZoom::Actual => Zoom::Factor(1.0),
            OpenZoom::Keep => self.zoom,
        };
        if self.settings.open_zoom != OpenZoom::Keep {
            self.center = (0.5, 0.5);
        }
        self.film_follows();
        self.read_pictures(cx);
        self.read_info(cx);
        self.restart_slideshow(cx);
        cx.notify();
    }

    /// Shows the image `by` places away, if there is one.
    pub(super) fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(index) = self.gallery.neighbor(by, self.settings.wrap)
            && index != self.gallery.index()
        {
            self.pictures.backwards = by < 0;
            self.show(index, cx);
        }
    }

    pub(super) fn show(&mut self, index: usize, cx: &mut Context<Self>) {
        self.gallery.show_index(index);
        self.image_changed(cx);
    }

    pub(super) fn set_sorting(&mut self, sorting: Sorting, cx: &mut Context<Self>) {
        self.settings.sort = sorting;
        self.save_settings(cx);
        self.gallery.set_sorting(sorting);
        self.film_follows();
        self.reveal_current();
        self.read_pictures(cx);
        cx.notify();
    }

    pub(super) fn go_up(&mut self, cx: &mut Context<Self>) {
        let up = self
            .folder
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        if let Some(up) = up {
            self.open_target(Target::Folder(up), cx);
        }
    }

    /// Asks the system for an image or for a folder.
    pub(super) fn ask_to_open(&mut self, folders: bool, cx: &mut Context<Self>) {
        let title = match folders {
            true => t!("open.folder_title"),
            false => t!("open.image_title"),
        };
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: !folders,
            prompt: Some(title.into_owned().into()),
        });
        cx.spawn(async move |this, cx| match asked.await {
            Ok(Ok(Some(paths))) => {
                let _ = this.update(cx, |view, cx| view.open_paths(paths, cx));
            }
            Ok(Err(error)) => log::warn!("the system could not ask for a file: {error}"),
            _ => {}
        })
        .detach();
    }

    /// Opens what the user chose or dropped. Finding out what it is touches the disk.
    pub(super) fn open_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async move {
            let current = std::env::current_dir().unwrap_or_default();
            launch::target(&paths, &current)
        });
        cx.spawn(async move |this, cx| {
            if let Some(target) = read.await {
                let _ = this.update(cx, |view, cx| view.open_target(target, cx));
            }
        })
        .detach();
    }

    /// Whether an image has changes that are not saved.
    pub(super) fn is_changed(&self, item: &Item) -> bool {
        self.edits
            .get(&item.path)
            .is_some_and(|edit: &Edit| !edit.is_none())
    }
}

/// The files that still exist.
fn items(paths: &[PathBuf]) -> Vec<Item> {
    paths
        .iter()
        .filter_map(|path| folder::item(path).ok())
        .collect()
}

/// A file that is not there: its place on screen says why it does not show.
fn missing(path: &Path) -> Item {
    Item {
        path: path.to_path_buf(),
        name: crate::state::crumbs::name_of(path),
        bytes: 0,
        modified: None,
    }
}
