use gpui_kit::{
    App,
    component::{Theme, ThemeMode},
    px, rgb,
};
use std::borrow::Cow;

pub const PINE: u32 = 0x04352e;
pub const MOSS: u32 = 0x105045;
pub const PAPER: u32 = 0xfcfcf7;
pub const INK: u32 = 0x102d27;
pub const SLATE: u32 = 0x526963;
pub const MIST: u32 = 0xc5dbd1;
pub const TINT: u32 = 0xf0f3ea;
pub const RULE: u32 = 0xdde4dc;
pub const SOFT: u32 = 0xe5efe2;
pub const FAINT: u32 = 0x9ebeb3;
pub const RISK: u32 = 0xb72e38;
pub const ACCENT: u32 = 0xffd234;
pub const MONO: &str = "IBM Plex Mono";
pub const SANS: &str = "DM Sans";

const BASE_FONT: f32 = 16.;

pub fn text_units(design_px: f32) -> gpui_kit::Rems {
    gpui_kit::rems(design_px / BASE_FONT)
}

pub fn text_scale(cx: &App) -> f32 {
    f32::from(Theme::global(cx).font_size) / BASE_FONT
}

pub fn set_text_scale(scale: f32, cx: &mut App) {
    Theme::update(cx, |theme| theme.font_size = px(BASE_FONT * scale));
}

#[test]
fn increased_contrast_is_reversible_and_preserves_text_size() {
    let mut theme = Theme::default();
    theme.font_size = px(24.);
    control_colors(&mut theme, false);
    let normal = (theme.input, theme.ring, theme.muted_foreground);
    control_colors(&mut theme, true);
    assert_eq!(theme.input, gpui_kit::Hsla::from(rgb(INK)));
    assert_ne!(theme.ring, normal.1);
    control_colors(&mut theme, false);
    assert_eq!((theme.input, theme.ring, theme.muted_foreground), normal);
    assert_eq!(theme.font_size, px(24.));
}

pub fn install(cx: &mut App) {
    cx.text_system()
        .add_fonts(vec![
            Cow::Borrowed(include_bytes!("../assets/DMSans-Variable.ttf")),
            Cow::Borrowed(include_bytes!("../assets/DMSans-Medium.ttf")),
            Cow::Borrowed(include_bytes!("../assets/DMSans-Bold.ttf")),
            Cow::Borrowed(include_bytes!("../assets/DMSans-BoldItalic.ttf")),
            Cow::Borrowed(include_bytes!("../assets/DMSans-ExtraBold.ttf")),
            Cow::Borrowed(include_bytes!("../assets/IBMPlexMono-Medium.ttf")),
        ])
        .expect("register preview fonts");
    Theme::change(ThemeMode::Light, None, cx);
    Theme::update(cx, |theme| {
        theme.font_family = SANS.into();
        theme.mono_font_family = MONO.into();
        theme.radius = px(8.);
        theme.radius_lg = px(16.);
        theme.background = rgb(PAPER).into();
        theme.foreground = rgb(INK).into();
        theme.primary = rgb(PINE).into();
        theme.primary_hover = rgb(MOSS).into();
        theme.primary_active = rgb(INK).into();
        theme.primary_foreground = rgb(0xffffff).into();
        theme.button_primary = theme.primary;
        theme.button_primary_hover = theme.primary_hover;
        theme.button_primary_active = theme.primary_active;
        theme.button_primary_foreground = rgb(PAPER).into();
        theme.secondary_foreground = rgb(PINE).into();
        theme.button_foreground = rgb(PINE).into();
        theme.button_hover = rgb(SOFT).into();
        theme.button_active = rgb(TINT).into();
        theme.danger = rgb(RISK).into();
        theme.button_danger = theme.danger;
        theme.button_danger_foreground = rgb(PAPER).into();
        theme.button_danger_active = rgb(0x81202b).into();
        theme.button_danger_hover = rgb(0x9d2933).into();
        theme.accent = rgb(SOFT).into();
        theme.accent_foreground = rgb(PINE).into();
        theme.overlay = gpui_kit::rgba(0x082c266b).into();
        theme.border = rgb(RULE).into();
        theme.popover = rgb(PAPER).into();
        theme.popover_foreground = rgb(INK).into();
        control_colors(theme, false);
    });
}

fn control_colors(theme: &mut Theme, contrast: bool) {
    theme.switch = rgb(if contrast { SLATE } else { 0x9caea6 }).into();
    theme.input = rgb(if contrast { INK } else { RULE }).into();
    theme.ring = rgb(if contrast { 0xc65300 } else { 0x326a57 }).into();
    theme.muted_foreground = rgb(if contrast { INK } else { SLATE }).into();
}

#[cfg(all(target_os = "macos", not(feature = "window-check")))]
pub fn mac_display_preferences(cx: &mut App) {
    let workspace = objc2_app_kit::NSWorkspace::sharedWorkspace();
    cx.set_reduce_motion(workspace.accessibilityDisplayShouldReduceMotion());
    Theme::update(cx, |theme| {
        control_colors(
            theme,
            workspace.accessibilityDisplayShouldIncreaseContrast(),
        )
    });
}
