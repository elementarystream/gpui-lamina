//! A window with a sidebar that can be made wider, and hidden, and beside it
//! graphs, a table or a placeholder.

use gpui_kit::{
    App, AppContext as _, Bounds, Context, Div, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    WindowBounds, WindowOptions, div, px, rgb, size as area,
};
use gpui_lamina::icons::Icons;
use gpui_lamina::table::{Cell, Column, Order};
use gpui_lamina::theme::size;
use gpui_lamina::{
    Button, Entry, Figure, Glyph, Graph, GraphRow, Header, HeaderButton, HeaderSegments,
    HeaderTitle, Icon, ListRow, Moment, Placeholder, Plot, Sparkline, Split, Table, menu_bar,
    palette, theme,
};

struct Example {
    chosen: usize,
    width: f32,
    is_shut: bool,
    /// Which of the spans is shown, and how many seconds ago it ends.
    span: usize,
    back: usize,
    /// The seconds under the pointer and that of a click.
    pointed: Option<f64>,
    held: Option<f64>,
    /// The low graphs under the large one.
    added: Vec<usize>,
    sorted: (usize, Order),
    process: Option<usize>,
}

/// Of the sidebar.
const WIDTH: f32 = 296.;
const SPANS: [&str; 3] = ["1 min", "5 min", "30 min"];

const ROWS: [(&str, &str, &str, &str, u32); 7] = [
    ("Frames", "Longest 83 ms", "60", "fps", 0x32ade6),
    ("CPU", "Peak 44%", "25", "%", 0x34c759),
    ("Memory", "0.5 GB free", "1.6", "GB", 0xaf52de),
    ("GPU", "118 jobs/s", "18", "%", 0xff3b30),
    ("Disk", "R 0.2 · W 0.4 MB/s", "0.6", "MB/s", 0xff9500),
    ("Network", "In 12 · Out 3 KB/s", "15", "KB/s", 0x00c7be),
    ("Processes", "com.example.app", "152", "", 0x8e8e93),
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

    /// The seconds that are shown.
    fn seen(&self) -> (f64, f64) {
        let to = NOW - self.back as f64;
        (to - [60., 300., 1800.][self.span], to)
    }

    fn row(&self, number: usize, cx: &mut Context<Self>) -> ListRow {
        let (name, note, value, unit, color) = ROWS[number % ROWS.len()];
        let last = points(number, (NOW - 60., NOW));
        ListRow::new(number, name)
            .detail(note)
            .value(value, unit)
            .source()
            .selected(number == self.chosen)
            .child(Sparkline::new(last, rgb(color).into()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.chosen = number;
                cx.notify();
            }))
    }

    /// A graph of one row, which shares the time with the others.
    fn graph(&self, id: SharedString, number: usize, cx: &Context<Self>) -> Graph {
        let (name, .., unit, color) = ROWS[number % ROWS.len()];
        let (from, to) = self.seen();
        let points = points(number, (from, to));
        let value = move |time: f64| format!("{:.0} {unit}", value(number, time));
        Graph::new(id, name, from, to)
            .plot(Plot::new(points, rgb(color).into()).filled())
            .gaps(vec![(NOW - 130., NOW - 110.)])
            .top(50.)
            .values(move |value| format!("{value} {unit}").into())
            .held(self.held.map(|it| Moment::new(it, clock(it))))
            .pointed(
                self.pointed
                    .map(|it| Moment::new(it, clock(it)).value(value(it))),
            )
            .on_point(cx.processor(|this: &mut Self, time, _, cx| {
                this.pointed = time;
                cx.notify();
            }))
            .on_hold(cx.processor(|this: &mut Self, time, _, cx| {
                this.held = time;
                cx.notify();
            }))
    }

    fn graphs(&self, cx: &mut Context<Self>) -> Div {
        let at = self.held.or(self.pointed).unwrap_or(NOW - self.back as f64);
        let figure = |number: usize| {
            let (name, .., unit, _) = ROWS[number % ROWS.len()];
            let now = format!("{:.0}", value(number, at));
            Figure::new(("figure", number), now, name).unit(unit)
        };
        let figures = div().flex().items_end().gap(px(28.));
        let figures = figures
            .child(figure(self.chosen).large())
            .child(figure(self.chosen + 7))
            .child(figure(self.chosen + 14));
        let graph = self.graph("graph".into(), self.chosen, cx);
        let mut all = div()
            .flex()
            .flex_col()
            .p(px(20.))
            .child(figures)
            .child(div().h(px(16.)))
            .child(graph.times(clock))
            .child(div().h(px(12.)));
        for number in &self.added {
            let number = *number;
            let id = SharedString::from(format!("low-{number}"));
            let graph = self.graph(id.clone(), number, cx);
            let now = format!("{:.0}", value(number, at));
            let remove = cx.processor(move |this: &mut Self, (), _, cx| {
                this.added.retain(|it| *it != number);
                cx.notify();
            });
            let row = GraphRow::new(id, ROWS[number % ROWS.len()].0, now, graph);
            all = all.child(row.on_remove("Remove Graph", move |window, cx| {
                remove((), window, cx);
            }));
        }
        all
    }

    fn table(&self, cx: &mut Context<Self>) -> Table {
        let (by, order) = self.sorted;
        let mut rows: Vec<_> = (0..200)
            .map(|it| (it, 40. / (it + 1) as f32, 300. / (it + 2) as f32))
            .collect();
        rows.sort_by(|a, b| {
            let less = match by {
                0 => format!("process-{}", a.0).cmp(&format!("process-{}", b.0)),
                1 => a.1.total_cmp(&b.1),
                _ => a.2.total_cmp(&b.2),
            };
            if order == Order::Up {
                less
            } else {
                less.reverse()
            }
        });
        let selected = rows.iter().position(|it| Some(it.0) == self.process);
        let ids: Vec<_> = rows.iter().map(|it| it.0).collect();
        let columns = [
            Column::new("Name").sorts(Order::Up),
            Column::new("CPU").width(90.).numbers().sorts(Order::Down),
            Column::new("Memory")
                .width(110.)
                .numbers()
                .sorts(Order::Down),
        ];
        Table::new("processes", "Processes", columns)
            .rows(rows.len(), move |at, _, _| {
                let (number, cpu, memory) = rows[at];
                vec![
                    Cell::new(format!("process-{number}")),
                    Cell::new(format!("{cpu:.1}%")),
                    Cell::new(format!("{memory:.1} MB")),
                ]
            })
            .sorted(by, order)
            .on_sort(cx.processor(|this: &mut Self, sorted, _, cx| {
                this.sorted = sorted;
                cx.notify();
            }))
            .selected(selected)
            .on_select(
                cx.processor(move |this: &mut Self, at: Option<usize>, _, cx| {
                    this.process = at.map(|it| ids[it]);
                    cx.notify();
                }),
            )
            .total(["200 processes", "235.1%", "1463.4 MB"].map(Cell::new))
    }

    fn nothing(&self) -> Placeholder {
        let icon = Glyph::from(Icon::Folder).symbol("shippingbox");
        Placeholder::new("nothing", icon, "Guest Tools Required")
            .text("Shows what the network does")
            .child(Button::new("install", "Install Guest Tools").primary())
    }
}

/// The second at which the example stands still.
const NOW: f64 = 50840.;

fn clock(time: f64) -> SharedString {
    let time = time as u64;
    format!("{}:{:02}:{:02}", time / 3600, time / 60 % 60, time % 60).into()
}

fn value(number: usize, time: f64) -> f32 {
    let time = time as f32 % 10000. + number as f32 * 40.;
    24. + 9. * (time / 19.).sin() + 5. * (time / 5.3).sin()
}

fn points(number: usize, (from, to): (f64, f64)) -> Vec<(f64, f32)> {
    let seconds = from as u64..=to as u64;
    let times = seconds.map(|it| it as f64);
    times.map(|it| (it, value(number, it))).collect()
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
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
            .px(px(10.))
            .pb(px(8.))
            .children(rows);
        let content = match self.chosen % ROWS.len() {
            5 => self.nothing().into_any_element(),
            6 => self.table(cx).into_any_element(),
            _ => self.graphs(cx).into_any_element(),
        };
        let split = Split::new("split", header, sidebar, content)
            .width(self.width)
            .usual_width(WIDTH)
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
        window_decorations: Header::decorations(),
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
                width: WIDTH,
                is_shut: false,
                span: 1,
                back: 0,
                pointed: None,
                held: None,
                added: vec![0, 2, 3],
                sorted: (1, Order::Down),
                process: None,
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
