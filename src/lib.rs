//! Controls, colours, icons and menus of a desktop window.
//!
//! The controls look as AppKit draws them on macOS 26 and work the same on
//! Linux. Each is a GPUI element that takes what it shows and what it does;
//! none keeps a value of its own.
//!
//! An app calls [`init`] once and serves [`icons::Icons`] as its assets. It
//! brings its own colours with [`set_look`] and its own icons with [`Glyph`].

pub mod alert;
pub mod baseline;
pub mod button;
pub mod capsule;
pub mod control;
mod drawn;
pub mod form;
pub mod group;
pub mod header;
pub mod icons;
pub mod list;
pub mod menu;
pub mod menu_bar;
pub mod message;
mod motion;
pub mod notice;
pub mod platform;
pub mod popover;
pub mod progress;
mod scroll;
pub mod search;
pub mod sheet;
pub mod sign;
pub mod slider;
pub mod spinner;
mod stay;
pub mod switch;
pub mod text;
pub mod theme;
pub mod window_controls;
pub mod window_frames;
pub mod words;

// `gpui-kit` takes any later release; this dependency holds the one it is
// tested with.
use gpui as _;

pub use alert::Alert;
pub use button::{Button, IconButton, LinkButton};
pub use capsule::{Capsule, CapsuleButton};
pub use drawn::draw_all;
pub use form::{
    Checkbox, Choice, PopupButton, Radio, RadioGroup, Segmented, Stepper, TextArea, TextField,
};
pub use group::{Group, Row};
pub use header::{Header, HeaderButton, HeaderPanel, HeaderSearch, HeaderTab, HeaderTitle};
pub use icons::{Glyph, Icon, icon};
pub use list::ListRow;
pub use menu::{Entry, MenuButton, MenuHandle};
pub use message::{Floating, Message};
pub use notice::Notice;
pub use popover::Popover;
pub use progress::ProgressBar;
pub use search::SearchField;
pub use sheet::Sheet;
pub use sign::{Badge, StatusDot, Tone};
pub use slider::Slider;
pub use spinner::spinner;
pub use switch::{PathField, Switch};
pub use text::{Tooltip, section_label};
pub use theme::{Look, Mode, Palette, Theme, palette, set_look, theme};
pub use window_controls::WindowControls;
pub use window_frames::WindowFrames;
pub use words::{Words, set_words};

/// Prepares the toolkit and the theme. Call it before a window opens.
pub fn init(cx: &mut gpui_kit::App) {
    gpui_kit::init(cx);
    theme::follow(cx.window_appearance(), cx);
}
