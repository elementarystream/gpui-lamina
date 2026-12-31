//! A list of files in a table: more than one can be chosen, also by a rectangle,
//! a double click opens one, and the right button has a menu. A click beside the
//! table chooses none.

use gpui_kit::{
    App, AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Render, SharedString, Styled as _, Window, WindowBounds, WindowOptions,
    div, px, size as area,
};
use gpui_lamina::icons::Icons;
use gpui_lamina::table::{Cell, Column, Order};
use gpui_lamina::{
    Badge, Button, Entry, Glyph, Icon, MenuHandle, ProgressBar, Selection, Table, Tone, menu_bar,
    palette, theme,
};
use std::rc::Rc;

#[derive(Clone)]
struct File {
    name: SharedString,
    size: usize,
    /// How much of it is sent, and whether that failed.
    sent: Option<(f32, bool)>,
}

struct Example {
    files: Rc<Vec<File>>,
    sorted: (usize, Order),
    /// The widths of the columns after the name.
    widths: [f32; 2],
    chosen: Selection,
    menu: MenuHandle,
    said: SharedString,
}

fn files() -> Vec<File> {
    let sent = |at: usize| match at % 7 {
        2 => Some((0.4, false)),
        5 => Some((0.7, true)),
        _ => None,
    };
    let file = |at: usize| File {
        name: match at % 5 {
            0 => format!("Folder {at}"),
            1 => format!("a-long-name-that-has-no-room-in-the-column-{at}.tar.gz"),
            _ => format!("photo-{at:03}.jpg"),
        }
        .into(),
        size: at * 7919 % 5000,
        sent: sent(at),
    };
    (0..200).map(file).collect()
}

impl Example {
    /// Sorts the files, and chooses the same ones in their new places.
    fn sort(&mut self, (by, order): (usize, Order)) {
        let mut places: Vec<_> = (0..self.files.len()).collect();
        places.sort_by(|a, b| {
            let (a, b) = (&self.files[*a], &self.files[*b]);
            let up = match by {
                0 => a.name.cmp(&b.name),
                _ => a.size.cmp(&b.size),
            };
            if order == Order::Up { up } else { up.reverse() }
        });
        let new = |old: usize| places.iter().position(|it| *it == old);
        let chosen: Selection = self.chosen.iter().filter_map(new).collect();
        self.chosen = match self.chosen.cursor().and_then(new) {
            Some(cursor) => chosen.with_cursor(cursor),
            None => chosen,
        };
        self.files = Rc::new(places.iter().map(|it| self.files[*it].clone()).collect());
        self.sorted = (by, order);
    }

    fn row(files: &[File], at: usize) -> Vec<Cell> {
        let file = &files[at];
        let icon = match file.name.starts_with("Folder") {
            true => Glyph::from(Icon::Folder).symbol("folder.fill"),
            false => Glyph::from(Icon::File).symbol("doc"),
        };
        let name = Cell::new(file.name.clone()).icon(icon).cut_middle();
        let (name, state) = match file.sent {
            None => (name, Cell::new("")),
            Some((part, failed)) => {
                let tone = if failed { Tone::Danger } else { Tone::Accent };
                let word = if failed { "Failed" } else { "Sending" };
                let bar = ProgressBar::new(("sent", at), word, Some(part)).tone(tone);
                let retry = failed.then(|| Button::new(("retry", at), "Retry").small());
                let state = div().w_full().flex().items_center().gap(px(8.));
                let state = state.child(div().flex_1().child(bar)).children(retry);
                (
                    name.child(Badge::new(word).tone(tone))
                        .spoken(format!("{}, {word}", file.name)),
                    Cell::element(word, state),
                )
            }
        };
        vec![name, Cell::new(format!("{} KB", file.size)).quiet(), state]
    }
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let columns = [
            Column::new("Name").sorts(Order::Up),
            Column::new("Size")
                .width(self.widths[0])
                .numbers()
                .sorts(Order::Down),
            Column::new("State").width(self.widths[1]),
        ];
        let files = self.files.clone();
        let entries = cx.processor(|this: &mut Self, row: Option<usize>, _, cx| {
            let count = match row {
                None => return vec![Entry::new("New Folder", |_, _| {})],
                Some(row) if this.chosen.contains(row) => this.chosen.len(),
                Some(_) => 1,
            };
            let say = cx.processor(|this: &mut Self, said: SharedString, _, cx| {
                this.said = said;
                cx.notify();
            });
            let label = format!("Download {count}");
            let said = SharedString::from(format!("Downloads {count}"));
            vec![Entry::new(label, move |window, cx| {
                say(said.clone(), window, cx);
            })]
        });
        let table = Table::new("files", "Files", columns)
            .striped()
            .rows(files.len(), move |at, _, _| Self::row(&files, at))
            .sorted(self.sorted.0, self.sorted.1)
            .on_sort(cx.processor(|this: &mut Self, by, _, cx| {
                this.sort(by);
                cx.notify();
            }))
            .selected_rows(self.chosen.clone())
            .on_select_rows(cx.processor(|this: &mut Self, rows, _, cx| {
                this.chosen = rows;
                cx.notify();
            }))
            .drag_selects()
            .on_resize(cx.processor(|this: &mut Self, (at, width), _, cx| {
                // The column of the names takes what is left.
                this.widths[at - 1] = width;
                cx.notify();
            }))
            .on_open(cx.processor(|this: &mut Self, row: usize, _, cx| {
                this.said = format!("Opens {}", this.files[row].name).into();
                cx.notify();
            }))
            .menu(&self.menu, entries);
        let clear = cx.processor(|this: &mut Self, (), window: &mut Window, cx| {
            // A press on a control is none on the ground.
            if !window.default_prevented() {
                this.chosen = Selection::default();
                cx.notify();
            }
        });
        div()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                clear((), window, cx);
            })
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.text)
            .font(theme::theme(cx).ui_font())
            .text_size(px(theme::size::SMALL))
            .child(div().flex_1().min_h(px(0.)).child(table))
            .child(
                div()
                    .px(px(16.))
                    .py(px(6.))
                    .border_t_1()
                    .border_color(p.separator)
                    .text_color(p.text3)
                    .child(format!("{} chosen. {}", self.chosen.len(), self.said)),
            )
            .child(self.menu.clone())
    }
}

fn open(cx: &mut App) {
    let bounds = Bounds::centered(None, area(px(720.), px(480.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..Default::default()
    };
    let view = |window: &mut Window, cx: &mut App| {
        cx.new(|cx| {
            cx.observe_window_appearance(window, |_, window, cx| {
                theme::follow(window.appearance(), cx);
            })
            .detach();
            let mut example = Example {
                files: Rc::new(files()),
                sorted: (0, Order::Up),
                widths: [100., 190.],
                chosen: Selection::default(),
                menu: MenuHandle::new(cx),
                said: "".into(),
            };
            example.sort((0, Order::Up));
            example
        })
    };
    gpui_kit::open_window(options, cx, view).detach();
}

fn main() {
    gpui_kit::application().with_assets(Icons).run(|cx| {
        gpui_lamina::init(cx);
        menu_bar::install("Files", env!("CARGO_PKG_VERSION"), Vec::new(), cx);
        open(cx);
    });
}
