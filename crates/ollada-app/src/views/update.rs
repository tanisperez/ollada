//! The updater's glue: telaio-app's `Updater` runs the checks, the downloads and the
//! installation, and Ollada shows its button in the title bar.

use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_app::update::Updater;
use telaio_ui::components::NoticeButton;

use crate::state::update::SETUP;

use super::root::AppView;

impl AppView {
    /// The updater of this window, which repaints when it changes.
    pub(super) fn new_updater(check_updates: bool, cx: &mut Context<Self>) -> Entity<Updater> {
        let updater = cx.new(|cx| Updater::new(&SETUP, check_updates, cx));
        cx.observe(&updater, |_, _, cx| cx.notify()).detach();
        updater
    }

    /// Checks now, whatever the setting says, and reports it in a notification.
    pub(super) fn check_for_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.updater
            .update(cx, |updater, cx| updater.check_manually(window, cx));
    }

    /// The pending update, `None` while none was found. With changes that are not saved, the restart
    /// asks first.
    pub(super) fn render_update_button(&self, cx: &App) -> Option<NoticeButton> {
        let unsaved = !self.edits.is_empty() || !self.saving.is_empty();
        telaio_app::update::title_bar_button(&self.updater, unsaved, None, cx)
    }
}
