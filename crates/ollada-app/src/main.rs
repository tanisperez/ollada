//! Ollada, the image viewer. The entry point: the command line, the settings, the log, the
//! language, the theme and the window.

// On Windows `ollada.exe` is a console subsystem binary, as ted and Hórreo: shells wait for
// `ollada --help` and read its exit code. `detach_from_console` frees the terminal when the window
// opens, and the manifest merged at release keeps Windows 11 from opening a console.

mod actions;
mod state;
mod theme;
mod views;

rust_i18n::i18n!("locales", fallback = "en");

use std::path::Path;
use std::process::ExitCode;

use gpui_kit::component::Root;
use gpui_kit::*;
use ollada_cli::IDENTITY;
use telaio_app::window::{SavedSize, SizeTracker};
use telaio_app::{logging, window};

use state::settings::{LogLevel, ThemeChoice};
use views::AppView;

/// The smallest window, in logical pixels: the title bar and the zoom controls fit.
const MIN_WINDOW_SIZE: (f32, f32) = (640.0, 420.0);

/// Starts the app in one of its parts, for development: see `AGENTS.md`.
const OPEN_HOOK: &str = "OLLADA_OPEN";

fn main() -> ExitCode {
    let start = std::time::Instant::now();
    // Before any photo is read: without it Linux keeps the memory of the ones already closed (#15).
    telaio_app::memory::give_back_large_blocks();
    let arguments = match ollada_cli::start(std::env::args_os().skip(1)) {
        Ok(arguments) => arguments,
        Err(code) => return code,
    };
    // On Windows a detached copy of this process opens the window and this one exits.
    if telaio_app::cli::detach_from_console() == telaio_app::cli::GuiLaunch::Relaunched {
        return ExitCode::SUCCESS;
    }

    let settings = state::settings::load_settings();
    start_log(settings.log_level);
    // Before the window opens, so its first frame is already in the right language.
    let language = state::locale::resolve(settings.language);
    state::locale::apply(language);
    log::info!("language {}", language.code());

    let current = std::env::current_dir().unwrap_or_default();
    let target = state::launch::target(&state::launch::paths(&arguments), &current);
    let hook = std::env::var(OPEN_HOOK)
        .ok()
        .filter(|part| !part.is_empty());

    let theme_choice = settings.theme;
    window::application().run(move |cx| {
        window::init(cx, &IDENTITY);
        actions::bind_keys(cx);
        theme::install(cx, &settings);

        let sizes = window::WindowSizes {
            min: MIN_WINDOW_SIZE,
            ..window::WindowSizes::default()
        };
        let mut options = window::options(cx, &IDENTITY, sizes);
        let saved = state::window::load();
        if let Some(saved) = saved {
            options.window_bounds = Some(saved.bounds(sizes, cx));
        }
        cx.spawn(async move |cx| {
            let opened = cx.open_window(options, move |window, cx| {
                telaio_ui::ThemeChoice::from(theme_choice).apply(Some(window), cx);
                let view = cx.new(|cx| AppView::new(settings, target, hook, window, cx));
                let closing = view.downgrade();
                window.on_next_frame(move |_, _| {
                    log::debug!("first frame after {} ms", start.elapsed().as_millis());
                });
                window.on_window_should_close(cx, move |window, cx| {
                    closing
                        .update(cx, |view, cx| view.should_close(window, cx))
                        .unwrap_or(true)
                });
                remember_window_size(saved, window, cx);
                // Always listening: Settings can switch to "System" at any time.
                let weak = view.downgrade();
                window::follow_system_appearance(window, move |cx| {
                    weak.upgrade()
                        .is_some_and(|view| view.read(cx).settings.theme == ThemeChoice::System)
                });
                cx.new(|cx| Root::new(view, window, cx))
            });
            // Without its only window there is nothing left to do.
            #[allow(clippy::expect_used)]
            opened.await.expect("failed to open the main window");
        })
        .detach();
    });
    ExitCode::SUCCESS
}

/// Installs the logger and writes what a bug report needs first.
fn start_log(setting: LogLevel) {
    let variable = logging::env_var(&IDENTITY);
    let from_env = std::env::var(&variable).ok();
    let level = logging::startup_level(setting, from_env.as_deref());
    let path = logging::init(&IDENTITY, level.to_filter());
    log::info!(
        "Ollada {} starting on {} {}, log level {level:?}, log file {}",
        ollada_cli::version_label(),
        std::env::consts::OS,
        std::env::consts::ARCH,
        path.as_deref()
            .map_or_else(|| "none".into(), Path::to_string_lossy),
    );
    if let Some(value) = from_env.filter(|value| LogLevel::parse(value).is_none()) {
        log::warn!("ignoring {variable}={value:?}: not a log level");
    }
}

/// Keeps the last size in memory while it changes and saves it when the window closes.
fn remember_window_size(saved: Option<SavedSize>, window: &mut Window, cx: &mut App) {
    let size = SizeTracker::follow(saved, window, cx);
    cx.on_window_closed(move |_, _| state::window::save(&size.now()))
        .detach();
}
