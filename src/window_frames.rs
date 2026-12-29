//! Where the windows of an app were, for the next time that they open.
//!
//! Each window has a name, and its frame is kept once for each display that it
//! was on. A window opens on the display where it was last. Without that one, it
//! opens on the last one of those that are still connected.
//!
//! ```no_run
//! use gpui_kit::{App, AppContext as _, Render, WindowOptions};
//! use gpui_lamina::WindowFrames;
//!
//! fn open<V: Render>(
//!     frames: &WindowFrames,
//!     view: impl FnOnce(&mut App) -> V + 'static,
//!     cx: &mut App,
//! ) {
//!     // The frame for the first time goes here.
//!     let mut options = WindowOptions::default();
//!     frames.place("main", &mut options, cx);
//!     let frames = frames.clone();
//!     gpui_kit::open_window(options, cx, move |window, cx| {
//!         frames.follow("main", window, cx);
//!         let view = view(cx);
//!         cx.new(|_| view)
//!     })
//!     .detach();
//! }
//! ```

use gpui_kit::{
    App, AppContext as _, Bounds, Context, Entity, Pixels, Point, Size, Task, Window, WindowBounds,
    WindowId, WindowOptions, point, px, size,
};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use std::{fs, io};

/// How many displays a window remembers.
const DISPLAYS: usize = 8;
/// How much of the top of a window stays on the display, to move it there.
const GRIP: Size<Pixels> = size(px(120.), px(40.));
/// How long a window has to keep still before its frame is written down.
const PAUSE: Duration = Duration::from_millis(300);
/// The toolkit opens a window this much to the right of its place on X11.
/// Wayland lets no window choose its place.
const SHIFT: Pixels = px(if cfg!(target_os = "linux") { 2. } else { 0. });

/// The frames of the windows of an app, in a file of their own.
///
/// It is a handle, and its clones share the frames. An app has one for a file.
#[derive(Clone)]
pub struct WindowFrames(Rc<Inner>);

struct Inner {
    file: Option<PathBuf>,
    kept: RefCell<Kept>,
    is_saved: Cell<bool>,
    followed: RefCell<HashMap<WindowId, Entity<Follower>>>,
}

impl WindowFrames {
    /// The frames in `file`, which are written there again as the windows move,
    /// and at the latest when the app quits. There are none when the file is
    /// missing or damaged.
    pub fn open(file: impl Into<PathBuf>, cx: &mut App) -> Self {
        let file = file.into();
        let kept = Kept::read(&file);
        Self::new(Some(file), kept, cx)
    }

    /// Frames that last as long as the app runs, for a test or a trial.
    pub fn in_memory(cx: &mut App) -> Self {
        Self::new(None, Kept::default(), cx)
    }

    fn new(file: Option<PathBuf>, kept: Kept, cx: &mut App) -> Self {
        let this = Self(Rc::new(Inner {
            file,
            kept: RefCell::new(kept),
            is_saved: Cell::new(true),
            followed: RefCell::default(),
        }));
        let frames = this.clone();
        cx.on_window_closed(move |cx, window| {
            let follower = frames.0.followed.borrow_mut().remove(&window);
            if let Some(follower) = follower {
                frames.settle([follower], cx);
            }
        })
        .detach();
        let frames = this.clone();
        cx.on_app_quit(move |cx| {
            let followed = std::mem::take(&mut *frames.0.followed.borrow_mut());
            frames.settle(followed.into_values(), cx);
            async {}
        })
        .detach();
        this
    }

    /// Lets the window `name` open where it was, with `options` that are ready
    /// otherwise. They stay as they are if nothing is known about it.
    ///
    /// The window keeps to the size of the display and to its own least size,
    /// and its title bar stays in reach. One that cannot be resized only gets
    /// its place back.
    pub fn place(&self, name: &str, options: &mut WindowOptions, cx: &App) {
        let displays = cx.displays();
        let known = displays.iter().map(|it| Display {
            name: name_of(&**it),
            origin: it.bounds().origin,
            visible: it.visible_bounds(),
        });
        let known: Vec<_> = known.collect();
        let kept = self.0.kept.borrow();
        let Some((at, frame, state)) = kept.find(name, &known) else {
            return;
        };
        let visible = known[at].visible;
        let mut frame = match (options.is_resizable, options.window_bounds) {
            (true, _) => shrink(frame, visible, options.window_min_size),
            (false, Some(own)) => Bounds::new(frame.origin, own.get_bounds().size),
            (false, None) => frame,
        };
        frame.origin = reach(frame, visible);
        frame.origin.x -= SHIFT;
        options.display_id = Some(displays[at].id());
        options.window_bounds = Some(match state {
            State::Maximized if options.is_resizable => WindowBounds::Maximized(frame),
            State::FullScreen if options.is_resizable => WindowBounds::Fullscreen(frame),
            _ => WindowBounds::Windowed(frame),
        });
    }

    /// Remembers the frame of `window` as `name` from now on. Of several
    /// windows with one name, the one that moved last counts.
    pub fn follow(&self, name: impl Into<String>, window: &mut Window, cx: &mut App) {
        let (frames, name) = (self.clone(), name.into());
        let follower = cx.new(|cx| {
            cx.observe_window_bounds(window, Follower::moved).detach();
            // The toolkit learns of another display after the window moved there.
            cx.observe_window_display(window, Follower::moved).detach();
            Follower {
                frames,
                name,
                windowed: Seen::of(window, cx).map(|it| it.frame),
                seen: None,
                wait: None,
            }
        });
        let window = window.window_handle().window_id();
        self.0.followed.borrow_mut().insert(window, follower);
    }

    /// Writes down what changed. That happens by itself too.
    pub fn save(&self) -> io::Result<()> {
        if let Some(file) = &self.0.file
            && !self.0.is_saved.get()
        {
            self.0.kept.borrow().write(file)?;
            self.0.is_saved.set(true);
        }
        Ok(())
    }

    /// Takes in what the last of a window was.
    fn settle(&self, followed: impl IntoIterator<Item = Entity<Follower>>, cx: &mut App) {
        for follower in followed {
            follower.update(cx, |it, _| it.settle());
        }
        self.save_or_tell();
    }

    fn save_or_tell(&self) {
        if let Err(error) = self.save() {
            log::warn!("Cannot remember the frames of the windows: {error}");
        }
    }
}

/// What remembers the frame of one window while it is open.
struct Follower {
    frames: WindowFrames,
    name: String,
    /// The frame to go back to from full screen. The system does not tell it on
    /// X11, and on macOS it counts the title bar.
    windowed: Option<Bounds<Pixels>>,
    /// What is not taken in yet.
    seen: Option<Seen>,
    wait: Option<Task<()>>,
}

impl Follower {
    fn moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The window may be gone before the pause is over.
        self.seen = Seen::of(window, cx);
        // A new wait ends the one before.
        self.wait = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.seen = Seen::of(window, cx);
                this.settle();
                this.frames.save_or_tell();
            });
        }));
    }

    fn settle(&mut self) {
        let Some(mut seen) = self.seen.take() else {
            return;
        };
        match seen.state {
            State::Windowed => self.windowed = Some(seen.frame),
            _ => seen.frame = self.windowed.unwrap_or(seen.frame),
        }
        let inner = &self.frames.0;
        if inner.kept.borrow_mut().note(&self.name, seen) {
            inner.is_saved.set(false);
        }
    }
}

/// How a window is.
struct Seen {
    display: String,
    /// From the corner of the display.
    frame: Bounds<Pixels>,
    state: State,
}

impl Seen {
    /// None while the window is on no display.
    fn of(window: &Window, cx: &App) -> Option<Self> {
        let display = window.display(cx)?;
        let bounds = window.window_bounds();
        let state = match bounds {
            _ if window.is_fullscreen() || window.is_simple_fullscreen() => State::FullScreen,
            WindowBounds::Fullscreen(_) => State::FullScreen,
            WindowBounds::Maximized(_) => State::Maximized,
            WindowBounds::Windowed(_) => State::Windowed,
        };
        let mut frame = bounds.get_bounds();
        frame.origin -= display.bounds().origin;
        // A window opens with the size of its contents. On macOS the title bar of
        // the system comes on top of it, and the toolkit counts that here.
        if cfg!(target_os = "macos") && state == State::Windowed {
            frame.size = window.viewport_size();
        }
        Some(Self {
            display: name_of(&*display),
            frame,
            state,
        })
    }
}

/// The lasting name of a display. Some systems have none.
fn name_of(display: &dyn gpui_kit::PlatformDisplay) -> String {
    display
        .uuid()
        .map_or_else(|_| "unknown".to_owned(), |it| it.to_string())
}

/// A display that is connected.
struct Display {
    name: String,
    origin: Point<Pixels>,
    /// What it has for windows.
    visible: Bounds<Pixels>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum State {
    #[default]
    Windowed,
    Maximized,
    FullScreen,
}

/// The frame of a window on one display, from the corner of that.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Spot {
    display: String,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

impl Spot {
    fn new(display: String, frame: Bounds<Pixels>) -> Self {
        Self {
            display,
            left: frame.origin.x.into(),
            top: frame.origin.y.into(),
            width: frame.size.width.into(),
            height: frame.size.height.into(),
        }
    }

    fn is_sound(&self) -> bool {
        let all = [self.left, self.top, self.width, self.height];
        all.iter().all(|it| it.is_finite()) && self.width >= 1. && self.height >= 1.
    }

    fn frame(&self) -> Bounds<Pixels> {
        Bounds::new(
            point(px(self.left), px(self.top)),
            size(px(self.width), px(self.height)),
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    state: State,
    /// The last display comes first.
    spots: Vec<Spot>,
}

/// The records of the windows by their names.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
struct Kept(BTreeMap<String, Record>);

impl Kept {
    /// Which display the window `name` opens on, and how. The frame is where the
    /// toolkit counts from.
    fn find(&self, name: &str, displays: &[Display]) -> Option<(usize, Bounds<Pixels>, State)> {
        let record = self.0.get(name)?;
        let sound = record.spots.iter().filter(|it| it.is_sound());
        sound.into_iter().find_map(|spot| {
            let at = displays.iter().position(|it| it.name == spot.display)?;
            Some((at, spot.frame() + displays[at].origin, record.state))
        })
    }

    /// Whether anything changed.
    fn note(&mut self, name: &str, seen: Seen) -> bool {
        let spot = Spot::new(seen.display, seen.frame);
        if !spot.is_sound() {
            return false;
        }
        let record = self.0.entry(name.to_owned()).or_default();
        let before = record.clone();
        record.state = seen.state;
        record.spots.retain(|it| it.display != spot.display);
        record.spots.insert(0, spot);
        record.spots.truncate(DISPLAYS);
        *record != before
    }

    fn read(file: &Path) -> Self {
        let text = fs::read(file).ok();
        text.and_then(|it| serde_json::from_slice(&it).ok())
            .unwrap_or_default()
    }

    /// Puts the whole file in its place at once, since the app may end meanwhile.
    fn write(&self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut part = file.as_os_str().to_owned();
        part.push(format!(".{}", std::process::id()));
        fs::write(&part, serde_json::to_vec_pretty(self)?)?;
        fs::rename(&part, file).inspect_err(|_| {
            let _ = fs::remove_file(&part);
        })
    }
}

/// The frame no larger than the display, unless the window has to be.
fn shrink(
    frame: Bounds<Pixels>,
    visible: Bounds<Pixels>,
    least: Option<Size<Pixels>>,
) -> Bounds<Pixels> {
    let size = frame
        .size
        .min(&visible.size)
        .max(&least.unwrap_or_default());
    Bounds::new(frame.origin, size)
}

/// The nearest place where the title bar can be reached. A window may be partly
/// off the side of the display.
fn reach(frame: Bounds<Pixels>, visible: Bounds<Pixels>) -> Point<Pixels> {
    let grip = GRIP.min(&frame.size).min(&visible.size);
    let left = visible.left() + grip.width - frame.size.width;
    let (right, bottom) = (visible.right() - grip.width, visible.bottom() - grip.height);
    point(
        frame.origin.x.max(left).min(right),
        frame.origin.y.min(bottom).max(visible.top()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(left: f32, top: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(left), px(top)), size(px(width), px(height)))
    }

    fn display(name: &str, left: f32) -> Display {
        Display {
            name: name.to_owned(),
            origin: point(px(left), px(0.)),
            visible: bounds(left, 30., 2560., 1324.),
        }
    }

    fn seen(display: &str, frame: Bounds<Pixels>, state: State) -> Seen {
        Seen {
            display: display.to_owned(),
            frame,
            state,
        }
    }

    #[test]
    fn a_window_opens_on_the_last_display_that_is_there() {
        // As on Windows, where the displays share one space.
        let both = [display("one", 0.), display("two", 2560.)];
        let mut kept = Kept::default();
        assert_eq!(kept.find("main", &both), None);
        let (first, second) = (bounds(10., 40., 900., 600.), bounds(30., 50., 800., 500.));
        assert!(kept.note("main", seen("one", first, State::Windowed)));
        assert!(kept.note("main", seen("two", second, State::Windowed)));
        assert!(!kept.note("main", seen("two", second, State::Windowed)));
        let there = bounds(2590., 50., 800., 500.);
        assert_eq!(kept.find("main", &both), Some((1, there, State::Windowed)));
        let alone = kept.find("main", &both[..1]);
        assert_eq!(alone, Some((0, first, State::Windowed)));
        assert_eq!(kept.find("main", &[display("three", 0.)]), None);
        assert_eq!(kept.find("other", &both), None);
        // Back on the first one.
        assert!(kept.note("main", seen("one", first, State::FullScreen)));
        let back = kept.find("main", &both);
        assert_eq!(back, Some((0, first, State::FullScreen)));
        assert_eq!(kept.0["main"].spots.len(), 2);
    }

    #[test]
    fn only_some_displays_are_kept() {
        let mut kept = Kept::default();
        for number in 0..DISPLAYS + 3 {
            let frame = bounds(0., 40., 900., 600.);
            kept.note("main", seen(&number.to_string(), frame, State::Windowed));
        }
        let spots = &kept.0["main"].spots;
        assert_eq!(spots.len(), DISPLAYS);
        assert_eq!(spots[0].display, (DISPLAYS + 2).to_string());
    }

    #[test]
    fn the_title_bar_stays_in_reach() {
        let visible = bounds(0., 30., 2560., 1324.);
        let reach = |left, top| {
            let place = reach(bounds(left, top, 1000., 700.), visible);
            (f32::from(place.x), f32::from(place.y))
        };
        // Where the user left it, partly off a side.
        assert_eq!(reach(-400., 500.), (-400., 500.));
        assert_eq!(reach(2000., 1300.), (2000., 1300.));
        assert_eq!(reach(-5000., 500.), (-880., 500.));
        assert_eq!(reach(9000., 500.), (2440., 500.));
        assert_eq!(reach(0., -50.), (0., 30.));
        assert_eq!(reach(0., 9000.), (0., 1314.));
    }

    #[test]
    fn a_window_is_no_larger_than_the_display() {
        let visible = bounds(0., 30., 2560., 1324.);
        let large = bounds(5., 30., 5000., 3000.);
        let fits = bounds(5., 30., 2560., 1324.);
        assert_eq!(shrink(large, visible, None), fits);
        // Unless it has to be.
        let least = Some(size(px(3000.), px(400.)));
        assert_eq!(shrink(large, visible, least).size.width, px(3000.));
    }

    #[test]
    fn a_file_keeps_the_frames() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("new/windows.json");
        assert_eq!(Kept::read(&file), Kept::default());
        let mut kept = Kept::default();
        let frame = bounds(1.5, 40., 900., 600.);
        assert!(kept.note("main", seen("one", frame, State::FullScreen)));
        // No window has such a size.
        let broken = bounds(0., 0., f32::NAN, 600.);
        assert!(!kept.note("main", seen("one", broken, State::Windowed)));
        kept.write(&file).unwrap();
        assert_eq!(Kept::read(&file), kept);
        // Nothing else is left in the folder.
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
        fs::write(&file, "{").unwrap();
        assert_eq!(Kept::read(&file), Kept::default());
    }
}
