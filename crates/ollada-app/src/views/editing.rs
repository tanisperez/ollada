//! The changes of the images: making them, undoing them and saving them. Nothing touches a file
//! until it is saved.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use ollada_core::{Edit, Format, Item, Ratio, Rect, Turn};
use ollada_image::{folder, save};
use rust_i18n::t;
use telaio_ui::components::{
    GhostButton, ModalPlacement, PrimaryButton, SecondaryButton, framed_dialog, modal_body,
    modal_footer, modal_header_with_icon,
};

use crate::state::format;
use crate::state::locale::plural;
use crate::theme::PaletteExt;
use crate::theme::metrics::{MODAL_WIDTH_DEFAULT, NOTICE_HEIGHT, RADIUS_XS};

use super::root::{AppView, Mode, Tool, Undone};
use super::thumbnails::Thumbnail;

/// Changed images listed when the window closes. The others are only counted.
const LISTED: usize = 5;

/// What to do when everything is saved.
#[derive(Clone, Copy, PartialEq, Eq)]
enum After {
    Nothing,
    Close,
}

impl AppView {
    /// Whether the image on screen can be changed. A drawing and an animation cannot.
    pub(super) fn can_edit(&self) -> bool {
        self.mode == Mode::Image
            && self.ready_picture().is_some_and(|picture| !picture.moves())
            && self
                .gallery
                .current()
                .is_some_and(|item| Format::of(&item.path) != Some(Format::Svg))
    }

    fn set_edit(&mut self, path: &Path, edit: Edit) {
        match edit.is_none() {
            true => self.edits.remove(path),
            false => self.edits.insert(path.to_path_buf(), edit),
        };
    }

    /// Changes the image on screen.
    fn change_image(
        &mut self,
        change: impl FnOnce(Edit, (u32, u32)) -> Edit,
        cx: &mut Context<Self>,
    ) {
        let Some((picture, item)) = self.ready_picture().zip(self.gallery.current().cloned())
        else {
            return;
        };
        if !self.can_edit() || self.saving.contains(&item.path) {
            return;
        }
        let before = self.edit_of(&item);
        self.undo.push(Undone::Edit(item.path.clone(), before));
        self.set_edit(&item.path, change(before, picture.original));
        self.tool = None;
        self.center = (0.5, 0.5);
        self.read_pictures(cx);
        cx.notify();
    }

    pub(super) fn turn(&mut self, turn: Turn, cx: &mut Context<Self>) {
        self.change_image(|edit, original| edit.turned(turn, original), cx);
    }

    /// Puts back the changes an image had.
    pub(super) fn undo_edit(&mut self, path: &Path, edit: Edit, cx: &mut Context<Self>) {
        self.close_tool(cx);
        self.set_edit(path, edit);
        self.read_pictures(cx);
        cx.notify();
    }

    pub(super) fn open_crop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = matches!(self.tool, Some(Tool::Crop { .. }));
        self.close_tool(cx);
        let Some((picture, item)) = self.ready_picture().zip(self.gallery.current()) else {
            return;
        };
        if was_open || !self.can_edit() {
            return;
        }
        let whole = self.edit_of(item).cropped_size(picture.original);
        // The whole image has to be on screen.
        self.set_zoom(ollada_core::Zoom::Fit, cx);
        let frame = Rect::whole(whole);
        self.tool = Some(Tool::Crop {
            ratio: Ratio::Free,
            frame,
            whole,
        });
        self.fields.show(whole, window, cx);
        cx.notify();
    }

    pub(super) fn open_resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = matches!(self.tool, Some(Tool::Resize { .. }));
        self.close_tool(cx);
        let Some((picture, item)) = self.ready_picture().zip(self.gallery.current()) else {
            return;
        };
        if was_open || !self.can_edit() {
            return;
        }
        let whole = self.edit_of(item).cropped_size(picture.original);
        self.tool = Some(Tool::Resize {
            size: picture.size,
            whole,
            locked: true,
        });
        self.fields.show(picture.size, window, cx);
        cx.notify();
    }

    pub(super) fn close_tool(&mut self, cx: &mut Context<Self>) {
        self.crop_hover = None;
        self.drag = None;
        if self.tool.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn apply_tool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.tool {
            Some(Tool::Crop { frame, whole, .. }) => {
                if frame != Rect::whole(whole) {
                    self.change_image(|edit, original| edit.cropped(frame, original), cx);
                }
            }
            Some(Tool::Resize { size, .. }) => {
                self.change_image(|edit, original| edit.resized(size, original), cx);
            }
            None => return,
        }
        self.close_tool(cx);
        // The field that had the focus is gone.
        self.focus.focus(window, cx);
    }

    /// Says that the image on screen has changes, with what to do about them.
    pub(super) fn render_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let item = self.gallery.current()?;
        if self.mode != Mode::Image || !self.is_changed(item) {
            return None;
        }
        let palette = cx.palette();
        let saving = self.saving.contains(&item.path);
        let writable = Format::of(&item.path).is_some_and(Format::writable);
        let text = t!(
            "notice.changes",
            changes = format::changes(&self.edit_of(item))
        );
        Some(
            h_flex()
                .flex_none()
                .h(px(NOTICE_HEIGHT))
                .pl(px(14.0))
                .pr(px(8.0))
                .gap(px(8.0))
                .bg(palette.warning_subtle)
                .border_b_1()
                .border_color(palette.border)
                .child(
                    Icon::new(IconName::Pencil)
                        .flex_none()
                        .with_size(px(14.0))
                        .text_color(palette.warning),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex_none()
                                .max_w(relative(0.5))
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(item.name.clone()),
                        )
                        .child(div().min_w_0().truncate().child(text)),
                )
                .child(
                    GhostButton::new("notice-discard", t!("notice.discard"))
                        .disabled(saving)
                        .on_click(cx.listener(|this, _, _, cx| this.discard(cx))),
                )
                .child(
                    SecondaryButton::new("notice-save-as", t!("action.save_as"))
                        .disabled(saving)
                        .on_click(cx.listener(|this, _, window, cx| this.save_as(window, cx))),
                )
                .when(writable, |bar| {
                    bar.child(
                        PrimaryButton::new("notice-save", t!("action.save"))
                            .disabled(saving)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    )
                })
                .into_any_element(),
        )
    }

    /// Drops the changes of the image on screen. It can be undone.
    fn discard(&mut self, cx: &mut Context<Self>) {
        self.change_image(|_, _| Edit::default(), cx);
    }

    fn save_options(&self) -> save::Options {
        save::Options {
            quality: self.settings.jpeg_quality.round() as u8,
            keep_data: self.settings.keep_data,
        }
    }

    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.gallery.current().filter(|item| self.is_changed(item)) else {
            return;
        };
        match Format::of(&item.path).is_some_and(Format::writable) {
            true => {
                let path = item.path.clone();
                self.save_images(vec![path], After::Nothing, window, cx);
            }
            false => self.save_as(window, cx),
        }
    }

    /// Writes the changes of some images in their files.
    fn save_images(
        &mut self,
        paths: Vec<PathBuf>,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_tool(cx);
        let work: Vec<(PathBuf, Edit)> = paths
            .into_iter()
            .filter(|path| !self.saving.contains(path))
            .filter_map(|path| Some((path.clone(), *self.edits.get(&path)?)))
            .collect();
        self.saving
            .extend(work.iter().map(|(path, _)| path.clone()));
        let options = self.save_options();
        let write = cx.background_spawn(async move {
            work.into_iter()
                .map(|(path, edit)| {
                    let result = save::save(&path, &path, &edit, options)
                        .and_then(|()| Ok(folder::item(&path)?));
                    (path, result)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = write.await;
            let _ = this.update_in(cx, |view, window, cx| {
                for (path, result) in done {
                    view.saving.remove(&path);
                    match result {
                        Ok(item) => view.saved(&path, item),
                        Err(error) => {
                            log::warn!("an image was not saved: {error}");
                            let name = crate::state::crumbs::name_of(&path);
                            let text = t!("save.failed", name = name, error = error.to_string());
                            window.push_notification(Notification::error(text.into_owned()), cx);
                        }
                    }
                }
                view.read_pictures(cx);
                view.read_info(cx);
                cx.notify();
                if after == After::Close && view.edits.is_empty() {
                    window.remove_window();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The file has the changes now.
    fn saved(&mut self, path: &Path, item: Item) {
        self.edits.remove(path);
        self.undo
            .retain(|undone| !matches!(undone, Undone::Edit(other, _) if other == path));
        if self.gallery.find(path).is_some() {
            self.gallery.insert(item);
        }
    }

    pub(super) fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.gallery.current().cloned() else {
            return;
        };
        if self.saving.contains(&item.path) {
            return;
        }
        self.close_tool(cx);
        let edit = self.edit_of(&item);
        let directory = item.path.parent().unwrap_or(Path::new("")).to_path_buf();
        let asked = cx.prompt_for_new_path(&directory, Some(&copy_name(&item.path)));
        let options = self.save_options();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(target))) = asked.await else {
                return;
            };
            let target = with_extension(target, &item.path);
            let known = Format::of(&target).is_some_and(Format::writable);
            let result = match known {
                false => Err(t!("save.format", formats = writable_names()).into_owned()),
                true => {
                    let (source, target) = (item.path.clone(), target.clone());
                    cx.background_spawn(async move {
                        save::save(&source, &target, &edit, options)?;
                        Ok(folder::item(&target)?)
                    })
                    .await
                    .map_err(|error: ollada_image::ImageError| {
                        let name = crate::state::crumbs::name_of(&item.path);
                        t!("save.failed", name = name, error = error.to_string()).into_owned()
                    })
                }
            };
            let _ = this.update_in(cx, |view, window, cx| match result {
                Err(text) => window.push_notification(Notification::error(text), cx),
                Ok(new) => {
                    // The changes are in the new file: the old one stays as it was.
                    view.edits.remove(&item.path);
                    if new.path.parent() == view.folder.as_deref() {
                        view.gallery.insert(new.clone());
                        view.gallery.show(&new.path);
                    } else {
                        let name = crate::state::crumbs::name_of(&new.path);
                        let text = t!("save.done", name = name).into_owned();
                        window.push_notification(Notification::success(text), cx);
                    }
                    view.image_changed(cx);
                }
            });
        })
        .detach();
    }

    /// Whether the window can close now. With changes, it asks first.
    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.edits.is_empty() && self.saving.is_empty() {
            return true;
        }
        if window.has_active_dialog(cx) {
            return false;
        }
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, window, _| {
            let (content, enter) = (view.clone(), view.clone());
            let dialog = dialog.overlay_closable(false).on_ok(move |_, window, cx| {
                enter.update(cx, |view, cx| view.save_all_and_close(window, cx));
                true
            });
            framed_dialog(
                dialog,
                MODAL_WIDTH_DEFAULT,
                None,
                ModalPlacement::DEFAULT,
                window,
                move |_, cx| content.update(cx, |view, cx| view.render_unsaved(cx)),
            )
        });
        false
    }

    fn save_all_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.edits.keys().cloned().collect();
        self.save_images(paths, After::Close, window, cx);
    }

    fn render_unsaved(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let mut paths: Vec<PathBuf> = self.edits.keys().cloned().collect();
        paths.sort();
        let count = paths.len();
        let rows: Vec<AnyElement> = paths
            .iter()
            .take(LISTED)
            .map(|path| {
                let name = crate::state::crumbs::name_of(path);
                let edit = self.edits.get(path).copied().unwrap_or_default();
                let item = self
                    .gallery
                    .find(path)
                    .map(|index| self.gallery.items()[index].clone());
                let thumbnail = item.map(|item| self.thumbnail(&item, cx));
                h_flex()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(60.0))
                            .h(px(40.0))
                            .rounded(px(RADIUS_XS))
                            .overflow_hidden()
                            .bg(palette.raised)
                            .when_some(thumbnail, |place, thumbnail| match thumbnail {
                                Thumbnail::Ready(picture, _) => place
                                    .child(img(picture).size_full().object_fit(ObjectFit::Cover)),
                                _ => place,
                            }),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .gap(px(3.0))
                            .child(div().truncate().child(name))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(palette.fg_muted)
                                    .child(capitalized(&format::changes(&edit))),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        let more = count.saturating_sub(LISTED);
        v_flex()
            .child(modal_header_with_icon(
                IconName::Save,
                palette.fg_muted,
                t!("unsaved.title"),
                cx,
            ))
            .child(
                modal_body()
                    .child(
                        div()
                            .text_color(palette.fg_muted)
                            .child(plural("unsaved.text", count)),
                    )
                    .children(rows)
                    .when(more > 0, |body| {
                        body.child(
                            div()
                                .text_color(palette.fg_muted)
                                .child(plural("unsaved.more", more)),
                        )
                    }),
            )
            .child(
                modal_footer(cx)
                    .child(
                        GhostButton::new("unsaved-discard", t!("unsaved.discard")).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.edits.clear();
                                window.close_dialog(cx);
                                window.remove_window();
                            }),
                        ),
                    )
                    .child(div().flex_1())
                    .child(
                        SecondaryButton::new("unsaved-cancel", t!("edit.cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        PrimaryButton::new("unsaved-save", plural("unsaved.save", count))
                            .disabled(!self.saving.is_empty())
                            .on_click(cx.listener(|this, _, window, cx| {
                                window.close_dialog(cx);
                                this.save_all_and_close(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }
}

/// `Photo-2.jpg` for `Photo.jpg`, or a PNG for what cannot be written in its own format.
fn copy_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let writable = Format::of(path).is_some_and(Format::writable);
    match path.extension().filter(|_| writable) {
        Some(extension) => format!("{stem}-2.{}", extension.to_string_lossy()),
        None => format!("{stem}.png"),
    }
}

/// A name written without an extension gets the one of the source.
fn with_extension(target: PathBuf, source: &Path) -> PathBuf {
    if target.extension().is_some() {
        return target;
    }
    let extension = source
        .extension()
        .filter(|_| Format::of(source).is_some_and(Format::writable))
        .map_or_else(|| "png".into(), |extension| extension.to_os_string());
    target.with_extension(extension)
}

fn writable_names() -> String {
    let names: Vec<&str> = Format::ALL
        .into_iter()
        .filter(|format| format.writable())
        .map(Format::name)
        .collect();
    names.join(", ")
}

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    // Not `*`: gpui has another `test`.
    use std::path::Path;

    use super::{capitalized, copy_name, with_extension};

    #[test]
    fn a_copy_never_has_the_name_of_the_original() {
        assert_eq!(copy_name(Path::new("/a/Photo.JPG")), "Photo-2.JPG");
        assert_eq!(copy_name(Path::new("/a/anim.gif")), "anim.png");
    }

    #[test]
    fn a_name_without_extension_gets_one() {
        let named = |target: &str, source: &str| with_extension(target.into(), Path::new(source));
        assert_eq!(named("/b/new", "/a/x.jpg"), Path::new("/b/new.jpg"));
        assert_eq!(named("/b/new", "/a/x.gif"), Path::new("/b/new.png"));
        assert_eq!(named("/b/new.webp", "/a/x.jpg"), Path::new("/b/new.webp"));
    }

    #[test]
    fn a_text_starts_with_a_capital() {
        assert_eq!(capitalized("rotated, cropped"), "Rotated, cropped");
        assert_eq!(capitalized(""), "");
    }
}
