//! A window with a sidebar that can be made wider, and hidden.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, WindowBounds,
    WindowOptions, div, px, rgb, size as area,
};
use gpui_lamina::icons::Icons;
use gpui_lamina::theme::size;
use gpui_lamina::{
    Entry, Glyph, Header, HeaderButton, HeaderSegments, HeaderTitle, Icon, Mode, Split, menu_bar,
    palette, theme,
};

struct Example {
    chosen: usize,
    width: f32,
    is_shut: bool,
    /// Which of the spans is shown, and how many seconds ago it ends.
    span: usize,
    back: usize,
}

const SPANS: [&str; 3] = ["1 min", "5 min", "30 min"];

const ROWS: [(&str, &str, &str); 7] = [
    ("Frames", "Longest 83 ms", "60 fps"),
    ("CPU", "Peak 44%", "25 %"),
    ("Memory", "0.5 GB free", "1.6 GB"),
    ("GPU", "118 jobs/s", "18 %"),
    ("Disk", "R 0.2 · W 0.4 MB/s", "0.6 MB/s"),
    ("Network", "In 12 · Out 3 KB/s", "15 KB/s"),
    ("Processes", "com.example.app", "152"),
];

impl Example {
    fn spans(&self, cx: &Context<Self>) -> HeaderSegments {
        let part = |number: usize| {
            let choose = cx.processor(move |this: &mut Self, (), _, cx| {
                this.span = number;
                cx.notify();
            });
            HeaderButton::text(SPANS[number], SPANS[number])
                .on_click(move |window, cx| choose((), window, cx))
        };
        HeaderSegments::new("span", "Time Shown", (0..SPANS.len()).map(part))
            .chosen(SPANS[self.span])
    }

    fn steps(&self, cx: &Context<Self>) -> HeaderSegments {
        let to = |back: usize| {
            let go = cx.processor(move |this: &mut Self, (), _, cx| {
                this.back = back;
                cx.notify();
            });
            move |window: &mut Window, cx: &mut App| go((), window, cx)
        };
        let is_now = self.back == 0;
        let parts = [
            HeaderButton::new("back", Icon::ChevronLeft, "One Second Earlier")
                .on_click(to(self.back + 1)),
            HeaderButton::text("now", "Now")
                .disabled(is_now)
                .on_click(to(0)),
            HeaderButton::new("forth", Icon::ChevronRight, "One Second Later")
                .disabled(is_now)
                .on_click(to(self.back.saturating_sub(1))),
        ];
        HeaderSegments::new("step", "Moment Shown", parts)
    }

    fn row(&self, number: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = palette(cx);
        let (name, note, value) = ROWS[number % ROWS.len()];
        let card = rgb(match theme(cx).mode {
            Mode::Dark => 0x38383d,
            Mode::Light => 0xffffff,
        });
        div()
            .id(number)
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(48.))
            .px(px(10.))
            .rounded(px(9.))
            .when(number == self.chosen, |it| it.bg(card).shadow_sm())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.chosen = number;
                cx.notify();
            }))
            .child(
                div().child(name).child(
                    div()
                        .text_size(px(size::CAPTION))
                        .text_color(p.text2)
                        .child(note),
                ),
            )
            .child(value)
    }
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let (name, _, value) = ROWS[self.chosen % ROWS.len()];
        let small = Glyph::from(Icon::AppWindow).symbol("arrow.down.right.and.arrow.up.left");
        let header = Header::new("header")
            .title(HeaderTitle::new("Activity", "Navigation test").dot(p.ok))
            .middle(self.spans(cx))
            .segments(self.steps(cx))
            .group([
                HeaderButton::new("small", small, "Small Window").on_click(|_, _| {}),
                HeaderButton::new("more", Icon::Ellipsis, "Records")
                    .menu(vec![Entry::new("Export This Record…", |_, _| {})]),
            ]);
        let rows: Vec<_> = (0..20).map(|it| self.row(it, cx)).collect();
        let sidebar = div()
            .id("rows")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .px(px(6.))
            .pb(px(8.))
            .children(rows);
        let content = div()
            .p(px(20.))
            .child(div().text_size(px(size::TITLE)).child(name))
            .child(div().text_color(p.text2).child(value));
        let split = Split::new("split", header, sidebar, content)
            .width(self.width)
            .on_resize(cx.processor(|this: &mut Self, width, _, cx| {
                this.width = width;
                cx.notify();
            }))
            .shut(self.is_shut)
            .on_toggle(cx.processor(|this: &mut Self, shut, _, cx| {
                this.is_shut = shut;
                cx.notify();
            }));
        div()
            .size_full()
            .text_color(p.text)
            .text_size(px(size::BASE))
            .font(theme(cx).ui_font())
            .child(split)
    }
}

fn open(cx: &mut App) {
    let bounds = Bounds::centered(None, area(px(1000.), px(720.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(Header::title_bar("Sidebar")),
        ..Default::default()
    };
    let view = |window: &mut Window, cx: &mut App| {
        cx.new(|cx| {
            cx.observe_window_appearance(window, |_, window, cx| {
                theme::follow(window.appearance(), cx);
            })
            .detach();
            Example {
                chosen: 1,
                width: 296.,
                is_shut: false,
                span: 1,
                back: 0,
            }
        })
    };
    gpui_kit::open_window(options, cx, view).detach();
}

fn main() {
    gpui_kit::application().with_assets(Icons).run(|cx| {
        gpui_lamina::init(cx);
        menu_bar::install("Sidebar", env!("CARGO_PKG_VERSION"), Vec::new(), cx);
        open(cx);
    });
}
