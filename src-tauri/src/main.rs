#![cfg_attr(
    all(not(debug_assertions), not(feature = "smoke")),
    windows_subsystem = "windows"
)]

use routesmith_application::{Desktop, Preferences, Preview, Progress, Scope, Snapshot};
use routesmith_domain::library::Edit;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{Emitter, State, Window};

/// The only accepted input is a typed intention. Neither paths nor provider
/// request bodies cross the command boundary.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum Request {
    #[cfg(target_os = "windows")]
    SystemContrastChanged {},
    #[cfg(target_os = "linux")]
    AnnounceCounts {
        matching: u32,
        selected: u32,
    },
    Open {},
    Stamp {},
    Progress {},
    Cancel {
        token: String,
    },
    Connect {
        previous: Option<Scope>,
        email: String,
        password: String,
    },
    Disconnect {
        scope: Scope,
    },
    Refresh {
        scope: Scope,
        nonce: u32,
    },
    Analyze {
        scope: Scope,
        nonce: u32,
    },
    Auto {
        scope: Scope,
        nonce: u32,
    },
    Schedule {
        scope: Scope,
        enabled: bool,
    },
    Apply {
        scope: Scope,
        id: String,
        fields: Vec<String>,
        alternate: bool,
    },
    Remove {
        scope: Scope,
        copy: String,
        keeper: String,
    },
    Restore {
        scope: Scope,
        run: String,
        ids: Vec<String>,
        fields: Vec<String>,
        resume: bool,
    },
    Resolve {
        scope: Scope,
        run: String,
        end: bool,
    },
    Map {
        scope: Scope,
    },
    Tiles {
        scope: Scope,
        keys: Vec<[u32; 3]>,
    },
    Stop {
        account: String,
        job: String,
    },
    Edit {
        scope: Scope,
        edit: Edit,
    },
    Preferences {
        scope: Scope,
        prefs: Preferences,
    },
    Clear {
        scope: Scope,
    },
    Revoke {
        account: String,
    },
    Provider {
        scope: Scope,
        provider: String,
        change: bool,
        // A null key explicitly requests removal when changing a provider.
        // Reject an omitted field instead of interpreting it as consent.
        #[serde(deserialize_with = "Option::deserialize")]
        key: Option<String>,
    },
    Grant {
        scope: Scope,
    },
    Export {
        scope: Scope,
        ids: Vec<String>,
    },
    Backup {
        scope: Scope,
    },
    Replace {
        scope: Scope,
    },
    Confirm {
        scope: Scope,
        token: String,
        export: bool,
        nonce: Option<u32>,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
enum Reply {
    Run(Box<routesmith_application::Run>),
    Tiles(routesmith_application::maps::Background),
    Open {
        snapshot: Option<Box<Snapshot>>,
        synthetic: bool,
        #[cfg(target_os = "linux")]
        #[serde(rename = "nativeCounts")]
        native_counts: bool,
    },
    Progress(Option<Progress>),
    Preview(Preview),
    Status(bool),
    Message(String),
    Done,
}

type Backend = Result<Arc<Desktop>, String>;

#[tauri::command]
async fn request(
    window: Window,
    state: State<'_, Backend>,
    action: Request,
) -> Result<Reply, String> {
    if window.label() != "main" {
        return Err("Unknown desktop window.".into());
    }
    let app = state.inner().clone()?;
    tauri::async_runtime::spawn_blocking(move || {
        match action {
            #[cfg(target_os = "windows")]
            Request::SystemContrastChanged {} => frame::tint(&window),
            #[cfg(target_os = "linux")]
            Request::AnnounceCounts { matching, selected } => {
                frame::announce_counts(&window, matching, selected)?
            }
            Request::Open {} => {
                return Ok(Reply::Open {
                    snapshot: app.snapshot()?.map(Box::new),
                    synthetic: cfg!(feature = "synthetic"),
                    #[cfg(target_os = "linux")]
                    native_counts: frame::native_counts(&window),
                });
            }
            Request::Stamp {} => return Ok(Reply::Message(app.stamp()?)),
            Request::Progress {} => return Ok(Reply::Progress(app.progress()?)),
            Request::Cancel { token } => app.cancel(&token),
            Request::Connect {
                previous,
                email,
                password,
            } => app.connect(previous, email, password)?,
            Request::Disconnect { scope } => app.disconnect(&scope)?,
            Request::Refresh { scope, nonce } => app.refresh(&scope, |p| {
                let _ = window.emit("library-progress", (nonce, p));
            })?,
            Request::Analyze { scope, nonce } => {
                return app
                    .analyze(&scope, |p| {
                        let _ = window.emit("library-progress", (nonce, p));
                    })
                    .map(Box::new)
                    .map(Reply::Run);
            }
            Request::Auto { scope, nonce } => {
                return app
                    .auto(&scope, |p| {
                        let _ = window.emit("library-progress", (nonce, p));
                    })
                    .map(Box::new)
                    .map(Reply::Run);
            }
            Request::Schedule { scope, enabled } => app.schedule(&scope, enabled)?,
            Request::Stop { account, job } => app.stop(&account, &job)?,
            Request::Apply {
                scope,
                id,
                fields,
                alternate,
            } => {
                return app
                    .prepare_edit(scope, &id, fields, alternate)
                    .map(Reply::Preview);
            }
            Request::Remove {
                scope,
                copy,
                keeper,
            } => return app.prepare_removal(scope, copy, keeper).map(Reply::Preview),
            Request::Restore {
                scope,
                run,
                ids,
                fields,
                resume,
            } => {
                return app
                    .prepare_restore(scope, &run, ids, fields, resume)
                    .map(Reply::Preview);
            }
            Request::Resolve { scope, run, end } => {
                return app.resolve(&scope, &run, end).map(Box::new).map(Reply::Run);
            }
            Request::Tiles { scope, keys } => return app.tiles(&scope, &keys).map(Reply::Tiles),
            Request::Map { scope } => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Select offline raster map")
                    .add_filter("MBTiles", &["mbtiles"])
                    .pick_file()
                {
                    return app.select_map(&scope, &path).map(Reply::Message);
                }
            }
            Request::Edit { scope, edit } => app.edit(&scope, edit)?,
            Request::Preferences { scope, prefs } => app.preferences(&scope, prefs)?,
            Request::Clear { scope } => app.clear(&scope)?,
            Request::Revoke { account } => app.revoke(&account)?,
            Request::Provider {
                scope,
                provider,
                change,
                key,
            } => {
                return app
                    .provider(&scope, &provider, change, key)
                    .map(Reply::Status);
            }
            Request::Grant { scope } => return app.prepare_grant(scope).map(Reply::Preview),
            Request::Export { scope, ids } => {
                return app.prepare_export(scope, ids).map(Reply::Preview);
            }
            Request::Backup { scope } => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Back up organization")
                    .set_file_name("Routesmith organization.json")
                    .save_file()
                {
                    app.backup(&scope, &path)?;
                    return Ok(Reply::Message("Organization backed up.".into()));
                }
            }
            Request::Replace { scope } => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Open organization backup")
                    .add_filter("Routesmith organization", &["json"])
                    .pick_file()
                {
                    return app.prepare_replace(scope, &path).map(Reply::Preview);
                }
            }
            Request::Confirm {
                scope,
                token,
                export,
                nonce,
            } => {
                let path = if export {
                    let Some(dir) = rfd::FileDialog::new()
                        .set_title("Export selected GPX files")
                        .pick_folder()
                    else {
                        app.cancel(&token);
                        return Ok(Reply::Done);
                    };
                    Some(dir)
                } else {
                    None
                };
                return app
                    .confirm_with_progress(&scope, &token, path.as_deref(), |p| {
                        let _ = window.emit("library-progress", (nonce.unwrap_or(0), p));
                    })
                    .map(Reply::Message);
            }
        }
        Ok(Reply::Done)
    })
    .await
    .map_err(|_| "Desktop operation interrupted. Reopen the library.".to_string())?
}

mod frame;
#[cfg(feature = "smoke")]
mod smoke;

// In the disposable preview the screen reader drives the app. No automated
// smoke clicks, timing changes or OS-wide accessibility preferences.
#[cfg(all(feature = "synthetic", not(feature = "smoke")))]
#[tauri::command]
fn reader_display_ready() {
    eprintln!("Verified enlarged preview text and reduced motion");
}

fn main() {
    #[cfg(target_os = "macos")]
    frame::set_application_name();
    let builder = tauri::Builder::default().manage(Desktop::open().map(Arc::new));
    #[cfg(target_os = "macos")]
    let builder = builder.append_invoke_initialization_script(
        ";Object.defineProperty(window, '__ROUTESMITH_OVERLAY__', {value: true});",
    );
    // A switch to high contrast need not change the light/dark theme.
    // Ask Windows for the current system colors again, accepting no values
    // from the page itself.
    #[cfg(target_os = "windows")]
    let builder = builder.append_invoke_initialization_script(
        ";window.matchMedia('(forced-colors: active)').addEventListener('change', () => {
            window.__TAURI_INTERNALS__.invoke('request', {action: {type: 'systemContrastChanged'}});
        });",
    );
    #[cfg(not(feature = "smoke"))]
    let builder = builder.invoke_handler(tauri::generate_handler![request]);
    #[cfg(all(feature = "synthetic", not(feature = "smoke")))]
    let builder = if std::env::var("ROUTESMITH_READER_TEXT").as_deref() == Ok("150") {
        builder
            .invoke_handler(tauri::generate_handler![request, reader_display_ready])
            .on_page_load(|view, payload| {
                if view.label() == "main"
                    && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished)
                {
                    view.eval(concat!(
                        include_str!("../tests/display.js"),
                        r#"
                        ;(() => {
                          const root = document.documentElement
                          const initial = parseFloat(getComputedStyle(root).fontSize)
                          root.style.fontSize = '150%'
                          window.reducePreviewMotion()
                          const scaled = parseFloat(getComputedStyle(root).fontSize)
                          if (initial > 0 && Math.abs(scaled - 1.5 * initial) < 0.1) {
                            window.__TAURI_INTERNALS__.invoke('reader_display_ready')
                          }
                        })()
                        "#
                    ))
                    .expect("Configure offline screen reader display");
                }
            })
    } else {
        builder
    };
    let mut context = tauri::generate_context!();
    frame::configure(&mut context);
    #[cfg(feature = "smoke")]
    let (builder, context) = smoke::attach(builder, context);
    let builder = builder.setup(|app| {
        frame::install(app)?;
        #[cfg(feature = "smoke")]
        smoke::watchdog(app);
        Ok(())
    });
    #[cfg(target_os = "windows")]
    let builder = builder.on_window_event(|window, event| {
        if matches!(
            event,
            tauri::WindowEvent::ThemeChanged(_) | tauri::WindowEvent::Focused(true)
        ) {
            frame::tint(window);
        }
    });
    builder.run(context).expect("Desktop startup failed")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_linux_accepts_the_numeric_library_announcement() {
        let request = r#"{"type":"announceCounts","matching":9,"selected":1}"#;
        assert_eq!(
            serde_json::from_str::<Request>(request).is_ok(),
            cfg!(target_os = "linux")
        );
        for invalid in [
            r#"{"type":"announceCounts","matching":9,"selected":1,"text":"custom"}"#,
            r#"{"type":"announceCounts","matching":"9","selected":1}"#,
            r#"{"type":"announceCounts","matching":-1,"selected":0}"#,
            r#"{"type":"announceCounts","matching":4294967296,"selected":1}"#,
            r#"{"type":"announceCounts","matching":1}"#,
        ] {
            assert!(
                serde_json::from_str::<Request>(invalid).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn refresh_accepts_only_the_library_scope_and_progress_nonce() {
        let mut request = serde_json::json!({
            "type": "refresh", "scope": {"account": "7", "version": "v1"}, "nonce": 1
        });
        assert!(matches!(
            serde_json::from_value::<Request>(request.clone()),
            Ok(Request::Refresh { .. })
        ));
        request["checks"] = true.into();
        assert!(serde_json::from_value::<Request>(request).is_err());
    }

    #[test]
    fn a_missing_key_never_authorizes_provider_removal() {
        let mut message = serde_json::json!({
            "type": "provider", "scope": {"account": "7", "version": "v1"},
            "provider": "ai", "change": true
        });
        assert!(serde_json::from_value::<Request>(message.clone()).is_err());
        message["key"] = serde_json::Value::Null;
        assert!(matches!(
            serde_json::from_value::<Request>(message.clone()),
            Ok(Request::Provider {
                change: true,
                key: None,
                ..
            })
        ));
        message["change"] = false.into();
        assert!(matches!(
            serde_json::from_value::<Request>(message),
            Ok(Request::Provider {
                change: false,
                key: None,
                ..
            })
        ));
    }

    #[test]
    fn rejects_unscoped_or_arbitrary_commands() {
        for value in [
            r#"{"type":"sql","statement":"select 1"}"#,
            r#"{"type":"save","payload":{}}"#,
            r#"{"type":"delete","id":"7"}"#,
            r#"{"type":"open","path":"/tmp"}"#,
            r#"{"type":"refresh","nonce":1}"#,
            r#"{"type":"shell"}"#,
            r#"{"type":"fetch","url":"https://example.org"}"#,
        ] {
            assert!(serde_json::from_str::<Request>(value).is_err(), "{value}");
        }
    }
}
