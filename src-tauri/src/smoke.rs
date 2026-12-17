//! Native WebView harness. Only linked by the disposable synthetic-account build.
use std::time::Duration;
use tauri::{
    AppHandle, Builder, Context, LogicalSize, Window, Wry,
    utils::config::BackgroundThrottlingPolicy, webview::PageLoadEvent,
};

fn acceptance() -> bool {
    std::env::var("ROUTESMITH_NATIVE_ACCEPTANCE").as_deref() == Ok("1")
}

#[tauri::command]
async fn smoke_viewport(window: Window, width: u32, height: u32) -> Result<(), String> {
    if window.label() != "main"
        || !acceptance()
        || !matches!((width, height), (1440, 940) | (1280, 800) | (1024, 720))
    {
        return Err("Not a native acceptance viewport.".into());
    }
    // Let the native host resize its client area. The probe waits for the
    // actual WebView dimensions in CSS pixels before measuring any controls.
    eprintln!("Offline WebView: requesting {width} x {height}");
    window
        .set_size(LogicalSize::new(width, height))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn smoke_case(width: u32, height: u32, imperial: bool, large: bool) {
    let units = if imperial { "imperial" } else { "metric" };
    let scale = if large { 150 } else { 100 };
    eprintln!("Testing WebView {width} x {height}, {units}, {scale}% text");
}

#[tauri::command]
fn smoke_result(app: AppHandle, step: u32, cases: u32, failure: String) {
    eprintln!("Offline WebView smoke test reached step {step}");
    if !failure.is_empty() {
        eprintln!("Offline WebView failure: {failure}");
    } else if acceptance() {
        eprintln!("Offline WebView: {cases}/12 layout cases passed");
    }
    let expected = if acceptance() { 12 } else { 0 };
    let passed = step == 9 && cases == expected && failure.is_empty();
    app.exit(if passed { 0 } else { 1 })
}

pub fn watchdog(app: &tauri::App) {
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(if acceptance() { 480 } else { 180 }));
        eprintln!("Offline WebView smoke test timed out");
        handle.exit(2)
    });
}

pub fn attach(builder: Builder<Wry>, mut context: Context<Wry>) -> (Builder<Wry>, Context<Wry>) {
    if acceptance() {
        for window in &mut context.config_mut().app.windows {
            // Hosted Macs can have only 686 pt of visible height. AppKit
            // clamps titled windows to that area. Keep the actual overlay
            // layout and measure a borderless client on the virtual display.
            // Interactive Mac checks retain the native controls.
            if !cfg!(target_os = "macos")
                || std::env::var("ROUTESMITH_SMOKE_HOST").as_deref() == Ok("github-hosted")
            {
                window.decorations = false;
            }
            window.background_throttling = Some(BackgroundThrottlingPolicy::Disabled);
        }
    }
    let builder = builder
        .invoke_handler(tauri::generate_handler![
            super::request,
            smoke_viewport,
            smoke_case,
            smoke_result
        ])
        .on_page_load(|view, payload| {
            if view.label() == "main" && matches!(payload.event(), PageLoadEvent::Finished) {
                let suite = if acceptance() {
                    concat!(
                        include_str!("../tests/display.js"),
                        "\n",
                        include_str!("../tests/acceptance.js")
                    )
                } else {
                    ""
                };
                let smoke = include_str!("../tests/smoke.js");
                view.eval(format!("{suite}\n{smoke}"))
                    .expect("Load offline smoke test");
            }
        });
    (builder, context)
}
