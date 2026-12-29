//! Icons. Those of [`Icon`] are Lucide's (ISC license, see `LICENSE-LUCIDE`),
//! which the toolkit carries. An app adds others with [`Icons::and`] and names
//! them with [`Glyph::new`].

use crate::drawn::is_drawn;
use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::{
    AnyElement, AssetSource, Hsla, IntoElement as _, ParentElement as _, Pixels, Point,
    RenderImage, Result, SharedString, Size, Styled as _, Svg, Window, div, img, px, svg,
};
use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

pub type Icon = gpui_kit::assets::IconName;

icon_assets!(
    More,
    [
        AppWindow,
        Bookmark,
        Bug,
        Cable,
        Camera,
        Car,
        ChevronsRight,
        CircleDashed,
        CirclePause,
        CirclePlay,
        CirclePower,
        CircleQuestionMark,
        Download,
        GitFork,
        Hourglass,
        Image,
        Key,
        Layers,
        MapPin,
        Monitor,
        MonitorOff,
        MonitorPlay,
        Package,
        Plug,
        Power,
        RotateCcw,
        Shield,
        SkipBack,
        SkipForward,
        Smartphone,
        Trash,
        Usb,
        Video,
        Volume2,
        Wrench
    ]
);

/// What the path of a filled icon begins with. The rest is that of its file.
const FILLED: &str = "filled/";

/// The file with its shapes filled.
fn fill(file: &[u8]) -> Cow<'static, [u8]> {
    let file = String::from_utf8_lossy(file);
    file.replace(r#"fill="none""#, r#"fill="currentColor""#)
        .into_bytes()
        .into()
}

/// The assets of an app: the toolkit's icons and those above.
pub struct Icons;

impl Icons {
    /// These icons and the assets of the app. An asset of the app goes before
    /// an icon with the same path.
    pub fn and(self, app: impl AssetSource) -> impl AssetSource {
        With(app)
    }
}

struct With<A>(A);

impl<A: AssetSource> AssetSource for With<A> {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(path) = path.strip_prefix(FILLED) {
            return Ok(self.load(path)?.map(|it| fill(&it)));
        }
        // The assets of an app may take a path that they do not have as an
        // error, which matters only if the icons do not have it either.
        match self.0.load(path) {
            Ok(Some(asset)) => Ok(Some(asset)),
            Ok(None) => Icons.load(path),
            Err(error) => match Icons.load(path) {
                Ok(Some(icon)) => Ok(Some(icon)),
                _ => Err(error),
            },
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut assets = self.0.list(path)?;
        assets.extend(Icons.list(path)?);
        Ok(assets)
    }
}

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(path) = path.strip_prefix(FILLED) {
            return Ok(self.load(path)?.map(|it| fill(&it)));
        }
        match More.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut icons = More.list(path)?;
        icons.extend(Assets.list(path)?);
        Ok(icons)
    }
}

/// The symbol of macOS that shows the same as an icon. That of a monitor has a
/// grey screen, unlike the lines of the other icons.
fn symbol(icon: Icon) -> Option<&'static str> {
    Some(match icon {
        Icon::Bookmark => "bookmark",
        Icon::Bug => "ladybug",
        Icon::Cable => "cable.connector",
        Icon::Camera => "camera",
        Icon::Car => "car",
        Icon::Check => "checkmark",
        Icon::ChevronDown => "chevron.down",
        Icon::ChevronLeft => "chevron.left",
        Icon::ChevronRight => "chevron.right",
        Icon::ChevronUp => "chevron.up",
        Icon::CircleAlert => "exclamationmark.circle",
        Icon::Cpu => "cpu",
        Icon::Ellipsis => "ellipsis",
        Icon::Folder => "folder",
        Icon::GitFork => "arrow.triangle.branch",
        Icon::HardDrive => "internaldrive",
        Icon::Info => "info.circle",
        Icon::Image => "photo",
        Icon::MapPin => "mappin",
        Icon::PanelLeft => "sidebar.left",
        Icon::Minus => "minus",
        Icon::Pause => "pause",
        Icon::Play => "play",
        Icon::Plug => "powerplug",
        Icon::Plus => "plus",
        Icon::Power => "power",
        Icon::RotateCcw => "arrow.counterclockwise",
        Icon::Search => "magnifyingglass",
        Icon::Settings => "gearshape",
        Icon::Settings2 => "slider.horizontal.3",
        Icon::SkipBack => "backward.end",
        Icon::SkipForward => "forward.end",
        Icon::Smartphone => "iphone",
        Icon::Star => "star",
        Icon::Trash => "trash",
        Icon::TriangleAlert => "exclamationmark.triangle",
        Icon::Video => "video",
        Icon::Volume2 => "speaker.wave.2",
        Icon::Wrench => "wrench.adjustable",
        Icon::X => "xmark",
        _ => return None,
    })
}

/// What a control shows: an [`Icon`], or a file among the assets of the app.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub(crate) path: SharedString,
    pub(crate) symbol: Option<SharedString>,
}

impl Glyph {
    /// `path` is that of an SVG file among the assets. It is drawn in one
    /// colour.
    pub fn new(path: impl Into<SharedString>) -> Self {
        Self {
            path: path.into(),
            symbol: None,
        }
    }

    /// The symbol of macOS (SF Symbols) that a header of the system shows in
    /// place of the file.
    pub fn symbol(mut self, name: impl Into<SharedString>) -> Self {
        self.symbol = Some(name.into());
        self
    }

    /// The same with its shapes filled, as on the buttons of a player.
    pub fn filled(mut self) -> Self {
        self.path = format!("{FILLED}{}", self.path).into();
        self.symbol = self.symbol.map(|it| format!("{it}.fill").into());
        self
    }
}

impl From<Icon> for Glyph {
    fn from(icon: Icon) -> Self {
        Self {
            path: icon.path(),
            symbol: symbol(icon).map(SharedString::from),
        }
    }
}

pub fn icon(icon: impl Into<Glyph>, size: f32, color: Hsla) -> Svg {
    svg()
        .path(icon.into().path)
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// A symbol of the system.
#[derive(Clone)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) struct Symbol {
    pub picture: Arc<RenderImage>,
    pub size: Size<Pixels>,
    /// The part of it that takes room beside a label.
    pub width: Pixels,
    /// Its room in a push button that has no label.
    pub alone: Pixels,
    /// How far it is moved to have its middle in that of a line.
    pub shift: Point<Pixels>,
}

/// Where an icon is. The system has a size of its symbols for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Spot {
    Menu,
    Button,
    /// A row of a list.
    List,
    Bar,
    /// Over the name of a tab in a header.
    Tab,
    /// Over the title of a view that is empty.
    Empty,
    /// In a search field, and in a small one.
    Field,
    SmallField,
}

impl Spot {
    /// The side of an icon of [`Icon`] that is as large as the symbols there.
    fn side(self) -> f32 {
        match self {
            Self::Menu => 13.,
            Self::Button => 14.,
            Self::List => 18.,
            Self::Bar => 19.,
            Self::Tab => 24.,
            Self::Empty => 44.,
            Self::Field => 14.5,
            Self::SmallField => 12.,
        }
    }
}

/// Whether the symbols of the system stand in for the icons.
pub(crate) fn has_symbols() -> bool {
    if cfg!(not(target_os = "macos")) {
        return false;
    }
    static ASKED: OnceLock<bool> = OnceLock::new();
    // Asked for each icon of each frame.
    !*ASKED.get_or_init(|| is_drawn("LAMINA_ICONS"))
}

/// The icon of a control: the symbol of the system where it has one, else the
/// file.
pub(crate) fn mark(glyph: Glyph, spot: Spot, color: Hsla, window: &Window) -> Mark {
    let symbol = glyph
        .symbol
        .as_ref()
        .filter(|_| has_symbols())
        .and_then(|name| crate::platform::symbol::draw(name, spot, color, window.scale_factor()));
    let alone = symbol.as_ref().map(|it| it.alone);
    let element = match symbol {
        Some(symbol) => div()
            .flex()
            .flex_none()
            .justify_center()
            .w(symbol.width)
            .child(
                img(symbol.picture)
                    .flex_none()
                    .relative()
                    .left(symbol.shift.x)
                    .top(symbol.shift.y)
                    .w(symbol.size.width)
                    .h(symbol.size.height),
            )
            .into_any_element(),
        None => icon(glyph, spot.side(), color).into_any_element(),
    };
    Mark { element, alone }
}

pub(crate) struct Mark {
    pub element: AnyElement,
    alone: Option<Pixels>,
}

impl Mark {
    /// The room between the icon and a label beside it in a button: that of
    /// SwiftUI. A button of AppKit alone has 2 points, which looks crammed.
    /// The icons of a file have some of it in them.
    pub fn gap(&self) -> f32 {
        if self.alone.is_some() { 8. } else { 6. }
    }

    /// What the icon of a file lacks beside a symbol, which has some room of
    /// its own.
    pub fn lack(&self) -> f32 {
        if self.alone.is_some() { 0. } else { 2.5 }
    }

    /// The icon in the room that it has in a button without a label.
    pub fn alone(self) -> AnyElement {
        match self.alone {
            Some(width) => div()
                .flex()
                .flex_none()
                .justify_center()
                .w(width)
                .child(self.element)
                .into_any_element(),
            None => self.element,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct App;

    impl AssetSource for App {
        fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
            match path {
                "app/lock.svg" => Ok(Some(b"<svg/>".into())),
                _ => Err(std::io::Error::other("no such asset").into()),
            }
        }

        fn list(&self, _: &str) -> Result<Vec<SharedString>> {
            Ok(vec!["app/lock.svg".into()])
        }
    }

    #[test]
    fn an_app_adds_its_icons() {
        let assets = Icons.and(App);
        assert!(assets.load("app/lock.svg").unwrap().is_some());
        assert!(assets.load(&Icon::Car.path()).unwrap().is_some());
        assert!(assets.load(&Icon::Plus.path()).unwrap().is_some());
        assert!(assets.load("app/key.svg").is_err());
    }

    #[test]
    fn a_filled_icon_has_no_empty_shape() {
        let glyph = Glyph::from(Icon::Pause).filled();
        assert_eq!(glyph.symbol.as_deref(), Some("pause.fill"));
        for file in [Icons.load(&glyph.path), Icons.and(App).load(&glyph.path)] {
            let file = String::from_utf8(file.unwrap().unwrap().into_owned()).unwrap();
            assert!(file.contains("<rect") && !file.contains(r#"fill="none""#));
        }
        let own = Glyph::new("app/lock.svg").filled();
        assert!(Icons.and(App).load(&own.path).unwrap().is_some());
    }
}
