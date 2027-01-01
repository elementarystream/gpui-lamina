//! Controls, colours, icons and menus of a desktop window.
//!
//! The controls look as AppKit draws them on macOS 26 and work the same on
//! Linux. Each is a GPUI element that takes what it shows and what it does;
//! none keeps a value of its own.
//!
//! An app calls [`init`] once and serves [`icons::Icons`] as its assets. It
//! brings its own colours with [`set_look`] and its own icons with [`Glyph`].
//!
//! # The font
//!
//! The font is that of the system. An app names another one that the computer has
//! with [`set_font`], such as Segoe UI, which Windows does not have as its own
//! in every language:
//!
//! ```no_run
//! # fn start(cx: &mut gpui_kit::App) {
//! gpui_lamina::init(cx);
//! if cfg!(windows) {
//!     gpui_lamina::set_font("Segoe UI", cx);
//! }
//! # }
//! ```
//!
//! A feature of the crate brings one to an app on Windows and Linux; macOS keeps
//! its own:
//!
//! - `pretendard`: Pretendard, also with Korean. It makes the app 6.7 MB larger.
//! - `pretendard-std`: Pretendard Std, for an app without Korean, 0.9 MB. A
//!   letter that it lacks comes from a font of the system.
//!
//! An app with one of them must ship the license of the font, which is
//! `LICENSE-PRETENDARD` in the crate of the font.
//!
//! # UI tests of an app
//!
//! With the feature `test-support` of `gpui-kit`, a test finds each control by
//! the id that the app gave it. Call [`draw_all`] before the first window, so
//! that nothing is left to the system, and `App::set_reduce_motion`, so that
//! what floats is there and gone at once. The parts of a control have these
//! ids:
//!
//! - a button of a [`RadioGroup`], a [`Segmented`] or a [`WindowControls`]:
//!   `(id, index)`;
//! - the arrows of a [`Stepper`]: `(id, 0)` for less, `(id, 1)` for more;
//! - the button of a [`PathField`]: `("choose", input.entity_id())`; the one that
//!   clears a [`SearchField`]: `("clear", input.entity_id())`; a field that is
//!   disabled: `("fixed", input.entity_id())`;
//! - a menu: `("menu", level)`, where a submenu is a level further, and in it
//!   each row by its `index`, notes and separators counted;
//! - a [`Sheet`]: `"sheet"`; a button of an [`Alert`]: `("alert-button", index)`
//!   where the first is 0, the one that cancels 1, and the others follow;
//! - in a [`Header`]: a button by its own id, `"header-title"`,
//!   `"header-tab-<id>"`, the panel `"panel"`, and where it is drawn also
//!   `"header-more"` for what has no room and `"header-search"`; its
//!   [`HeaderSegments`] have their own ids, too;
//! - in a [`Split`] with that id: `"<id>-edge"` between the two parts, and
//!   `"sidebar-toggle"` where it is drawn;
//! - in a [`Table`] with that id: `(id, index)` for the title of a column, and
//!   `"<id>-row-<index>"` for a row that is seen;
//! - the button that removes a [`GraphRow`]: `"<id>-remove"`.

pub mod alert;
mod around;
pub mod baseline;
pub mod button;
pub mod capsule;
pub mod control;
mod drawn;
pub mod figure;
pub mod form;
pub mod graph;
pub mod group;
pub mod header;
pub mod icons;
pub mod list;
pub mod menu;
pub mod menu_bar;
pub mod message;
mod motion;
pub mod notice;
pub mod placeholder;
pub mod platform;
pub mod popover;
pub mod progress;
mod scroll;
pub mod search;
pub mod selection;
pub mod sheet;
pub mod sign;
pub mod slider;
pub mod spinner;
pub mod split;
mod stay;
pub mod switch;
pub mod table;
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
pub use control::{TabStops, set_tab_stops, tabs_to_all, window_area};
pub use drawn::draw_all;
pub use figure::{Figure, Share};
pub use form::{
    Checkbox, Choice, PopupButton, Radio, RadioGroup, Segmented, Stepper, TextArea, TextField,
};
pub use graph::{Graph, GraphRow, Moment, Plot, Sparkline};
pub use group::{Group, Row};
pub use header::{
    Header, HeaderButton, HeaderPanel, HeaderSearch, HeaderSegments, HeaderTab, HeaderTitle,
};
pub use icons::{Glyph, Icon, icon};
pub use list::ListRow;
pub use menu::{Entry, MenuButton, MenuHandle};
pub use message::{Floating, Message};
pub use notice::Notice;
pub use placeholder::Placeholder;
pub use popover::Popover;
pub use progress::ProgressBar;
pub use search::SearchField;
pub use selection::Selection;
pub use sheet::Sheet;
pub use sign::{Badge, StatusDot, Tone};
pub use slider::Slider;
pub use spinner::{Spinner, spinner};
pub use split::{Card, Room, Split};
pub use switch::{PathField, Switch};
pub use table::Table;
pub use text::{Tooltip, section_label};
pub use theme::{Look, Mode, Palette, Theme, palette, set_font, set_look, theme};
pub use window_controls::WindowControls;
pub use window_frames::WindowFrames;
pub use words::{Words, set_words};

/// Prepares the toolkit and the theme. Call it before a window opens.
pub fn init(cx: &mut gpui_kit::App) {
    gpui_kit::init(cx);
    theme::bring_font(cx);
    theme::follow(cx.window_appearance(), cx);
}
