//! How what floats over a window comes and goes. The curves are those of macOS
//! 26: each was taken from its own menus, popovers, alerts and toolbars frame
//! by frame, and fitted. Where the user or a test wants no motion
//! ([`App::reduce_motion`]), everything is in its place at once.

use gpui_kit::{App, Window};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A spring that is let go at 0 and rests at 1: how fast it swings, and how
/// much it is held back. Below 1 it goes too far and comes back.
struct Spring(f32, f32);

impl Spring {
    fn at(&self, seconds: f32) -> f32 {
        let Self(speed, held) = *self;
        let (t, fall) = (seconds.max(0.), held * speed);
        let gone = (-fall * t).exp();
        let turn = speed * (1. - held * held).abs().sqrt();
        let left = match held {
            it if it < 1. => (turn * t).cos() + fall / turn * (turn * t).sin(),
            it if it > 1. => (turn * t).cosh() + fall / turn * (turn * t).sinh(),
            _ => 1. + fall * t,
        };
        1. - gone * left
    }
}

/// The curve of a `CAMediaTimingFunction` with those two points.
struct Bezier([f32; 4]);

impl Bezier {
    fn at(&self, part: f32) -> f32 {
        let [x1, y1, x2, y2] = self.0;
        let along = |a: f32, b: f32, u: f32| {
            let v = 1. - u;
            3. * v * v * u * a + 3. * v * u * u * b + u * u * u
        };
        if part <= 0. || part >= 1. {
            return part.clamp(0., 1.);
        }
        // `x` grows with `u`, so halves find it.
        let (mut low, mut high) = (0., 1.);
        for _ in 0..20 {
            let middle = (low + high) / 2.;
            match along(x1, x2, middle) < part {
                true => low = middle,
                false => high = middle,
            }
        }
        along(y1, y2, (low + high) / 2.)
    }
}

fn seconds(millis: f32) -> Duration {
    Duration::from_secs_f32(millis / 1000.)
}

/// How far `since` is on a way that takes so many milliseconds.
fn part(since: Duration, millis: f32) -> f32 {
    (since.as_secs_f32() * 1000. / millis).min(1.)
}

/// A way that begins and ends gently, half of a swing.
fn swing(part: f32) -> f32 {
    (1. - (std::f32::consts::PI * part).cos()) / 2.
}

/// How something that floats looks on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub scale: f32,
    pub opacity: f32,
    /// How much of the veil is there.
    pub veil: f32,
    /// How far above its place it is.
    pub up: f32,
}

impl Look {
    pub const STILL: Self = Self {
        scale: 1.,
        opacity: 1.,
        veil: 1.,
        up: 0.,
    };

    pub fn is_still(&self) -> bool {
        *self == Self::STILL
    }
}

impl Default for Look {
    fn default() -> Self {
        Self::STILL
    }
}

/// What comes and goes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    /// Grows out of the tip of its arrow and goes back there.
    Popover,
    /// Grows round its middle.
    Alert,
    /// Comes down to its place.
    Sheet,
}

impl Kind {
    /// No scale on the way is above this one.
    pub const LARGEST: f32 = 1.03;
    /// How long a sheet takes, either way, and how far it goes. It has no other
    /// distance in a large window or for a high sheet.
    const SHEET: f32 = 250.;
    const DOWN: f32 = 32.;

    fn comes_for(self) -> Duration {
        seconds(match self {
            Self::Popover => 500.,
            Self::Alert => 240.,
            Self::Sheet => Self::SHEET,
        })
    }

    fn goes_for(self) -> Duration {
        seconds(match self {
            Self::Popover => 270.,
            Self::Alert => 260.,
            Self::Sheet => Self::SHEET,
        })
    }

    fn comes(self, since: Duration) -> Look {
        /// The scale that an alert starts from, and its largest one.
        const SMALL: f32 = 0.9;
        const LARGE: f32 = 1.02;
        const GROWS: f32 = 135.;
        if since >= self.comes_for() {
            return Look::STILL;
        }
        match self {
            Self::Popover => {
                let scale = Spring(19.34, 0.79).at(since.as_secs_f32());
                Look {
                    scale,
                    opacity: scale.min(1.),
                    ..Look::STILL
                }
            }
            Self::Alert => {
                let grown = part(since, GROWS);
                let scale = match grown < 1. {
                    true => SMALL + (LARGE - SMALL) * Bezier([0., 0.08, 0.5, -0.05]).at(grown),
                    false => {
                        let back = part(since - seconds(GROWS), 83.);
                        LARGE + (1. - LARGE) * back
                    }
                };
                Look {
                    scale,
                    opacity: part(since, 130.),
                    veil: part(since, 240.),
                    up: 0.,
                }
            }
            Self::Sheet => {
                let way = part(since, Self::SHEET);
                Look {
                    opacity: part(since, 130.),
                    veil: way,
                    up: Self::DOWN * (1. - swing(way)),
                    ..Look::STILL
                }
            }
        }
    }

    fn goes(self, since: Duration) -> Look {
        match self {
            Self::Popover => {
                let left = 1. - Spring(18., 0.85).at(since.as_secs_f32());
                Look {
                    scale: left.max(0.),
                    opacity: left.clamp(0., 1.),
                    ..Look::STILL
                }
            }
            Self::Alert => {
                let left = 1. - part(since, 260.);
                Look {
                    scale: 0.9 + 0.1 * left,
                    opacity: left,
                    veil: left,
                    up: 0.,
                }
            }
            Self::Sheet => {
                let way = part(since, Self::SHEET);
                Look {
                    opacity: 1. - way,
                    veil: 1. - way,
                    up: Self::DOWN * swing(way),
                    ..Look::STILL
                }
            }
        }
    }
}

/// When something that floats came, and when it began to go.
#[derive(Default)]
pub(crate) struct Stage {
    came: Cell<Option<Instant>>,
    goes: Cell<Option<Instant>>,
}

impl Stage {
    /// How it looks in this frame. To be called in each one that shows it.
    pub fn look(&self, kind: Kind, window: &Window, cx: &App) -> Look {
        // It may begin to go before it is all there.
        let (comes, goes) = self.looks(Instant::now(), kind, window, cx);
        Look {
            scale: comes.scale * goes.scale,
            opacity: comes.opacity * goes.opacity,
            veil: comes.veil * goes.veil,
            up: comes.up.max(goes.up),
        }
    }

    /// As [`Self::look`] for what is in a frame of the system that came at
    /// that time. It goes in place: it only fades, also while it still grows.
    /// With it is how much of the frame is left.
    pub fn look_in_place(
        &self,
        came: Instant,
        kind: Kind,
        window: &Window,
        cx: &App,
    ) -> (Look, f32) {
        let (comes, goes) = self.looks(came, kind, window, cx);
        let look = Look {
            opacity: comes.opacity * goes.opacity,
            ..comes
        };
        (look, goes.opacity)
    }

    /// On its way here, and on its way out. `came` counts in the first frame.
    fn looks(&self, came: Instant, kind: Kind, window: &Window, cx: &App) -> (Look, Look) {
        if cx.reduce_motion() {
            return (Look::STILL, Look::STILL);
        }
        let now = Instant::now();
        let came = self.came.get().unwrap_or(came);
        self.came.set(Some(came));
        if self.goes() || now - came < kind.comes_for() {
            window.request_animation_frame();
        }
        let goes = self.goes.get().map(|it| kind.goes(now - it));
        (kind.comes(now - came), goes.unwrap_or(Look::STILL))
    }

    /// Begins anew, for what is still there after it went.
    pub fn reset(&self) {
        self.came.set(None);
        self.goes.set(None);
    }

    pub fn goes(&self) -> bool {
        self.goes.get().is_some()
    }

    /// Notes that it goes, which only the first call does.
    pub fn go(&self, window: &mut Window) -> bool {
        if self.goes() {
            return false;
        }
        self.goes.set(Some(Instant::now()));
        window.refresh();
        true
    }

    /// Lets it go, and then does `then`. Only the first call does so.
    pub fn leave(
        &self,
        kind: Kind,
        window: &mut Window,
        cx: &mut App,
        then: impl FnOnce(&mut Window, &mut App) + 'static,
    ) {
        if !self.go(window) {
            return;
        }
        if cx.reduce_motion() {
            window.defer(cx, then);
            return;
        }
        window
            .spawn(cx, async move |cx| {
                cx.background_executor().timer(kind.goes_for()).await;
                // The window may be gone.
                cx.update(then).ok();
            })
            .detach();
    }
}

pub(crate) type Close = Rc<dyn Fn(&mut Window, &mut App)>;

/// Does `close` once what is on the `stage` went. Something else may be there
/// by then, and `close` is not for that.
pub(crate) fn gently(
    stage: &Rc<Stage>,
    kind: Kind,
    first: impl Fn(&mut Window, &mut App) + 'static,
    close: Close,
) -> Close {
    let stage = Rc::downgrade(stage);
    Rc::new(move |window, cx| {
        let Some(here) = stage.upgrade().filter(|it| !it.goes()) else {
            return;
        };
        first(window, cx);
        let (stage, close) = (stage.clone(), close.clone());
        here.leave(kind, window, cx, move |window, cx| {
            if stage.strong_count() > 0 {
                close(window, cx);
            }
        });
    })
}

/// How a menu goes. One that opens is there at once.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fade {
    since: Instant,
    /// Whether an entry was chosen, which goes out for a moment before.
    chosen: bool,
}

impl Fade {
    const BLINK: f32 = 60.;
    const LENGTH: f32 = 240.;
    /// How long a menu goes after a choice.
    pub const CHOICE: Duration = Duration::from_millis(360);

    pub fn new(chosen: bool) -> Self {
        Self {
            since: Instant::now(),
            chosen,
        }
    }

    /// The opacity of the menu and whether the entry is lit, until it is gone.
    pub fn look(&self) -> Option<(f32, bool)> {
        self.at(self.since.elapsed())
    }

    fn at(&self, since: Duration) -> Option<(f32, bool)> {
        let waits = seconds(if self.chosen { 2. * Self::BLINK } else { 0. });
        let gone = part(since.saturating_sub(waits), Self::LENGTH);
        let is_lit = !self.chosen || since >= seconds(Self::BLINK);
        let opacity = 1. - Bezier([0.241, 0.136, 0.248, 1.02]).at(gone).min(1.);
        (gone < 1.).then_some((opacity, is_lit))
    }
}

/// How much is left of a scroll bar that hides itself, since the last move.
pub(crate) fn bar_left(since: Duration) -> f32 {
    const STAYS: f32 = 525.;
    const GOES: f32 = 220.;
    1. - swing(part(since.saturating_sub(seconds(STAYS)), GOES))
}

/// How much is left of the room of a button that went out of a capsule.
pub(crate) fn room_left(since: Duration) -> Option<f32> {
    const LENGTH: f32 = 250.;
    let left = 1. - Spring(34.3, 1.1).at(since.as_secs_f32());
    (since < seconds(LENGTH)).then_some(left)
}

/// How long a sidebar goes or comes, in thousandths of a second.
const SLIDE: f32 = 250.;

/// How far a sidebar has gone or come.
pub(crate) fn slid(since: Duration) -> f32 {
    swing(part(since, SLIDE))
}

/// When a sidebar was that far: [`slid`] the other way round.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn slid_at(way: f32) -> Duration {
    let part = (1. - 2. * way.clamp(0., 1.)).acos() / std::f32::consts::PI;
    Duration::from_secs_f32(part * SLIDE / 1000.)
}

/// How far a search field of a header has opened or closed.
pub(crate) fn unfolded(since: Duration) -> f32 {
    const LENGTH: f32 = 200.;
    Bezier([0.3, 0.5, 0.3, 1.]).at(part(since, LENGTH))
}

/// What a press does to the knob of a switch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Lens {
    /// How far it has grown out of the switch.
    pub grown: f32,
    /// How much it lets through.
    pub clear: f32,
    /// How much of the ring of glass is there.
    pub ring: f32,
}

impl Lens {
    /// How long it goes on after the switch was let go.
    pub const GOES: Duration = Duration::from_millis(300);
    /// How long it takes to come.
    pub const COMES: Duration = Duration::from_millis(240);

    /// `held` is how long the switch was held down, if it was let go, and
    /// `from` how the lens of the press before looked when this one came.
    pub fn at(since: Duration, held: Option<Duration>, from: Self) -> Self {
        let millis = |it: Duration| it.as_secs_f32() * 1000.;
        let way = |at: f32, from: f32, length: f32| ((at - from) / length).clamp(0., 1.);
        let on = |from: f32, part: f32| from + (1. - from) * part;
        let comes = |at: f32| Self {
            grown: on(from.grown, swing(way(at, 40., 200.))),
            clear: on(from.clear, way(at, 40., 100.)),
            ring: on(from.ring, way(at, 140., 90.)),
        };
        let now = millis(since);
        let Some(held) = held.map(millis) else {
            return comes(now);
        };
        let gone = now - held;
        // After a short click it still grows for a moment, but not far.
        let most = comes(now.min(held + 35.));
        let part = on(from.clear, 0.4 + 0.6 * way(held, 60., 60.));
        Self {
            grown: most.grown * (1. - swing(way(gone, 65., 235.))),
            clear: most.clear * part * (1. - way(gone, 100., 190.)),
            ring: most.ring * (1. - way(gone, 80., 80.)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame of a display with 60 of them in a second.
    fn frame(number: f32) -> Duration {
        seconds(number * 1000. / 60.)
    }

    /// `at` in frame after frame from `first` on, beside what the system had.
    fn follows(system: &[f32], first: f32, off: f32, at: impl Fn(Duration) -> f32) {
        for (number, system) in system.iter().enumerate() {
            let own = at(frame(first + number as f32));
            let difference = (own - system).abs();
            assert!(difference < off, "frame {number}: {own}, not {system}");
        }
    }

    #[test]
    fn a_popover_comes_as_that_of_the_system() {
        let system = [
            0.024, 0.116, 0.243, 0.381, 0.514, 0.633, 0.734, 0.816, 0.879, 0.927, 0.961, 0.985,
        ];
        follows(&system, 0.75, 0.01, |it| Kind::Popover.comes(it).opacity);
        // It is larger for a while, as one of 266 points that has 272.
        let largest = Kind::Popover.comes(frame(16.)).scale;
        assert!((1.012..1.024).contains(&largest), "{largest}");
        assert!(largest < Kind::LARGEST);
        assert!(Kind::Popover.comes(frame(31.)).is_still());
    }

    #[test]
    fn a_popover_goes_as_that_of_the_system() {
        let system = [
            0.969, 0.883, 0.769, 0.648, 0.529, 0.421, 0.327, 0.248, 0.183, 0.131, 0.09, 0.06,
            0.037, 0.021, 0.01,
        ];
        follows(&system, 0.9, 0.01, |it| Kind::Popover.goes(it).opacity);
    }

    #[test]
    fn an_alert_comes_and_goes_as_that_of_the_system() {
        let scale = [
            0.901, 0.907, 0.912, 0.921, 0.9325, 0.9476, 0.966, 0.989, 1.0175, 1.0136, 1.009, 1.006,
            1.002, 1.,
        ];
        follows(&scale, 0., 0.004, |it| Kind::Alert.comes(it).scale);
        let opacity = [0.161, 0.289, 0.418, 0.546, 0.674, 0.802, 0.93, 1.];
        follows(&opacity, 1.25, 0.01, |it| Kind::Alert.comes(it).opacity);
        let opacity = [
            0.921, 0.857, 0.793, 0.729, 0.665, 0.601, 0.537, 0.473, 0.409,
        ];
        follows(&opacity, 1.23, 0.01, |it| Kind::Alert.goes(it).opacity);
        assert!(Kind::Alert.comes(frame(15.)).is_still());
    }

    #[test]
    fn a_sheet_comes_and_goes_as_that_of_the_system() {
        // How far down it was, of its 32 points.
        let system = [
            0., 1., 3., 5., 7., 10., 13., 17., 20., 23., 25., 28., 30., 31.,
        ];
        follows(&system, 0.6, 1., |it| 32. - Kind::Sheet.comes(it).up);
        let system = [31., 28., 25., 23., 19., 16., 13., 10., 7., 5., 2., 1., 0.];
        follows(&system, 2.4, 1.2, |it| 32. - Kind::Sheet.goes(it).up);
        assert!(Kind::Sheet.comes(frame(8.)).opacity == 1.);
        assert!(Kind::Sheet.comes(frame(15.)).is_still());
    }

    #[test]
    fn a_menu_goes_as_that_of_the_system() {
        let system = [
            0.861, 0.712, 0.553, 0.416, 0.305, 0.219, 0.152, 0.101, 0.063, 0.036, 0.017, 0.005,
        ];
        let fade = Fade::new(false);
        let opacity = |it| fade.at(it).map_or(0., |it| it.0);
        follows(&system, 1.65, 0.005, opacity);
        let chosen = Fade::new(true);
        let lit = |millis| chosen.at(seconds(millis)).unwrap();
        assert_eq!([lit(30.), lit(90.)], [(1., false), (1., true)]);
        assert!(lit(200.).0 < 1.);
        assert_eq!(chosen.at(Fade::CHOICE), None);
    }

    #[test]
    fn a_scroll_bar_goes_as_that_of_the_system() {
        // Of a knob that takes 116 from the white under it.
        let left = |millis| bar_left(seconds(millis)) * 116.;
        for (millis, system) in [(540.8, 113.), (557.4, 107.), (574.1, 99.), (640.8, 53.)] {
            let own = left(millis);
            assert!((own - system).abs() < 4., "{millis}: {own}, not {system}");
        }
        assert_eq!([left(500.), left(746.)], [116., 0.]);
    }

    #[test]
    fn the_knob_of_a_switch_grows_as_that_of_the_system() {
        // Its width, of 32 points at rest and 50 when it is a lens.
        let width = |at, held: Option<f32>| {
            32. + 18. * Lens::at(seconds(at), held.map(seconds), Lens::default()).grown
        };
        let system = [
            (100., None, 36.),
            (160., None, 43.),
            (220., None, 49.),
            (300., None, 50.),
            (120., Some(60.), 36.),
            (260., Some(60.), 33.),
            (1020., Some(900.), 47.),
            (1080., Some(900.), 42.),
            (1160., Some(900.), 34.5),
        ];
        for (at, held, system) in system {
            let own = width(at, held);
            assert!((own - system).abs() < 1.5, "{at}: {own}, not {system}");
        }
        let held = seconds(900.);
        assert_eq!(
            Lens::at(held + Lens::GOES, Some(held), Lens::default()),
            Lens::default()
        );
    }

    #[test]
    fn a_spring_ends_where_it_rests() {
        for held in [0.79, 1., 1.1] {
            let spring = Spring(20., held);
            assert_eq!(spring.at(0.), 0.);
            assert!((spring.at(1.) - 1.).abs() < 1e-3);
        }
    }

    #[test]
    fn a_sidebar_slides_as_that_of_the_system() {
        // Of a way of 296 points.
        let system = [
            8., 21., 39., 63., 92., 124., 158., 191., 222., 248., 268., 283., 292., 296.,
        ];
        let system = system.map(|it: f32| it / 296.);
        follows(&system, 1.7, 0.03, slid);
        for way in [0., 0.1, 0.5, 0.9, 1.] {
            assert!((slid(slid_at(way)) - way).abs() < 0.001);
        }
    }

    #[test]
    fn a_search_field_opens_as_that_of_the_system() {
        let system = [
            38., 76., 111., 139., 160., 175., 186., 194., 199., 202., 203.,
        ];
        let system = system.map(|it: f32| it / 203.);
        follows(&system, 1.25, 0.02, unfolded);
    }
}
