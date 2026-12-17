//! Keep the system's window controls, input handling and accessibility tree.
use tauri::{Context, Manager, Wry};

// Request a specific client area for the manual screen reader walkthrough.
// The OS can still constrain a decorated window on a smaller desktop.
#[cfg(all(feature = "synthetic", not(feature = "smoke")))]
fn preview_size(value: &str) -> Option<(f64, f64)> {
    match value {
        "1440x940" => Some((1440., 940.)),
        "1280x800" => Some((1280., 800.)),
        "1024x720" => Some((1024., 720.)),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
pub fn set_application_name() {
    // When launched by Cargo, macOS has no application bundle to name the menu.
    use objc2_foundation::{NSProcessInfo, NSString};
    NSProcessInfo::processInfo().setProcessName(&NSString::from_str("Routesmith"));
}

pub fn configure(context: &mut Context<Wry>) {
    for window in &mut context.config_mut().app.windows {
        if window.label != "main" {
            continue;
        }
        #[cfg(all(feature = "synthetic", not(feature = "smoke")))]
        if let Ok(preset) = std::env::var("ROUTESMITH_READER_SIZE")
            && let Some(size) = preview_size(&preset)
        {
            (window.width, window.height) = size;
        }
        #[cfg(target_os = "macos")]
        {
            window.title_bar_style = tauri::TitleBarStyle::Overlay;
            window.hidden_title = true;
        }
        // Install the native title bar before the first visible frame.
        #[cfg(not(target_os = "macos"))]
        {
            window.visible = false;
        }
    }
}

#[cfg(all(test, feature = "synthetic", not(feature = "smoke")))]
#[test]
fn only_walkthrough_sizes_can_override_the_offline_window() {
    assert_eq!(preview_size("1440x940"), Some((1440., 940.)));
    assert_eq!(preview_size("1280x800"), Some((1280., 800.)));
    assert_eq!(preview_size("1024x720"), Some((1024., 720.)));
    for unsupported in ["", "800x600", "1024x720px", "0x0"] {
        assert_eq!(preview_size(unsupported), None);
    }
}

pub fn install(app: &tauri::App) -> tauri::Result<()> {
    let window = app
        .get_webview_window("main")
        .ok_or(tauri::Error::WindowNotFound)?;
    #[cfg(target_os = "linux")]
    {
        use gtk::{glib::subclass::SignalId, prelude::*};
        let native = window.gtk_window()?;
        if window.is_decorated()? {
            header(&native);
        }
        // ATK added announcement in 2.46. Leave the web live region active
        // when unavailable. Only the signal ID may leave the GTK thread.
        if let Some(target) = native.accessible()
            && let Some(id) = SignalId::lookup("announcement", target.type_())
        {
            app.manage(CountAnnouncement(id));
        }
    }
    #[cfg(target_os = "windows")]
    tint(&window.as_ref().window());
    window.show()
}

#[cfg(target_os = "linux")]
struct CountAnnouncement(gtk::glib::subclass::SignalId);

#[cfg(target_os = "linux")]
pub fn native_counts(window: &tauri::Window) -> bool {
    window.try_state::<CountAnnouncement>().is_some()
}

#[cfg(any(target_os = "linux", test))]
fn count_message(matching: u32, selected: u32) -> Result<String, &'static str> {
    if selected > matching {
        return Err("Invalid library counts.");
    }
    let noun = if matching == 1 { "route" } else { "routes" };
    Ok(format!("{matching} matching {noun} · {selected} selected"))
}

#[cfg(target_os = "linux")]
pub fn announce_counts(window: &tauri::Window, matching: u32, selected: u32) -> Result<(), String> {
    use gtk::prelude::*;
    let message = count_message(matching, selected)?;
    let signal = window
        .try_state::<CountAnnouncement>()
        .ok_or("Native announcements are unavailable.")?
        .inner()
        .0;
    let main = window.clone();
    window
        .run_on_main_thread(move || {
            if let Ok(native) = main.gtk_window()
                && native.has_toplevel_focus()
                && let Some(target) = native.accessible()
            {
                target.emit::<()>(signal, &[&message]);
            }
        })
        .map_err(|_| "Unable to announce library counts.".into())
}

#[test]
fn library_count_messages_are_limited_to_valid_totals() {
    assert_eq!(
        count_message(0, 0).unwrap(),
        "0 matching routes · 0 selected"
    );
    assert_eq!(
        count_message(1, 0).unwrap(),
        "1 matching route · 0 selected"
    );
    assert_eq!(
        count_message(9, 1).unwrap(),
        "9 matching routes · 1 selected"
    );
    assert!(count_message(1, 2).is_err());
}

#[cfg(target_os = "windows")]
pub fn tint(window: &tauri::Window) {
    use windows_sys::Win32::{
        Graphics::Dwm::{
            DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR, DwmSetWindowAttribute,
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW},
        },
    };
    let Ok(handle) = window.hwnd() else { return };
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: SPI writes a HIGHCONTRASTW of the supplied size. DWM copies
    // each COLORREF synchronously while the window and value are alive.
    unsafe {
        let custom = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            (&raw mut contrast).cast(),
            0,
        ) != 0
            && contrast.dwFlags & HCF_HIGHCONTRASTON == 0;
        // Windows COLORREF uses 0x00BBGGRR. On older DWM versions these
        // attributes are ignored and the system keeps its own colors.
        for (attr, color) in [
            (DWMWA_CAPTION_COLOR, 0x002e3504_u32),
            (DWMWA_TEXT_COLOR, 0x00f7fcfc_u32),
        ] {
            let value = if custom { color } else { DWMWA_COLOR_DEFAULT };
            DwmSetWindowAttribute(
                handle.0,
                attr as u32,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(target_os = "linux")]
fn header(window: &gtk::ApplicationWindow) {
    use gtk::prelude::*;
    let bar = gtk::HeaderBar::new();
    bar.set_title(Some("Routesmith"));
    bar.set_has_subtitle(false);
    // GTK follows the desktop's button order, theme and double-click action.
    bar.set_show_close_button(true);
    bar.style_context().add_class("routesmith");
    let provider = gtk::CssProvider::new();
    let css = b"
        headerbar.routesmith { background: #04352e; color: #fcfcf7; border-bottom: none; box-shadow: none; }
        headerbar.routesmith label, headerbar.routesmith button.titlebutton { color: #fcfcf7; text-shadow: none; }
        headerbar.routesmith button.titlebutton { background: transparent; border-color: transparent; box-shadow: none; }
        headerbar.routesmith button.titlebutton:hover { background: #1b594e; }
        headerbar.routesmith button.titlebutton.close:hover { background: #ae2936; }
    ";
    let high_contrast = |theme: &str| theme.to_ascii_lowercase().contains("highcontrast");
    if provider.load_from_data(css).is_ok()
        && !std::env::var("GTK_THEME").is_ok_and(|name| high_contrast(&name))
    {
        let screen = GtkWindowExt::screen(window);
        if let (Some(screen), Some(settings)) = (screen, window.settings()) {
            let update = move |settings: &gtk::Settings| {
                gtk::StyleContext::remove_provider_for_screen(&screen, &provider);
                if !settings.gtk_theme_name().is_some_and(|s| high_contrast(&s)) {
                    gtk::StyleContext::add_provider_for_screen(
                        &screen,
                        &provider,
                        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                    );
                }
            };
            update(&settings);
            settings.connect_gtk_theme_name_notify(update);
        }
    }
    window.set_titlebar(Some(&bar));
    bar.show_all();
}
