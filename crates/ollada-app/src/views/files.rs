//! What is done with the files: copying, renaming, the trash and undoing.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use ollada_core::Item;
use ollada_image::{Want, clipboard, folder, trash};
use rust_i18n::t;
use telaio_ui::components::{
    ConfirmDialog, GhostButton, ModalPlacement, PrimaryButton, SecondaryButton, copy_path,
    framed_dialog, modal_body, modal_footer, modal_header_with_icon, open_confirm_dialog,
    reveal_path, text_field_with_error,
};

use crate::state::crumbs::name_of;
use crate::state::locale::plural;
use crate::theme::PaletteExt;
use crate::theme::metrics::{CONTROL_HEIGHT, MODAL_WIDTH_DEFAULT, RADIUS_LG};

use super::root::{AppView, Mode, Undone};

/// How long the message of the trash stays.
const TOAST: Duration = Duration::from_secs(7);

/// A message over the image, with a way back.
pub(super) struct Toast {
    text: String,
    _hide: Task<()>,
}

/// The dialog that changes a name.
pub(super) struct Rename {
    path: PathBuf,
    input: Entity<InputState>,
    /// It is not changed, so the image is still one.
    extension: String,
    error: Option<String>,
    _typed: Subscription,
}

impl AppView {
    /// What the actions are about: the selection of the grid, or the image on screen.
    fn targets(&self) -> Vec<Item> {
        if self.mode == Mode::Grid && !self.gallery.selected().is_empty() {
            return self
                .gallery
                .items()
                .iter()
                .filter(|item| self.gallery.is_selected(&item.path))
                .cloned()
                .collect();
        }
        self.gallery.current().cloned().into_iter().collect()
    }

    /// Copies the pixels of the image on screen with its changes, or the files of the grid.
    pub(super) fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self.targets();
        let Some(first) = targets.first().cloned() else {
            return;
        };
        let files = self.mode == Mode::Grid;
        let (edit, color) = (self.edit_of(&first), self.settings.color_profile);
        let done = match files {
            true => plural("copy.files", targets.len()),
            false => t!("copy.image").into_owned(),
        };
        let copy = cx.background_spawn(async move {
            if files {
                let paths: Vec<PathBuf> = targets.into_iter().map(|item| item.path).collect();
                return clipboard::copy_files(&paths);
            }
            match ollada_image::load(&first.path, Want::Zoom(1.0), &edit, color) {
                Ok(loaded) => loaded.levels.first().is_some_and(clipboard::copy_pixels),
                Err(_) => false,
            }
        });
        cx.spawn_in(window, async move |_, cx| {
            let copied = copy.await;
            let _ = cx.update(|window, cx| {
                window.push_notification(
                    match copied {
                        true => Notification::info(done),
                        false => Notification::error(t!("copy.failed").into_owned()),
                    },
                    cx,
                )
            });
        })
        .detach();
    }

    pub(super) fn copy_paths(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<String> = self
            .targets()
            .iter()
            .map(|item| item.path.display().to_string())
            .collect();
        if !paths.is_empty() {
            copy_path(paths.join("\n"), window, cx);
        }
    }

    pub(super) fn show_in_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(item) = self.targets().first() {
            reveal_path(&item.path, false, cx);
        }
    }

    pub(super) fn trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self.targets();
        let Some(first) = targets.first() else {
            return;
        };
        if !self.settings.confirm_trash {
            self.trash_now(targets, window, cx);
            return;
        }
        let title = match targets.len() {
            1 => t!("trash.ask", name = first.name.as_str()).into_owned(),
            count => plural("trash.ask_many", count),
        };
        let weak = cx.weak_entity();
        let confirm = ConfirmDialog {
            title: title.into(),
            text: t!("trash.ask_detail").into_owned().into(),
            confirm_label: t!("action.trash").into_owned().into(),
            destructive: false,
            show_cancel: true,
            icon: Some(IconName::Trash),
            on_confirm: std::rc::Rc::new(move |window, cx| {
                let targets = targets.clone();
                let _ = weak.update(cx, |view, cx| view.trash_now(targets, window, cx));
            }),
        };
        open_confirm_dialog(window, cx, confirm);
    }

    fn trash_now(&mut self, items: Vec<Item>, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = items
            .into_iter()
            .map(|item| item.path)
            .filter(|path| !self.saving.contains(path))
            .collect();
        if paths.is_empty() {
            return;
        }
        let send = cx.background_spawn(async move {
            let failed = trash::send(&paths);
            (paths, failed)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (mut gone, failed) = send.await;
            let _ = this.update_in(cx, |view, window, cx| {
                gone.retain(|path| !failed.iter().any(|(other, _)| other == path));
                if let Some((path, error)) = failed.first() {
                    log::warn!("a file did not go to the trash: {error}");
                    let text = t!(
                        "trash.failed",
                        name = name_of(path),
                        error = error.to_string()
                    );
                    window.push_notification(Notification::error(text.into_owned()), cx);
                }
                if gone.is_empty() {
                    return;
                }
                for path in &gone {
                    view.edits.remove(path);
                }
                let text = match gone.as_slice() {
                    [path] => t!("trash.done", name = name_of(path)).into_owned(),
                    paths => plural("trash.done_many", paths.len()),
                };
                view.gallery.remove(&gone);
                view.undo.push(Undone::Trash(gone));
                view.show_toast(text, cx);
                view.image_changed(cx);
            });
        })
        .detach();
    }

    fn show_toast(&mut self, text: String, cx: &mut Context<Self>) {
        let hide = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST).await;
            let _ = this.update(cx, |view, cx| {
                view.toast = None;
                cx.notify();
            });
        });
        self.toast = Some(Toast { text, _hide: hide });
        cx.notify();
    }

    pub(super) fn render_toast(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.toast.as_ref()?;
        let palette = cx.palette();
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(16.0))
                .flex()
                .justify_center()
                .child(
                    h_flex()
                        .occlude()
                        .h(px(42.0))
                        .pl(px(14.0))
                        .pr(px(6.0))
                        .gap(px(10.0))
                        .rounded(px(RADIUS_LG))
                        .bg(palette.overlay)
                        .text_color(palette.fg)
                        .border_1()
                        .border_color(palette.border_strong)
                        .shadow(palette.modal_shadow.clone())
                        .child(
                            Icon::new(IconName::Trash)
                                .with_size(px(14.0))
                                .text_color(palette.fg_muted),
                        )
                        .child(toast.text.clone())
                        .child(GhostButton::new("toast-undo", t!("action.undo")).on_click(
                            cx.listener(|this, _, window, cx| this.undo_last(window, cx)),
                        )),
                )
                .into_any_element(),
        )
    }

    pub(super) fn undo_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.undo.pop() {
            None => {}
            Some(Undone::Edit(path, edit)) => {
                self.show_path(&path, cx);
                self.undo_edit(&path, edit, cx);
            }
            Some(Undone::Rename { from, to }) => {
                let name = name_of(&from);
                self.rename_to(to, name, false, window, cx);
            }
            Some(Undone::Trash(paths)) => self.restore(paths, window, cx),
        }
    }

    /// Goes to an image of the folder, when it is not the one on screen.
    fn show_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let other = self.gallery.current().is_some_and(|item| item.path != path);
        if other && self.gallery.show(path) {
            self.image_changed(cx);
        }
    }

    fn restore(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.toast = None;
        let restore = cx.background_spawn(async move {
            trash::restore(&paths)?;
            let items = paths.iter().filter_map(|path| folder::item(path).ok());
            Ok::<_, trash::TrashError>(items.collect::<Vec<_>>())
        });
        cx.spawn_in(window, async move |this, cx| {
            let restored = restore.await;
            let _ = this.update_in(cx, |view, window, cx| match restored {
                Ok(items) => {
                    let here: Vec<Item> = items
                        .into_iter()
                        .filter(|item| {
                            view.folder.is_none() || item.path.parent() == view.folder.as_deref()
                        })
                        .collect();
                    let first = here.first().map(|item| item.path.clone());
                    for item in here {
                        view.gallery.insert(item);
                    }
                    if let Some(first) = first {
                        view.gallery.show(&first);
                        view.image_changed(cx);
                    }
                }
                Err(error) => {
                    log::warn!("the trash gave nothing back: {error}");
                    let text = t!("trash.restore_failed", error = error.to_string());
                    window.push_notification(Notification::error(text.into_owned()), cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn ask_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self.targets();
        let [item] = targets.as_slice() else {
            return;
        };
        if self.saving.contains(&item.path) || window.has_active_dialog(cx) {
            return;
        }
        let path = item.path.clone();
        let part = |part: Option<&std::ffi::OsStr>| {
            part.map(|part| part.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let (stem, extension) = (part(path.file_stem()), part(path.extension()));
        let input = cx.new(|cx| InputState::new(window, cx).default_value(stem));
        let typed = cx.subscribe_in(&input, window, |view, _, event, _, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(rename) = &mut view.rename
            {
                rename.error = None;
                cx.notify();
            }
        });
        self.rename = Some(Rename {
            path,
            input: input.clone(),
            extension,
            error: None,
            _typed: typed,
        });
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, window, _| {
            let (content, enter) = (view.clone(), view.clone());
            // It closes when the name has changed, not before.
            let dialog = dialog.on_ok(move |_, window, cx| {
                enter.update(cx, |view, cx| view.rename_asked(window, cx));
                false
            });
            framed_dialog(
                dialog,
                MODAL_WIDTH_DEFAULT,
                None,
                ModalPlacement::DEFAULT,
                window,
                move |_, cx| content.update(cx, |view, cx| view.render_rename(cx)),
            )
        });
        window.defer(cx, move |window, cx| {
            input.update(cx, |input, cx| input.focus(window, cx));
        });
    }

    fn render_rename(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let Some(rename) = &self.rename else {
            return div().into_any_element();
        };
        v_flex()
            .child(modal_header_with_icon(
                IconName::Pencil,
                palette.fg_muted,
                t!("rename.title"),
                cx,
            ))
            .child(
                modal_body().child(
                    h_flex()
                        .items_start()
                        .gap(px(8.0))
                        .child(div().flex_1().min_w_0().child(text_field_with_error(
                            &rename.input,
                            rename.error.clone(),
                            cx,
                        )))
                        .when(!rename.extension.is_empty(), |row| {
                            row.child(
                                h_flex()
                                    .h(px(CONTROL_HEIGHT))
                                    .text_color(palette.fg_muted)
                                    .child(format!(".{}", rename.extension)),
                            )
                        }),
                ),
            )
            .child(
                modal_footer(cx)
                    .child(
                        SecondaryButton::new("rename-cancel", t!("edit.cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        PrimaryButton::new("rename-ok", t!("rename.confirm")).on_click(
                            cx.listener(|this, _, window, cx| this.rename_asked(window, cx)),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn rename_asked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = &self.rename else {
            return;
        };
        let typed = rename.input.read(cx).value().trim().to_string();
        let name = match (typed.is_empty(), rename.extension.as_str()) {
            (true, _) => String::new(),
            (false, "") => typed,
            (false, extension) => format!("{typed}.{extension}"),
        };
        self.rename_to(rename.path.clone(), name, true, window, cx);
    }

    /// Changes a name. `asked` is whether the dialog is open, and shows what goes wrong.
    fn rename_to(
        &mut self,
        path: PathBuf,
        name: String,
        asked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rename = cx.background_spawn({
            let path = path.clone();
            async move {
                let new = folder::rename(&path, &name)?;
                folder::item(&new)
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let renamed = rename.await;
            let _ = this.update_in(cx, |view, window, cx| match renamed {
                Ok(item) => {
                    if asked {
                        window.close_dialog(cx);
                        view.rename = None;
                    }
                    view.renamed(&path, item, asked, cx);
                }
                Err(error) => {
                    let text = match error.kind() {
                        std::io::ErrorKind::AlreadyExists => t!("rename.exists").into_owned(),
                        std::io::ErrorKind::InvalidInput => t!("rename.invalid").into_owned(),
                        _ => t!("rename.failed", error = error.to_string()).into_owned(),
                    };
                    match (asked, &mut view.rename) {
                        (true, Some(rename)) => rename.error = Some(text),
                        _ => window.push_notification(Notification::error(text), cx),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn renamed(&mut self, old: &Path, item: Item, remember: bool, cx: &mut Context<Self>) {
        if item.path == old {
            return;
        }
        if let Some(edit) = self.edits.remove(old) {
            self.edits.insert(item.path.clone(), edit);
        }
        for undone in &mut self.undo {
            if let Undone::Edit(path, _) = undone
                && path == old
            {
                *path = item.path.clone();
            }
        }
        if remember {
            self.undo.push(Undone::Rename {
                from: old.to_path_buf(),
                to: item.path.clone(),
            });
        }
        let selected = self.gallery.is_selected(old);
        let shown = self
            .gallery
            .current()
            .is_some_and(|current| current.path == old);
        let new = item.path.clone();
        self.gallery.insert(item);
        if shown {
            self.gallery.show(&new);
        }
        self.gallery.remove(&[old.to_path_buf()]);
        if selected && let Some(index) = self.gallery.find(&new) {
            self.gallery.select_only(index);
        }
        self.film_follows();
        self.reveal_current();
        self.read_pictures(cx);
        self.read_info(cx);
        cx.notify();
    }
}
