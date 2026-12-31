//! Colours, fonts and text sizes, in a light and a dark mode.
//!
//! Views read the colours through [`palette`]; nothing else names one. An app
//! brings its own with [`set_look`]. The mode follows the system;
//! `LAMINA_THEME=light` or `dark` overrides it.

use crate::around::Around;
use crate::platform;
use gpui_kit::base::Root;
use gpui_kit::component::{Theme as KitTheme, ThemeMode};
use gpui_kit::{
    App, Font, FontFallbacks, Global, Hsla, Rgba, SharedString, Styled as _, Window,
    WindowAppearance, WindowBackgroundAppearance, WindowId, black, hsla, px, rgb, white,
};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// The window, its toolbar and bars, its sidebar, and what floats above.
    pub bg: Hsla,
    pub bg_chrome: Hsla,
    pub bg_sidebar: Hsla,
    pub bg_popover: Hsla,
    /// A menu, or a panel with an arrow.
    pub bg_panel: Hsla,
    pub bg_alert: Hsla,
    pub bg_field: Hsla,

    pub text: Hsla,
    pub text2: Hsla,
    pub text3: Hsla,
    pub text_disabled: Hsla,

    pub separator: Hsla,
    /// The edge of a menu, a sheet or a card.
    pub edge: Hsla,
    /// A neutral tile on a sheet, and the rule above a sheet's buttons.
    pub tile: Hsla,

    pub accent: Hsla,
    pub accent_text: Hsla,
    pub accent_tint: Hsla,
    pub accent_border: Hsla,
    pub on_accent: Hsla,
    /// The entry of a menu that would be chosen.
    pub menu_selection: Hsla,

    pub ok: Hsla,
    pub ok_text: Hsla,
    pub ok_tint: Hsla,
    pub warn: Hsla,
    pub warn_text: Hsla,
    pub warn_tint: Hsla,
    pub warn_border: Hsla,
    pub err: Hsla,
    pub err_text: Hsla,
    pub err_tint: Hsla,
    pub err_border: Hsla,
    /// The label and the fill of the button of an alert that loses something.
    pub alarm: Hsla,
    pub alarm_fill: Hsla,

    /// The label of a control, translucent as that of AppKit.
    pub control_text: Hsla,
    /// A row or a plain button under the pointer, and one held down.
    pub hover: Hsla,
    pub pressed: Hsla,
    pub focus_ring: Hsla,
    pub text_selection: Hsla,
    pub shadow: Hsla,
    /// The veil over a window under its sheet.
    pub scrim: Hsla,

    // Controls, measured on those of AppKit in a plain window. They are
    // translucent, so they read the same on a sheet, a bar or a pane.
    /// The fill of a push button, a pop-up, a stepper and a segmented track.
    pub control: Hsla,
    pub control_pressed: Hsla,
    pub control_disabled: Hsla,
    /// What lies over a control in the accent colour, or over a check box,
    /// that is held down.
    pub press: Hsla,
    /// An empty check box or radio button.
    pub toggle: Hsla,
    /// The rule between segments and between a stepper's arrows.
    pub control_rule: Hsla,
    pub field_border: Hsla,
    pub track: Hsla,
    pub knob: Hsla,
    /// A toolbar capsule: its fill, its rim and its shadow.
    pub glass: Hsla,
    pub glass_rim: Hsla,
    pub glass_shadow: Hsla,
}

fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

fn shade(alpha: f32) -> Hsla {
    black().opacity(alpha)
}

fn tint(alpha: f32) -> Hsla {
    white().opacity(alpha)
}

fn gray(level: f32, alpha: f32) -> Hsla {
    hsla(0., 0., level / 255., alpha)
}

impl Palette {
    pub fn light() -> Self {
        Self {
            bg: hex(0xffffff),
            bg_chrome: hex(0xf6f6f8),
            bg_sidebar: hex(0xf2f2f5),
            bg_popover: hex(0xffffff),
            bg_panel: hex(0xf8f8f8),
            bg_alert: hex(0xf3f3f3),
            bg_field: hex(0xffffff),
            text: hex(0x1d1d1f),
            text2: hex(0x45454a),
            text3: hex(0x5f5f66),
            text_disabled: shade(0.225),
            separator: hex(0xe6e6ea),
            edge: hex(0xcfcfd6),
            tile: hex(0xececf0),
            accent: hex(0x007aff),
            accent_text: hex(0x0a5bc4),
            accent_tint: hex(0xe3eefc),
            accent_border: hex(0xbfd4f2),
            on_accent: hex(0xffffff),
            menu_selection: hex(0x3b93fd),
            ok: hex(0x1e7f3e),
            ok_text: hex(0x17663a),
            ok_tint: hex(0xe3f4e8),
            warn: hex(0xb25e00),
            warn_text: hex(0x8a4a00),
            warn_tint: hex(0xfbeedd),
            warn_border: hex(0xf0d2a8),
            err: hex(0xc62828),
            err_text: hex(0xb42318),
            err_tint: hex(0xfef1ef),
            err_border: hex(0xf4c7c3),
            alarm: hex(0xff383c),
            alarm_fill: hex(0xff383c).opacity(0.22),
            control_text: shade(0.83),
            hover: shade(0.05),
            pressed: hex(0xe1e1e7),
            focus_ring: hex(0x0067f4).opacity(0.46),
            text_selection: hex(0xb3d7ff),
            shadow: shade(0.2),
            // Fitted to what white and black text become under a sheet.
            scrim: gray(183., 0.608),
            control: shade(0.063),
            control_pressed: shade(0.145),
            control_disabled: shade(0.035),
            press: shade(0.085),
            toggle: shade(0.084),
            control_rule: shade(0.088),
            field_border: shade(0.042),
            track: shade(0.084),
            knob: hex(0xffffff),
            glass: hex(0xf9f9f9),
            glass_rim: hex(0xffffff),
            glass_shadow: shade(0.11),
        }
    }

    pub fn dark() -> Self {
        Self {
            bg: hex(0x1c1c1e),
            bg_chrome: hex(0x2a2a2d),
            bg_sidebar: hex(0x232326),
            bg_popover: hex(0x2c2c2e),
            bg_panel: hex(0x161618),
            bg_alert: hex(0x111112),
            bg_field: hex(0x28282b),
            text: hex(0xf2f2f7),
            text2: hex(0xc7c7cc),
            text3: hex(0xa1a1a8),
            text_disabled: tint(0.29),
            separator: hex(0x38383c),
            edge: hex(0x48484d),
            tile: hex(0x3a3a3f),
            accent: hex(0x007aff),
            accent_text: hex(0x6ea8ff),
            accent_tint: hex(0x1b3355),
            accent_border: hex(0x2b4e7e),
            on_accent: hex(0xffffff),
            menu_selection: hex(0x3e7fe7),
            ok: hex(0x32a852),
            ok_text: hex(0x5fd07f),
            ok_tint: hex(0x173a24),
            warn: hex(0xe08a1e),
            warn_text: hex(0xf0a848),
            warn_tint: hex(0x3d2a12),
            warn_border: hex(0x5a3e1a),
            err: hex(0xe5484d),
            err_text: hex(0xff8a84),
            err_tint: hex(0x3a1d1d),
            err_border: hex(0x6b2b2b),
            alarm: hex(0xf02a1c),
            alarm_fill: hex(0xff4245).opacity(0.3),
            control_text: tint(0.86),
            hover: tint(0.07),
            pressed: hex(0x3a3a3e),
            focus_ring: hex(0x1aa9ff).opacity(0.54),
            text_selection: hex(0x3f638b),
            shadow: shade(0.55),
            // The same for a dark window and white text.
            scrim: gray(19., 0.562),
            control: tint(0.098),
            control_pressed: tint(0.2),
            control_disabled: tint(0.044),
            press: tint(0.145),
            toggle: tint(0.118),
            control_rule: tint(0.117),
            field_border: tint(0.052),
            track: tint(0.118),
            knob: tint(0.867),
            glass: hex(0x1b1b1d),
            glass_rim: tint(0.1),
            glass_shadow: shade(0.05),
        }
    }

    /// The palette in the accent colour that the user chose for the system.
    /// The colours made from the accent take its hue and its share of
    /// saturation, so that graphite turns them grey.
    fn with_accent(mut self, accent: Rgba) -> Self {
        let accent = Hsla::from(accent);
        let saturation = match self.accent.s > 0. {
            true => accent.s / self.accent.s,
            false => 1.,
        };
        for color in [
            &mut self.accent_text,
            &mut self.accent_tint,
            &mut self.accent_border,
            &mut self.menu_selection,
        ] {
            color.h = accent.h;
            color.s = (color.s * saturation).clamp(0., 1.);
        }
        // The hue of the ring is a little off that of the accent.
        let ring = &mut self.focus_ring;
        ring.h = (ring.h + accent.h - self.accent.h).rem_euclid(1.);
        ring.s = (ring.s * saturation).clamp(0., 1.);
        self.accent = accent;
        self
    }

    pub(crate) fn is_dark(&self) -> bool {
        self.bg.l < 0.5
    }

    /// Black or white over the ground, whichever is seen on it.
    pub(crate) fn overlay(&self, light: f32, dark: f32) -> Hsla {
        match self.is_dark() {
            true => tint(dark),
            false => shade(light),
        }
    }

    /// Text of a list or under a number, as AppKit has it: the main one, the
    /// second and the third in strength.
    pub(crate) fn label(&self) -> Hsla {
        self.control_text
    }

    pub(crate) fn label2(&self) -> Hsla {
        self.overlay(0.453, 0.59)
    }

    pub(crate) fn label3(&self) -> Hsla {
        self.overlay(0.231, 0.295)
    }

    /// The ground of the chosen row of a list or a table while that has the
    /// keyboard.
    pub(crate) fn row_held(&self) -> Hsla {
        let mut color = self.accent;
        color.h = (color.h + 0.0056).rem_euclid(1.);
        color.l *= if self.is_dark() { 0.82 } else { 0.882 };
        color
    }

    /// The same without the keyboard.
    pub(crate) fn row_resting(&self) -> Hsla {
        self.overlay(0.139, 0.152)
    }

    /// The line between two chosen rows.
    pub(crate) fn row_rule(&self, held: bool) -> Hsla {
        match held {
            true => self.on_accent.opacity(0.132),
            false => self.overlay(0.045, 0.062),
        }
    }

    /// The ground of every other row.
    pub(crate) fn stripe(&self) -> Hsla {
        self.overlay(0.0447, 0.047)
    }

    /// The same colours for what lies on the ground of a chosen row, where
    /// AppKit draws in white of several strengths.
    pub(crate) fn over_accent(mut self) -> Self {
        let ink = self.on_accent;
        let ground = ink.opacity(0.162);
        for text in [
            &mut self.text,
            &mut self.text2,
            &mut self.accent_text,
            &mut self.ok_text,
            &mut self.warn_text,
            &mut self.err_text,
            &mut self.control_text,
        ] {
            *text = ink;
        }
        self.text3 = ink.opacity(0.733);
        for tint in [
            &mut self.tile,
            &mut self.accent_tint,
            &mut self.ok_tint,
            &mut self.warn_tint,
            &mut self.err_tint,
            &mut self.control,
            &mut self.hover,
        ] {
            *tint = ground;
        }
        for pressed in [
            &mut self.control_pressed,
            &mut self.pressed,
            &mut self.err_border,
        ] {
            *pressed = ink.opacity(0.344);
        }
        self.text_disabled = ink.opacity(0.434);
        self.control_disabled = ink.opacity(0.088);
        self.focus_ring = ink.opacity(0.6);
        self
    }

    /// The accent of a control that is on and disabled. That of AppKit is a
    /// little deeper than the accent thinned out, on a light ground.
    pub fn accent_disabled(&self) -> Hsla {
        if self.is_dark() {
            return self.accent.blend(tint(0.05)).opacity(0.49);
        }
        let mut color = self.accent;
        color.h = (color.h + 0.008).rem_euclid(1.);
        color.l *= 0.97;
        color.opacity(0.38)
    }

    /// The accent of a control that is held down.
    pub fn accent_pressed(&self) -> Hsla {
        self.accent.blend(self.press)
    }

    /// An empty check box that is held down. Both colours are the same black
    /// or white, so only their strengths add up.
    pub fn toggle_pressed(&self) -> Hsla {
        let mut color = self.toggle;
        color.a += self.press.a * (1. - color.a);
        color
    }

    /// The fill of a selected row: the accent, as dark as white text on it
    /// needs to be readable.
    pub fn selected_row(&self) -> Hsla {
        let mut color = self.accent;
        while contrast(color, self.on_accent) < 4.5 && color.l > 0.2 {
            color.l -= 0.01;
        }
        color
    }
}

/// The contrast of two colours as WCAG defines it.
fn contrast(a: Hsla, b: Hsla) -> f32 {
    let luminance = |color: Hsla| {
        let linear = |value: f32| match value <= 0.04045 {
            true => value / 12.92,
            false => ((value + 0.055) / 1.055).powf(2.4),
        };
        let color = color.to_rgb();
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The colours that an app chooses.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub light: Palette,
    pub dark: Palette,
    /// Whether the accent colour that the user chose for the system replaces
    /// that of the palettes.
    pub follows_accent: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            light: Palette::light(),
            dark: Palette::dark(),
            follows_accent: true,
        }
    }
}

impl Global for Look {}

impl Look {
    fn palette(&self, mode: Mode, accent: Option<Rgba>) -> Palette {
        let palette = match mode {
            Mode::Light => self.light,
            Mode::Dark => self.dark,
        };
        match accent {
            Some(accent) if self.follows_accent => palette.with_accent(accent),
            _ => palette,
        }
    }
}

/// Changes the colours of the app and redraws its windows.
pub fn set_look(look: Look, cx: &mut App) {
    cx.set_global(look);
    again(cx);
}

/// Makes the theme anew, if there is one, after a choice of the app.
fn again(cx: &mut App) {
    if let Some(theme) = cx.try_global::<Theme>() {
        let theme = Theme::new(theme.mode, cx);
        install(theme, cx);
        cx.refresh_windows();
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: Mode,
    pub palette: Palette,
    pub font: SharedString,
    pub mono: SharedString,
    /// Fonts for scripts that the font lacks. macOS and Windows find them themselves.
    fallbacks: Option<FontFallbacks>,
}

impl Global for Theme {}

/// The first of the fonts that is installed, or else the last one.
fn first_of(names: &[&'static str], installed: &[String]) -> SharedString {
    let found = names
        .iter()
        .find(|name| installed.iter().any(|it| it == *name));
    SharedString::from(*found.unwrap_or(&names[names.len() - 1]))
}

// With both features the other one is used.
#[cfg(all(
    feature = "pretendard",
    feature = "pretendard-std",
    not(target_os = "macos")
))]
use gpui_lamina_pretendard_std as _;

/// The family of the font that a feature of the crate brings, once it is there.
struct Brought(&'static str);

impl Global for Brought {}

/// Its family and its file. macOS keeps the font of the system.
fn brought() -> Option<(&'static str, &'static [u8])> {
    cfg_select! {
        target_os = "macos" => None,
        feature = "pretendard" => {
            Some((gpui_lamina_pretendard::FAMILY, gpui_lamina_pretendard::FILE))
        }
        feature = "pretendard-std" => {
            Some((gpui_lamina_pretendard_std::FAMILY, gpui_lamina_pretendard_std::FILE))
        }
        _ => None,
    }
}

/// Gives the app the font of a feature. Without it the app has that of the system.
pub(crate) fn bring_font(cx: &mut App) {
    let Some((family, file)) = brought().filter(|_| !cx.has_global::<Brought>()) else {
        return;
    };
    match cx.text_system().add_fonts(vec![file.into()]) {
        Ok(()) => cx.set_global(Brought(family)),
        Err(error) => log::warn!("no font {family}: {error:#}"),
    }
}

/// The font that an app chose, if there is one of that name.
struct Chosen(Option<SharedString>);

impl Global for Chosen {}

/// Gives the app the font `family` in place of that of the system and of a
/// feature of the crate, and redraws its windows. The computer has to have it,
/// or the app has added it with `add_fonts`. If not, the app has the font that
/// it would have without this. The system chooses one for the letters that
/// `family` lacks.
pub fn set_font(family: impl Into<SharedString>, cx: &mut App) {
    let family = family.into();
    let is_there = has_font(&family, cx);
    if !is_there {
        log::warn!("no font {family}");
    }
    cx.set_global(Chosen(is_there.then_some(family)));
    again(cx);
}

fn has_font(family: &SharedString, cx: &App) -> bool {
    let fonts = cx.text_system();
    if fonts.all_font_names().iter().any(|it| **it == **family) {
        return true;
    }
    // Windows lists them by their names in its own language only, but finds them by
    // the others, too. What it does not find becomes a font of another family.
    let id = fonts.resolve_font(&gpui_kit::font(family.clone()));
    let found = fonts.get_font_for_id(id);
    found.is_some_and(|it| it.family == *family)
}

impl Theme {
    fn new(mode: Mode, cx: &App) -> Self {
        let look = cx.try_global::<Look>().copied().unwrap_or_default();
        let mut theme = Self {
            mode,
            palette: look.palette(mode, platform::accent_color()),
            font: ".SystemUIFont".into(),
            mono: "Menlo".into(),
            fallbacks: None,
        };
        if cfg!(windows) {
            // The font of the system is `.SystemUIFont` there too, and Windows finds
            // fonts for other scripts itself. Only new versions have the first of these.
            let installed = cx.text_system().all_font_names();
            theme.mono = first_of(&["Cascadia Mono", "Consolas"], &installed);
        } else if !cfg!(target_os = "macos") {
            theme.find_fonts(&cx.text_system().all_font_names());
        }
        if let Some(font) = cx.try_global::<Brought>() {
            theme.font = font.0.into();
        }
        if let Some(Chosen(Some(font))) = cx.try_global() {
            theme.font = font.clone();
        }
        theme
    }

    /// Chooses among the fonts that Linux distributions install.
    fn find_fonts(&mut self, installed: &[String]) {
        let fonts = [
            "Inter",
            "Adwaita Sans",
            "Cantarell",
            "Ubuntu",
            "Noto Sans",
            "DejaVu Sans",
        ];
        let mono = [
            "JetBrains Mono",
            "Adwaita Mono",
            "Ubuntu Mono",
            "Noto Sans Mono",
            "DejaVu Sans Mono",
        ];
        self.font = first_of(&fonts, installed);
        self.mono = first_of(&mono, installed);
        self.fallbacks = Some(FontFallbacks::from_fonts(
            [
                "Noto Sans CJK KR",
                "Noto Sans KR",
                "NanumGothic",
                "DejaVu Sans",
            ]
            .map(String::from)
            .to_vec(),
        ));
    }

    pub fn ui_font(&self) -> Font {
        self.with_fallbacks(&self.font)
    }

    pub fn mono_font(&self) -> Font {
        self.with_fallbacks(&self.mono)
    }

    fn with_fallbacks(&self, family: &SharedString) -> Font {
        Font {
            fallbacks: self.fallbacks.clone(),
            ..gpui_kit::font(family.clone())
        }
    }
}

fn forced_mode() -> Option<Mode> {
    match std::env::var("LAMINA_THEME").ok()?.as_str() {
        "dark" => Some(Mode::Dark),
        "light" => Some(Mode::Light),
        _ => None,
    }
}

/// Takes the mode of the system's `appearance` and redraws the windows when it
/// changed. A window calls this from `observe_window_appearance`.
pub fn follow(appearance: WindowAppearance, cx: &mut App) {
    let forced = forced_mode();
    let mode = forced.unwrap_or(match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Mode::Dark,
        WindowAppearance::Light | WindowAppearance::VibrantLight => Mode::Light,
    });
    if cx.try_global::<Theme>().is_some_and(|it| it.mode == mode) {
        return;
    }
    install(Theme::new(mode, cx), cx);
    cx.set_window_appearance(forced.map(|mode| match mode {
        Mode::Light => WindowAppearance::Light,
        Mode::Dark => WindowAppearance::Dark,
    }));
    cx.refresh_windows();
}

/// Installs the theme here and in the toolkit, whose text fields and tooltips
/// are used.
fn install(theme: Theme, cx: &mut App) {
    let mode = match theme.mode {
        Mode::Light => ThemeMode::Light,
        Mode::Dark => ThemeMode::Dark,
    };
    KitTheme::change(mode, None, cx);
    let kit = KitTheme::global_mut(cx);
    kit.selection = theme.palette.text_selection;
    kit.caret = theme.palette.accent;
    // Of a placeholder.
    kit.muted_foreground = match theme.mode {
        Mode::Light => shade(0.455),
        Mode::Dark => tint(0.595),
    };
    kit.font_family = theme.font.clone();
    kit.mono_font_family = theme.mono.clone();
    // Where the toolkit draws the frame of a window, as GNOME does.
    if cfg!(target_os = "linux") {
        if kit.window_radius == px(0.) {
            kit.window_radius = px(15.);
        }
        // It has no line round a light window.
        if theme.mode == Mode::Light {
            kit.window_border = theme.palette.bg;
        }
    }
    cx.set_global(theme);
}

pub fn theme(cx: &App) -> &Theme {
    cx.global()
}

/// Lets what is behind a window shine through, blurred, wherever its view
/// paints no opaque ground, for a sidebar with [`sidebar_ground`]. An app calls
/// it once for a window that it opened with [`gpui_kit::open_window`]. Only
/// macOS has it.
pub fn blur_behind(window: &mut Window, cx: &mut App) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let clear = gpui_kit::transparent_black();
    set_ground(WindowBackgroundAppearance::Blurred, Some(clear), window, cx);
    let id = window.window_handle().window_id();
    cx.default_global::<Blurred>().0.insert(id);
}

/// The windows with [`blur_behind`].
#[derive(Default)]
struct Blurred(HashSet<WindowId>);

impl Global for Blurred {}

/// Lets what the system draws under the view of the toolkit be seen.
#[cfg(target_os = "macos")]
pub(crate) fn see_through(window: &mut Window, cx: &mut App) {
    let clear = gpui_kit::transparent_black();
    set_ground(
        WindowBackgroundAppearance::Transparent,
        Some(clear),
        window,
        cx,
    );
}

/// Undoes [`see_through`].
#[cfg(target_os = "macos")]
pub(crate) fn see_nothing(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    if cx.default_global::<Blurred>().0.contains(&id) {
        return blur_behind(window, cx);
    }
    set_ground(WindowBackgroundAppearance::Opaque, None, window, cx);
}

fn set_ground(
    behind: WindowBackgroundAppearance,
    ground: Option<Hsla>,
    window: &mut Window,
    cx: &mut App,
) {
    window.set_background_appearance(behind);
    // The toolkit paints the ground of its theme under the view.
    if let Some(Some(root)) = window.root::<Root>() {
        root.update(cx, |root, cx| {
            root.style().background = ground.map(Into::into);
            cx.notify();
        });
    }
}

/// The ground of a sidebar. In a window with [`blur_behind`] what is behind the
/// window shines through it, as through those of macOS. It does not where the
/// user wants less transparency, in a window that is not active, and on other
/// systems.
///
/// The view gives it to the sidebar and to nothing under that, and has a ground
/// of its own in the rest of the window.
pub fn sidebar_ground(window: &Window, cx: &App) -> Hsla {
    let p = palette(cx);
    if !cfg!(target_os = "macos") || crate::platform::reduce_transparency() {
        return p.bg_sidebar;
    }
    match (window.is_window_active(), p.is_dark()) {
        (true, false) => hex(0xe3e1e2).opacity(0.914),
        (true, true) => hex(0x313132).opacity(0.8),
        (false, false) => hex(0xecebeb),
        (false, true) => hex(0x343435),
    }
}

/// The colours of the theme. In a row that is chosen and has the keyboard they
/// are those that can be read on its accent colour, for what an app draws in the
/// cells of a [`crate::Table`] too.
pub fn palette(cx: &App) -> Palette {
    let palette = theme(cx).palette;
    match Around::now().on_accent {
        true => palette.over_accent(),
        false => palette,
    }
}

/// Text sizes in points.
pub mod size {
    pub const BASE: f32 = 13.;
    pub const SMALL: f32 = 12.;
    pub const CAPTION: f32 = 11.;
    pub const HEADLINE: f32 = 15.;
    pub const TITLE: f32 = 20.;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_readable_on_its_background() {
        for p in [Palette::light(), Palette::dark()] {
            let pairs = [
                (p.on_accent, p.selected_row()),
                (p.text, p.bg),
                (p.text2, p.bg_chrome),
                (p.text3, p.bg_sidebar),
                (p.text3, p.bg_popover),
                (p.text2, p.bg_panel),
                (p.ok_text, p.ok_tint),
                (p.warn_text, p.warn_tint),
                (p.err_text, p.err_tint),
                (p.accent_text, p.accent_tint),
            ];
            for (text, background) in pairs {
                let contrast = contrast(text, background);
                assert!(contrast >= 4.5, "{contrast}: {text:?} on {background:?}");
            }
        }
    }

    #[test]
    fn the_first_installed_font_is_chosen() {
        let installed = ["Arial", "Consolas", "Ubuntu Mono"].map(String::from);
        assert_eq!(
            first_of(&["Cascadia Mono", "Consolas"], &installed),
            "Consolas"
        );
        assert_eq!(first_of(&["Consolas", "Arial"], &installed), "Consolas");
        assert_eq!(
            first_of(&["Inter", "DejaVu Sans"], &installed),
            "DejaVu Sans"
        );
    }

    #[gpui_kit::test]
    fn an_app_chooses_its_font(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::init(cx);
            // There are no fonts in a test.
            cx.set_global(Chosen(Some("Segoe UI".into())));
            again(cx);
            assert_eq!(theme(cx).font, "Segoe UI");
            let other = match theme(cx).mode {
                Mode::Light => Mode::Dark,
                Mode::Dark => Mode::Light,
            };
            install(Theme::new(other, cx), cx);
            assert_eq!(theme(cx).font, "Segoe UI");
            assert_eq!(KitTheme::global(cx).font_family, "Segoe UI");
        });
    }

    #[test]
    fn an_app_keeps_its_accent_if_it_wants_to() {
        let own = Palette {
            accent: rgb(0x7a3cff).into(),
            ..Palette::light()
        };
        let system = Some(rgb(0xff0000));
        let mut look = Look {
            light: own,
            follows_accent: false,
            ..Look::default()
        };
        assert_eq!(look.palette(Mode::Light, system).accent, own.accent);
        look.follows_accent = true;
        let followed = look.palette(Mode::Light, system).accent;
        assert_eq!(followed, rgb(0xff0000).into());
    }

    #[test]
    fn a_palette_with_a_grey_accent_takes_another() {
        let grey = Palette {
            accent: rgb(0x8c8c8c).into(),
            ..Palette::light()
        };
        let palette = grey.with_accent(rgb(0xff0000));
        assert!(palette.accent_tint.s.is_finite());
    }

    #[test]
    fn a_grey_accent_leaves_no_colour() {
        let graphite = rgb(0x8c8c8c);
        let palette = Palette::light().with_accent(graphite);
        assert_eq!(palette.accent_tint.s, 0.);
        assert_eq!(palette.focus_ring.s, 0.);
        assert!(palette.err.s > 0.);
    }
}
