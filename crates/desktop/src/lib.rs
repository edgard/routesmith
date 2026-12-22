//! Shared native presentation. The build selects exactly one startup path.
mod controller;
mod geo;
mod library;
mod model;
mod theme;
mod tiles;
#[cfg(feature = "window-check")]
mod window_check;

use controller::Controller;
use gpui_kit::{
    App, AppContext, Bounds, Entity, Global, KeyBinding, Menu, MenuItem, QuitMode, TitlebarOptions,
    WindowBounds, WindowDecorations, WindowOptions, px, size,
};
use library::Library;

const PREVIEW: bool = cfg!(any(feature = "preview", test));
const NAME: &str = if PREVIEW {
    "Routesmith Native Preview"
} else {
    "Routesmith"
};
const APP_ID: &str = if PREVIEW {
    "org.routesmith.desktop.gpui-preview"
} else {
    "org.routesmith.desktop"
};

// A unified preview and release dependency graph cannot link the connected binary.
#[cfg(any(feature = "preview", test))]
pub use launch::run as run_preview;
#[cfg(all(feature = "connected", not(any(feature = "preview", test))))]
pub use launch::run as run_connected;
gpui_kit::actions!(preview, [Quit, Search, NormalText, LargeText]);

// The session outlives every view that observes it, including an open drawer.
struct Session(Entity<Controller>);
impl Global for Session {}

fn init(cx: &mut App) {
    gpui_kit::init(cx);
    theme::install(cx);
    let (quit, close, normal, large) = if cfg!(target_os = "macos") {
        ("cmd-q", "cmd-w", "cmd-0", "cmd-=")
    } else {
        ("ctrl-q", "ctrl-w", "ctrl-0", "ctrl-=")
    };
    cx.on_action(|_: &NormalText, cx| theme::set_text_scale(1., cx));
    cx.on_action(|_: &LargeText, cx| theme::set_text_scale(1.5, cx));
    cx.bind_keys([
        KeyBinding::new(normal, NormalText, None),
        KeyBinding::new(large, LargeText, None),
        KeyBinding::new("/", Search, Some("Library")),
        KeyBinding::new(quit, Quit, None),
        KeyBinding::new(close, Quit, None),
    ]);
}

#[cfg(all(
    target_os = "macos",
    feature = "connected",
    not(any(feature = "preview", test))
))]
mod instance;

mod launch {
    use super::*;
    pub fn run() {
        if std::env::args_os()
            .nth(1)
            .is_some_and(|arg| arg == "--licenses")
        {
            println!(
                "{}\n{}\n{}",
                include_str!("../../../LICENSE"),
                include_str!("../assets/OFL.txt"),
                include_str!("../assets/LICENSE-LUCIDE")
            );
            return;
        }
        #[cfg(all(
            target_os = "macos",
            feature = "connected",
            not(any(feature = "preview", test))
        ))]
        let reopen = match instance::claim() {
            Ok(Some(reopen)) => reopen,
            Ok(None) => return,
            Err(error) => {
                eprintln!("Cannot open the Routesmith window: {error}");
                std::process::exit(1);
            }
        };
        let app = gpui_kit::application();
        #[cfg(all(
            target_os = "macos",
            feature = "connected",
            not(any(feature = "preview", test))
        ))]
        app.on_reopen(instance::raise);
        app.with_assets(gpui_kit::assets::AllAssets)
            .with_quit_mode(QuitMode::LastWindowClosed)
            .run(move |cx| {
                cx.set_app_identity(APP_ID, NAME);
                init(cx);
                #[cfg(feature = "window-check")]
                if std::env::var_os("ROUTESMITH_BENCH_VIEW").is_none() {
                    cx.set_reduce_motion(true);
                }
                cx.on_action(|_: &Quit, cx| cx.quit());
                cx.set_menus([
                    Menu::new(NAME).items([MenuItem::action(
                        if PREVIEW {
                            "Quit Routesmith Native Preview"
                        } else {
                            "Quit Routesmith"
                        },
                        Quit,
                    )]),
                    Menu::new("View").items([
                        MenuItem::action("Text Size 100%", NormalText),
                        MenuItem::action("Text Size 150%", LargeText),
                    ]),
                ]);
                let options = WindowOptions {
                    app_id: Some(APP_ID.into()),
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(1440.), px(940.)),
                        cx,
                    ))),
                    window_min_size: Some(size(px(860.), px(560.))),
                    window_decorations: Some(WindowDecorations::Server),
                    titlebar: Some(TitlebarOptions {
                        title: Some(NAME.into()),
                        appears_transparent: cfg!(target_os = "macos"),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let controller = cx.new(Controller::new);
                cx.set_global(Session(controller));
                let opening = gpui_kit::open_window(options, cx, |window, cx| {
                    let controller = cx.global::<Session>().0.clone();
                    cx.new(|cx| {
                        #[cfg(all(target_os = "macos", not(feature = "window-check")))]
                        {
                            theme::mac_display_preferences(cx);
                            cx.observe_window_activation(window, |_, window, cx| {
                                if window.is_window_active() {
                                    theme::mac_display_preferences(cx);
                                }
                            })
                            .detach();
                        }
                        Library::new(controller, window, cx)
                    })
                });
                cx.spawn(async move |cx| {
                    let (_handle, _view) = opening.await.expect("open the Routesmith window");
                    cx.update(|cx| cx.activate(true));
                    #[cfg(all(
                        target_os = "macos",
                        feature = "connected",
                        not(any(feature = "preview", test))
                    ))]
                    while reopen.recv().await.is_ok() {
                        cx.update(instance::raise);
                    }
                    #[cfg(feature = "window-check")]
                    window_check::verify(_handle, _view, cx).await;
                })
                .detach();
            });
    }
}

#[cfg(test)]
mod tests;
