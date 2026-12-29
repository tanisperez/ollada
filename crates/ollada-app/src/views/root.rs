//! `AppView`: the state of the window and its frame. The other modules of `views` add its parts.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use ollada_core::{Edit, Gallery, Handle, Ratio, Rect, Turn, Zoom};
use ollada_image::{Folder, Info};
use telaio_app::update::Updater;
use telaio_app::window::WindowCorners as _;
use telaio_ui::components::{SliderState, WorkspaceSwitcherState};

use crate::actions::*;
use crate::state::crumbs::name_of;
use crate::state::launch::Target;
use crate::state::recents::{self, Recents};
use crate::state::settings::Settings;
use crate::state::wheel::Reader;
use crate::theme::PaletteExt;

use super::browse::{Held, Move};
use super::edit_panel::Fields;
use super::files::{Rename, Toast};
use super::full_screen::FullScreen;
use super::pictures::Pictures;
use super::settings::{Category, SettingsPage};
use super::thumbnails::Thumbnails;

/// What the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Image,
    Grid,
}

/// The panel at the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Panel {
    Info,
    Edit,
}

/// The tool open in the edit panel. `whole` is the size of the image it works on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Tool {
    Crop {
        ratio: Ratio,
        frame: Rect,
        whole: (u32, u32),
    },
    Resize {
        size: (u32, u32),
        whole: (u32, u32),
        /// Whether the proportions hold.
        locked: bool,
    },
}

/// What the pointer has taken.
#[derive(Debug, Clone, Copy)]
pub(super) enum Drag {
    /// The image, from the last place of the pointer.
    Pan(Point<Pixels>),
    Map,
    Crop {
        handle: Handle,
        from: Point<Pixels>,
        /// The frame when it was taken.
        frame: Rect,
    },
}

/// Something that can be undone.
#[derive(Debug, Clone)]
pub(super) enum Undone {
    /// An image and the changes it had before.
    Edit(PathBuf, Edit),
    Trash(Vec<PathBuf>),
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
}

/// The window.
pub struct AppView {
    pub settings: Settings,
    pub(super) home: Option<PathBuf>,
    pub(super) focus: FocusHandle,
    pub(super) mode: Mode,

    /// The folder on screen. `None` when only some images were opened.
    pub(super) folder: Option<PathBuf>,
    pub(super) folders: Vec<Folder>,
    pub(super) gallery: Gallery,
    /// Whether the folder is being read for the first time.
    pub(super) listing: bool,
    /// Why the folder cannot be read.
    pub(super) failure: Option<String>,
    pub(super) opening: Option<Task<()>>,
    pub(super) recents: Recents,
    pub(super) switcher: Entity<WorkspaceSwitcherState>,

    pub(super) zoom: Zoom,
    /// The point of the image in the middle of the window, from 0 to 1.
    pub(super) center: (f32, f32),
    /// The size of the image area in device pixels, as it was drawn last.
    pub(super) stage: Rc<Cell<(f32, f32)>>,
    pub(super) stage_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(super) map_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(super) wheel: Reader,
    pub(super) drag: Option<Drag>,
    pub(super) pictures: Pictures,
    pub(super) slow_task: Option<Task<()>>,
    pub(super) thumbnails: Thumbnails,

    pub(super) panel: Option<Panel>,
    pub(super) panel_scroll: ScrollHandle,
    /// The details of an image, with the file as it was when they were read.
    pub(super) info: Option<(PathBuf, Option<SystemTime>, Info)>,
    pub(super) info_task: Option<Task<()>>,

    /// The changes that are not saved, by file. An image without changes is not here.
    pub(super) edits: HashMap<PathBuf, Edit>,
    /// The files being written.
    pub(super) saving: HashSet<PathBuf>,
    pub(super) tool: Option<Tool>,
    pub(super) crop_hover: Option<Handle>,
    pub(super) fields: Fields,
    pub(super) undo: Vec<Undone>,
    pub(super) toast: Option<Toast>,
    pub(super) rename: Option<Rename>,

    pub(super) full: Option<FullScreen>,
    pub(super) was_full: bool,
    pub(super) slideshow: Option<Task<()>>,

    pub(super) film_scroll: ScrollHandle,
    pub(super) grid_scroll: ScrollHandle,
    /// The widths the strip and the grid were drawn with last. Zero when they are not on screen.
    pub(super) film_width: Rc<Cell<f32>>,
    pub(super) grid_width: Rc<Cell<f32>>,
    /// The image that stays under the pointer while the wheel changes the size of the grid.
    pub(super) grid_held: Option<Held>,
    /// Saves that size once the wheel stops.
    pub(super) grid_saving: Option<Task<()>>,
    pub(super) zoom_slider: Entity<SliderState>,
    pub(super) grid_slider: Entity<SliderState>,
    pub(super) settings_page: SettingsPage,
    pub(super) updater: Entity<Updater>,
    title: String,
    _window: [Subscription; 2],
}

impl AppView {
    /// `hook` is the part of the app to start in, for development.
    pub fn new(
        settings: Settings,
        target: Option<Target>,
        hook: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // Another application may have changed the folder.
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.refresh(cx);
            }
        });
        let bounds =
            cx.observe_window_bounds(window, |this, window, cx| this.window_changed(window, cx));
        let switcher = cx.new(|cx| WorkspaceSwitcherState::new(window, cx));
        cx.subscribe_in(&switcher, window, |view, _, event, _, cx| {
            view.switcher_event(event, cx)
        })
        .detach();
        let mut view = Self {
            home: dirs::home_dir(),
            focus,
            mode: Mode::Image,
            folder: None,
            folders: Vec::new(),
            gallery: Gallery::new(Vec::new(), settings.sort),
            listing: false,
            failure: None,
            opening: None,
            recents: recents::load(),
            switcher,
            zoom: Zoom::Fit,
            center: (0.5, 0.5),
            stage: Rc::default(),
            stage_bounds: Rc::default(),
            map_bounds: Rc::default(),
            wheel: Reader::default(),
            drag: None,
            pictures: Pictures::default(),
            slow_task: None,
            thumbnails: Thumbnails::default(),
            panel: None,
            panel_scroll: ScrollHandle::new(),
            info: None,
            info_task: None,
            edits: HashMap::new(),
            saving: HashSet::new(),
            tool: None,
            crop_hover: None,
            fields: Fields::new(window, cx),
            undo: Vec::new(),
            toast: None,
            rename: None,
            full: None,
            was_full: false,
            slideshow: None,
            film_scroll: ScrollHandle::new(),
            grid_scroll: ScrollHandle::new(),
            film_width: Rc::default(),
            grid_width: Rc::default(),
            grid_held: None,
            grid_saving: None,
            zoom_slider: Self::new_zoom_slider(window, cx),
            grid_slider: Self::new_grid_slider(settings.grid_size, window, cx),
            settings_page: SettingsPage::default(),
            updater: Self::new_updater(settings.check_updates, cx),
            title: String::new(),
            _window: [activation, bounds],
            settings,
        };
        if let Some(target) = target {
            view.open_target(target, cx);
        }
        if let Some(hook) = hook {
            view.start_in(&hook, window, cx);
        }
        view
    }

    /// Opens a part of the app at startup, asked by `OLLADA_OPEN`.
    fn start_in(&mut self, part: &str, window: &mut Window, cx: &mut Context<Self>) {
        match part {
            "info" => self.panel = Some(Panel::Info),
            "edit" => self.panel = Some(Panel::Edit),
            "grid" => self.mode = Mode::Grid,
            part => {
                let Some(category) = Category::parse(part) else {
                    log::warn!("OLLADA_OPEN={part} is not a part of the app");
                    return;
                };
                self.settings_page.category = category;
                // The window needs its root first.
                cx.on_next_frame(window, |view, window, cx| view.open_settings(window, cx));
            }
        }
    }

    pub(super) fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        self.close_tool(cx);
        self.mode = mode;
        match mode {
            Mode::Image => self.film_width.set(0.0),
            Mode::Grid => {
                self.grid_width.set(0.0);
                self.panel = self.panel.filter(|panel| *panel == Panel::Info);
                // The grid opens with the image that was on screen chosen.
                if !self.gallery.is_empty() {
                    self.gallery.select_only(self.gallery.index());
                }
            }
        }
        self.read_pictures(cx);
        cx.notify();
    }

    fn toggle_mode(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Image if self.full.is_none() => self.set_mode(Mode::Grid, cx),
            Mode::Image => {}
            Mode::Grid if self.gallery.is_empty() => {}
            Mode::Grid => self.open_from_grid(self.gallery.index(), cx),
        }
    }

    pub(super) fn toggle_film(&mut self, cx: &mut Context<Self>) {
        match &mut self.full {
            Some(full) => full.film = !full.film,
            None => {
                self.settings.show_film = !self.settings.show_film;
                self.save_settings(cx);
            }
        }
        self.film_width.set(0.0);
        cx.notify();
    }

    pub(super) fn toggle_info(&mut self, cx: &mut Context<Self>) {
        match &mut self.full {
            Some(full) => {
                full.info = !full.info;
                cx.notify();
            }
            None => self.toggle_panel(Panel::Info, cx),
        }
    }

    /// Writes the settings in the background.
    pub(super) fn save_settings(&self, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
        cx.background_spawn(async move { crate::state::settings::save_settings(&settings) })
            .detach();
    }

    /// Escape: it leaves the last thing that was opened.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tool.is_some() {
            self.close_tool(cx);
        } else if self.full.is_some() {
            self.leave_full_screen(window, cx);
        } else if self.mode == Mode::Grid {
            self.gallery.clear_selection();
            cx.notify();
        }
    }

    fn go_to_end(&mut self, last: bool, cx: &mut Context<Self>) {
        let index = match last {
            true => self.gallery.len().saturating_sub(1),
            false => 0,
        };
        match self.mode {
            _ if self.gallery.is_empty() => {}
            Mode::Grid => self.select_in_grid(index, false, cx),
            Mode::Image if index != self.gallery.index() => self.show(index, cx),
            Mode::Image => {}
        }
    }

    fn update_title(&mut self, window: &mut Window) {
        let name = match (self.mode, self.gallery.current(), &self.folder) {
            (Mode::Image, Some(item), _) => Some(item.name.clone()),
            (Mode::Grid, _, Some(folder)) => Some(name_of(folder)),
            _ => None,
        };
        let app = ollada_cli::IDENTITY.name;
        let title = name.map_or_else(|| app.to_string(), |name| format!("{name} - {app}"));
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
    }

    /// The image or the grid, which have the focus and their keys.
    fn render_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let content = match (self.full.is_some(), self.mode) {
            (true, _) => self.render_full_screen(window, cx),
            (false, Mode::Grid) => v_flex()
                .relative()
                .flex_1()
                .min_h_0()
                .child(self.render_grid(window, cx))
                .children(self.render_toast(cx))
                .into_any_element(),
            (false, Mode::Image) => {
                let stage = self.render_stage(false, window, cx);
                let film = self.settings.show_film && self.gallery.len() > 1;
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(stage)
                    .when(film, |column| column.child(self.render_film(cx)))
                    .into_any_element()
            }
        };
        let context = match self.mode {
            Mode::Image => IMAGE,
            Mode::Grid => GRID,
        };
        v_flex()
            .id("viewer")
            .key_context(context)
            .track_focus(&self.focus)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .on_action(cx.listener(|this, _: &ToggleMode, window, cx| {
                match this.tool {
                    // Enter accepts what is being done.
                    Some(_) => this.apply_tool(window, cx),
                    None => this.toggle_mode(cx),
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleFilm, _, cx| this.toggle_film(cx)))
            .on_action(cx.listener(|this, _: &ToggleInfo, _, cx| this.toggle_info(cx)))
            .on_action(cx.listener(|this, _: &ToggleEdit, _, cx| {
                if this.full.is_none() {
                    this.toggle_panel(Panel::Edit, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &PreviousImage, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &NextImage, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &FirstImage, _, cx| this.go_to_end(false, cx)))
            .on_action(cx.listener(|this, _: &LastImage, _, cx| this.go_to_end(true, cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom_step(true, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom_step(false, cx)))
            .on_action(cx.listener(|this, _: &ZoomFit, _, cx| this.set_zoom(Zoom::Fit, cx)))
            .on_action(cx.listener(|this, _: &ZoomActual, _, cx| this.zoom_to(1.0, None, cx)))
            .on_action(cx.listener(|this, _: &ZoomWidth, _, cx| this.set_zoom(Zoom::Width, cx)))
            .on_action(cx.listener(|this, _: &ZoomFill, _, cx| this.set_zoom(Zoom::Fill, cx)))
            .on_action(cx.listener(|this, _: &RotateRight, _, cx| this.turn(Turn::RIGHT, cx)))
            .on_action(cx.listener(|this, _: &RotateLeft, _, cx| this.turn(Turn::LEFT, cx)))
            .on_action(cx.listener(|this, _: &FlipAcross, _, cx| this.turn(Turn::FLIP_ACROSS, cx)))
            .on_action(cx.listener(|this, _: &FlipDown, _, cx| this.turn(Turn::FLIP_DOWN, cx)))
            .on_action(cx.listener(|this, _: &GoUp, _, cx| this.go_up(cx)))
            .on_action(
                cx.listener(|this, _: &MoveLeft, _, cx| this.move_in_grid(Move::By(-1), false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveRight, _, cx| this.move_in_grid(Move::By(1), false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveUp, _, cx| this.move_in_grid(Move::Rows(-1), false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveDown, _, cx| {
                    this.move_in_grid(Move::Rows(1), false, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ExtendLeft, _, cx| {
                    this.move_in_grid(Move::By(-1), true, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ExtendRight, _, cx| {
                    this.move_in_grid(Move::By(1), true, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ExtendUp, _, cx| {
                    this.move_in_grid(Move::Rows(-1), true, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ExtendDown, _, cx| {
                    this.move_in_grid(Move::Rows(1), true, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                this.gallery.select_all();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.dismiss(window, cx)))
            .child(content)
            .into_any_element()
    }

    /// Follows the pointer everywhere while it has something taken.
    fn render_drag(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.drag?;
        let (moved, dropped) = (cx.weak_entity(), cx.weak_entity());
        Some(
            canvas(
                |_, _, _| {},
                move |_, (), window, _| {
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let _ = moved.update(cx, |view, cx| {
                            // The button was let go outside the window.
                            match event.pressed_button {
                                Some(MouseButton::Left) => view.drag_to(event.position, window, cx),
                                _ => {
                                    view.drag = None;
                                    cx.notify();
                                }
                            }
                        });
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let _ = dropped.update(cx, |view, cx| {
                                view.drag = None;
                                cx.notify();
                            });
                        }
                    });
                },
            )
            .absolute()
            .size_0(),
        )
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        log::trace!("render AppView");
        self.thumbnails.next_frame();
        self.update_title(window);
        let palette = cx.palette();
        let full = self.full.is_some();
        let viewer = self.render_viewer(window, cx);
        let panel = match self.panel {
            _ if full => None,
            Some(Panel::Info) if !self.gallery.is_empty() => Some(self.render_info_panel(cx)),
            Some(Panel::Edit) if self.mode == Mode::Image && !self.gallery.is_empty() => {
                Some(self.render_edit_panel(cx))
            }
            _ => None,
        };
        let main = h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .child(viewer)
            .children(panel);
        v_flex()
            .id("app")
            .key_context("App")
            .relative()
            .size_full()
            .bg(palette.bg)
            .when(!full, |app| app.window_corners(window, cx))
            .text_color(palette.fg)
            .on_action(cx.listener(|this, _: &OpenImage, _, cx| this.ask_to_open(false, cx)))
            .on_action(cx.listener(|this, _: &OpenFolder, _, cx| this.ask_to_open(true, cx)))
            .on_action(cx.listener(|this, _: &OpenSwitcher, window, cx| {
                this.switcher
                    .update(cx, |switcher, cx| switcher.toggle(window, cx));
            }))
            .on_action(
                cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &OpenShortcuts, window, cx| this.open_shortcuts(window, cx)),
            )
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.refresh(cx)))
            .on_action(cx.listener(|this, _: &ToggleFullScreen, window, cx| {
                this.toggle_full_screen(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleSlideshow, window, cx| {
                this.toggle_slideshow(window, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyImage, window, cx| this.copy(window, cx)))
            .on_action(cx.listener(|this, _: &CopyPath, window, cx| this.copy_paths(window, cx)))
            .on_action(cx.listener(|this, _: &ShowInFolder, _, cx| this.show_in_folder(cx)))
            .on_action(cx.listener(|this, _: &RenameImage, window, cx| this.ask_name(window, cx)))
            .on_action(cx.listener(|this, _: &TrashImages, window, cx| this.trash(window, cx)))
            .on_action(cx.listener(|this, _: &Undo, window, cx| this.undo_last(window, cx)))
            .on_action(cx.listener(|this, _: &SaveImage, window, cx| this.save(window, cx)))
            .on_action(cx.listener(|this, _: &SaveImageAs, window, cx| this.save_as(window, cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.open_paths(paths.paths().to_vec(), cx)
            }))
            .when(!full, |app| {
                app.child(self.render_title_bar(window, cx))
                    .children(self.render_notice(cx))
            })
            .child(main)
            .when(!full, |app| app.child(self.render_status_bar(window, cx)))
            .children(self.render_drag(cx))
    }
}
