//! What the UI tests of an app rely on: they find each control by its id, and
//! with `draw_all` and without motion, all that floats is there and gone at
//! once.

use gpui_kit::TestSupportExt as _;
use gpui_kit::base::Root;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::test::{ClickOptions, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, PlatformInput, Point, Render, Role, ScrollDelta,
    ScrollEvent, SharedString, StatefulInteractiveElement as _, Styled as _, TestAppContext,
    UniformListScrollHandle, Window, WindowHandle, div, point, px, size,
};
use gpui_lamina::baseline::Line;
use gpui_lamina::form::Choice;
use gpui_lamina::table::{Cell, Column, HEADER, Order, row_bounds, rows_in_view};
use gpui_lamina::{
    Alert, Button, Checkbox, Entry, Graph, GraphRow, Header, HeaderButton, HeaderPanel,
    HeaderSearch, HeaderSegments, HeaderTab, HeaderTitle, Icon, IconButton, LinkButton, MenuHandle,
    Moment, Notice, Plot, Popover, PopupButton, RadioGroup, Room, Segmented, Selection, Sheet,
    Slider, Spinner, Split, Stepper, Switch, TabStops, Table, TextField, set_tab_stops, sheet,
    tabs_to_all,
};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
enum Floats {
    Sheet,
    SheetWithPopover,
    Alert,
    Popover,
}

struct Page {
    log: Vec<SharedString>,
    chosen: usize,
    floats: Option<Floats>,
    /// Whether the switch is disabled.
    is_off: bool,
    first: Entity<InputState>,
    second: Entity<InputState>,
    focus: FocusHandle,
}

impl Page {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input = |text: &'static str| {
            let window = &mut *window;
            cx.new(|cx| InputState::new(window, cx).default_value(text))
        };
        Self {
            log: Vec::new(),
            chosen: 0,
            floats: None,
            is_off: false,
            first: input("/a/long/path"),
            second: input("4"),
            focus: cx.focus_handle(),
        }
    }

    fn say(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.log.push(text.into());
        cx.notify();
    }
}

fn choices() -> [Choice<usize>; 4] {
    [
        Choice::new(0, "None"),
        Choice::new(1, "Some").disabled(true).tip("Not now"),
        Choice::new(2, "All").separated().spoken("All of them"),
        Choice::new(3, "More"),
    ]
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let choose = Rc::new(cx.processor(|this: &mut Self, value, _, cx| {
            this.chosen = value;
            cx.notify();
        }));
        let choose = || {
            let choose = choose.clone();
            move |value, window: &mut Window, cx: &mut App| choose(value, window, cx)
        };
        let submit = cx.processor(|this: &mut Self, (), _, cx| this.say("submit", cx));
        let say = |text: &'static str| cx.listener(move |this, _, _, cx| this.say(text, cx));
        let leave = cx.processor(|this: &mut Self, (), _, cx| {
            this.floats = None;
            this.say("left", cx);
        });
        let leave = Rc::new(move |window: &mut Window, cx: &mut App| leave((), window, cx));
        let (gone, away) = (leave.clone(), leave.clone());
        let inner =
            cx.processor(|this: &mut Self, on: bool, _, cx| this.say(format!("inner {on}"), cx));
        let inner = Checkbox::new("inner", "Inner", false).on_change(inner);
        let within = say("within");
        let page = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(TextField::new(&self.first, "Path").shown("/a/…/path"))
            .child(Button::new("button", "Do it").on_click(say("button")))
            .child(IconButton::new("icon", Icon::Plus, "Add").tip("Add (⌘N)"))
            .child(LinkButton::new("link", "Back").on_click(say("link")))
            .child(Checkbox::new("check", "Check", false).on_change(
                cx.processor(|this: &mut Self, on: bool, _, cx| {
                    this.say(format!("check {on}"), cx)
                }),
            ))
            .child(
                Switch::new(
                    "switch",
                    "Switch",
                    true,
                    cx.processor(|this: &mut Self, on: bool, _, cx| {
                        this.say(format!("switch {on}"), cx)
                    }),
                )
                .disabled(self.is_off),
            )
            .child(Slider::new("slider", "Level", 0.5, |_, _, _| {}))
            .child(
                RadioGroup::new("radio", "How many", self.chosen, choices(), choose()).columns(2),
            )
            .child(Segmented::new(
                "segments",
                "How many",
                self.chosen,
                choices(),
                choose(),
            ))
            .child(PopupButton::new(
                "popup",
                "How many",
                self.chosen,
                choices(),
                choose(),
            ))
            .child(Stepper::new(
                "step",
                "Count",
                &self.second,
                cx.processor(|this: &mut Self, by: i32, _, cx| this.say(format!("step {by}"), cx)),
            ))
            .child(Notice::new("notice", "Something is wrong"))
            .child(Spinner::new("work", 14., gpui_lamina::palette(cx).text));
        div()
            .size_full()
            .relative()
            .child(page)
            .children(self.floats.map(|it| {
                match it {
                    Floats::Sheet | Floats::SheetWithPopover => Sheet::plain(&self.focus, "Copy")
                        .body(inner)
                        .when(it == Floats::SheetWithPopover, |sheet| {
                            let within = Button::new("within", "Within").on_click(within);
                            let panel = Popover::new("inside", 200., |_, _| {}).child(within);
                            sheet.body(div().id("around").child(panel))
                        })
                        .on_submit(move |window, cx| submit((), window, cx))
                        .button(
                            Button::new("cancel", "Cancel").on_click(move |_, window, cx| {
                                let leave = leave.clone();
                                sheet::leave(window, cx, move |window, cx| leave(window, cx));
                            }),
                        )
                        .into_any_element(),
                    Floats::Alert => Alert::new("alert", "Remove it?")
                        .destructive("Remove", move |window, cx| gone(window, cx))
                        .cancel("Cancel", |_, _| {})
                        .into_any_element(),
                    Floats::Popover => div()
                        .id("place")
                        .child(
                            Popover::new(
                                "popover",
                                200.,
                                move |window: &mut Window, cx: &mut App| away(window, cx),
                            )
                            .child("Inside"),
                        )
                        .into_any_element(),
                }
            }))
    }
}

fn open(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<Page>) {
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut page = None;
    let window = cx.open_window(size(px(640.), px(900.)), |window, cx| {
        let view = cx.new(|cx| Page::new(window, cx));
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    (window, page.unwrap())
}

#[gpui_kit::test]
fn controls_are_found_by_their_ids(cx: &mut TestAppContext) {
    let (window, page) = open(cx);
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        for id in ["button", "icon", "link", "check", "switch", "slider"] {
            assert!(window.find(id).visible(), "{id}");
        }
        for id in ["radio", "segments", "popup", "notice"] {
            assert!(window.find(id).visible(), "{id}");
        }
        window.click("button", cx);
        window.click("link", cx);
        window.click("check", cx);
        window.click(("step", 0_usize), cx);
        window.click(("step", 1_usize), cx);
        assert_eq!(
            page.read(cx).log.join(" "),
            "button link check true step -1 step 1"
        );
        assert_eq!(window.find("icon").label(), Some("Add"));
    })
    .unwrap();
}

/// An app lines up its own text with that of the controls.
#[gpui_kit::test]
fn an_app_can_measure_a_line(cx: &mut TestAppContext) {
    let (window, _) = open(cx);
    cx.update_window(window.into(), |_, window, cx| {
        let line = Line::new(gpui_lamina::theme(cx).ui_font(), 13.).relative(1.5);
        let metrics = line.metrics(window, "Text");
        assert!((metrics.height - 19.5).abs() < 0.01);
        assert!(metrics.baseline > 0. && metrics.baseline < metrics.height);
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_choice_that_is_disabled_is_left_out(cx: &mut TestAppContext) {
    let (window, page) = open(cx);
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        let id = |group: &'static str, index: usize| ElementId::from((group, index));
        for group in ["radio", "segments"] {
            page.update(cx, |it, _| it.chosen = 0);
            window.render_frame(cx);
            assert_eq!(window.find(id(group, 1)).disabled(), Some(true));
            window.click(id(group, 1), cx);
            assert_eq!(page.read(cx).chosen, 0);
            assert_eq!(window.find(id(group, 2)).label(), Some("All of them"));
            window.click(id(group, 0), cx);
            window.press("right", cx);
            assert_eq!(page.read(cx).chosen, 2, "{group}");
            window.press("left", cx);
            assert_eq!(page.read(cx).chosen, 0, "{group}");
        }
        // The one below it in two columns.
        window.click(id("radio", 0), cx);
        window.press("down", cx);
        assert_eq!(page.read(cx).chosen, 2);
        let (above, below) = (window.find(id("radio", 0)), window.find(id("radio", 2)));
        assert_eq!(above.bounds().left(), below.bounds().left());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_menu_is_there_and_gone_at_once(cx: &mut TestAppContext) {
    let (window, page) = open(cx);
    let menu = ElementId::from(("menu", 0_usize));
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("popup", cx);
        assert_eq!(window.find(menu.clone()).role(), Some(Role::Menu));
        // The separator is the third row.
        let row = window.within(menu.clone()).find(3_usize);
        assert_eq!(row.label(), Some("All"));
        let row = window.within(menu.clone()).find_by_label("More");
        assert_eq!(row.role(), Some(Role::MenuItem));
        window.within(menu.clone()).click(3_usize, cx);
    })
    .unwrap();
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(menu).is_none());
        assert_eq!(page.read(cx).chosen, 2);
    })
    .unwrap();
}

#[gpui_kit::test]
fn what_floats_is_there_and_gone_at_once(cx: &mut TestAppContext) {
    let (window, page) = open(cx);
    let floats: [(_, ElementId, ElementId); 2] = [
        (Floats::Sheet, "sheet".into(), "cancel".into()),
        (
            Floats::Alert,
            "alert".into(),
            ("alert-button", 0_usize).into(),
        ),
    ];
    for (what, id, button) in floats {
        cx.update_window(window.into(), |_, window, cx| {
            page.update(cx, |it, cx| {
                it.floats = Some(what);
                it.log.clear();
                cx.notify();
            });
            window.render_frame(cx);
            window.render_frame(cx);
            assert!(window.find(id.clone()).visible());
            window.click(button, cx);
        })
        .unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(id).is_none());
            assert_eq!(page.read(cx).log.join(" "), "left");
        })
        .unwrap();
    }
    cx.update_window(window.into(), |_, window, cx| {
        page.update(cx, |it, cx| {
            it.floats = Some(Floats::Popover);
            cx.notify();
        });
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(window.find("popover").role(), Some(Role::Dialog));
    })
    .unwrap();
}

#[gpui_kit::test]
fn tab_stops_where_the_app_wants_it(cx: &mut TestAppContext) {
    let (window, page) = open(cx);
    for (stops, is_field) in [(TabStops::All, false), (TabStops::Fields, true)] {
        cx.update(|cx| {
            set_tab_stops(stops, cx);
            assert_eq!(tabs_to_all(cx), !is_field);
        });
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            page.read(cx)
                .first
                .clone()
                .update(cx, |it, cx| it.focus(window, cx));
            window.render_frame(cx);
            window.press("tab", cx);
            assert_eq!(window.find("button").focused(), Some(!is_field));
            let second = page.read(cx).second.read(cx);
            assert_eq!(
                gpui_kit::Focusable::focus_handle(second, cx).is_focused(window),
                is_field
            );
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn return_in_a_sheet_submits_it(cx: &mut TestAppContext) {
    let (window, page) = open(cx);
    cx.update_window(window.into(), |_, window, cx| {
        page.update(cx, |it, cx| {
            it.floats = Some(Floats::Sheet);
            window.focus(&it.focus, cx);
            cx.notify();
        });
        window.render_frame(cx);
        window.press("enter", cx);
        assert_eq!(page.read(cx).log.join(" "), "submit");
        // Also after a press on a control, and with the keyboard on a button.
        window.click("inner", cx);
        window.render_frame(cx);
        window.press("enter", cx);
        assert_eq!(page.read(cx).log.join(" "), "submit inner true submit");
        window.press("space", cx);
        assert_eq!(page.read(cx).log.len(), 4);
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(window.find("cancel").focused(), Some(true));
        page.update(cx, |it, _| it.log.clear());
        window.press("enter", cx);
        assert_eq!(page.read(cx).log.join(" "), "submit");
        window.press("space", cx);
    })
    .unwrap();
    cx.update_window(window.into(), |_, _, cx| {
        assert_eq!(page.read(cx).log.join(" "), "submit left");
    })
    .unwrap();
}

#[gpui_kit::test]
fn return_in_a_popover_is_not_for_the_sheet(cx: &mut TestAppContext) {
    let (window, page) = open(cx);
    cx.update_window(window.into(), |_, window, cx| {
        page.update(cx, |it, cx| {
            it.floats = Some(Floats::SheetWithPopover);
            cx.notify();
        });
        window.render_frame(cx);
        window.click("within", cx);
        window.render_frame(cx);
        page.update(cx, |it, _| it.log.clear());
        window.press("enter", cx);
        assert_eq!(page.read(cx).log.join(" "), "within");
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_field_keeps_its_selection_under_a_menu(cx: &mut TestAppContext) {
    let (window, page) = open(cx);
    let selected = |cx: &App| page.read(cx).first.read(cx).selected_range();
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        let field = page.read(cx).first.clone();
        field.update(cx, |it, cx| it.focus(window, cx));
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        window.press("right", cx);
        window.render_frame(cx);
        assert!(selected(cx).is_empty());
        window.click("popup", cx);
        window.render_frame(cx);
        window.press("escape", cx);
        window.render_frame(cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        let field = page.read(cx).first.clone();
        assert!(field.read(cx).focus_handle(cx).is_focused(window));
        assert!(selected(cx).is_empty());
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_switch_that_goes_off_is_let_go(cx: &mut TestAppContext) {
    let (window, page) = open(cx);
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        let bounds = window.find("switch").bounds();
        let at = |x: f32| bounds.origin + point(px(x), bounds.size.height / 2.);
        let down = MouseDownEvent {
            position: at(36.),
            click_count: 1,
            ..Default::default()
        };
        let moved = MouseMoveEvent {
            position: at(5.),
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        };
        let up = MouseUpEvent {
            position: at(5.),
            click_count: 1,
            ..Default::default()
        };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        window.dispatch_event(PlatformInput::MouseMove(moved), cx);
        page.update(cx, |it, cx| {
            it.is_off = true;
            cx.notify();
        });
        window.render_frame(cx);
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
        page.update(cx, |it, cx| {
            it.is_off = false;
            cx.notify();
        });
        window.render_frame(cx);
        window.click("button", cx);
        assert_eq!(page.read(cx).log.join(" "), "button");
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_switch_goes_where_the_pointer_sends_it(cx: &mut TestAppContext) {
    let (window, page) = open(cx);
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        let bounds = window.find("switch").bounds();
        let at = |x: f32| bounds.origin + point(px(x), bounds.size.height / 2.);
        let away = point(px(0.), px(200.));
        // It is on: to the other end, and let go somewhere else.
        window.drag(at(36.), at(5.) + away, cx);
        assert_eq!(page.read(cx).log.join(" "), "switch false");
        // Not far enough, and let go beside it.
        window.drag(at(36.), at(30.) + away, cx);
        assert_eq!(page.read(cx).log.len(), 1);
        window.click("switch", cx);
        assert_eq!(page.read(cx).log.len(), 2);
    })
    .unwrap();
}

/// A window whose header is off under a sheet.
struct Asked {
    log: Vec<SharedString>,
    has_tabs: bool,
    focus: FocusHandle,
}

impl Render for Asked {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.has_tabs {
            let tab = HeaderTab::new("general", Icon::Settings, "General");
            return div().size_full().child(
                Header::new("tabs")
                    .tabs("general", [tab], |_, _, _| {})
                    .tabs_label("Pages"),
            );
        }
        let add = cx.processor(|this: &mut Self, (), _, _| this.log.push("add".into()));
        let add = HeaderButton::new("add", Icon::Plus, "Add")
            .on_click(move |window, cx| add((), window, cx));
        let header = Header::new("header").group([add]).disabled(true);
        div()
            .size_full()
            .relative()
            .child(header)
            .child(Sheet::plain(&self.focus, "Password").content(800., div()))
    }
}

#[gpui_kit::test]
fn a_header_is_off_under_a_sheet(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut page = None;
    // The sheet reaches under the header.
    let window = cx.open_window(size(px(640.), px(300.)), |window, cx| {
        let view = cx.new(|cx| Asked {
            log: Vec::new(),
            has_tabs: false,
            focus: cx.focus_handle(),
        });
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    let page = page.unwrap();
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        assert_eq!(window.find("add").disabled(), Some(true));
        window.click("add", cx);
        assert!(page.read(cx).log.is_empty());
        page.update(cx, |it, cx| {
            it.has_tabs = true;
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(window.find("header-tabs").label(), Some("Pages"));
        assert!(window.find("header-tab-general").visible());
    })
    .unwrap();
}

/// A header in a window that has no room for all of it.
struct Narrow {
    /// The groups, each with how many buttons it has.
    groups: Vec<(&'static str, usize)>,
    search: Option<Entity<InputState>>,
    is_centered: bool,
    /// The button whose panel is open.
    open: Option<&'static str>,
}

impl Render for Narrow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let title = HeaderTitle::new("A name", "What it does").menu(vec![Entry::note("Note")]);
        let mut header = Header::new("header").title(match self.is_centered {
            true => title.centered(),
            false => title,
        });
        for (name, count) in &self.groups {
            header = header.group((0..*count).map(|number| {
                let id = format!("{name}-{number}");
                let is_open = self.open == Some(name) && number == 0;
                let panel = is_open.then(|| HeaderPanel::new(150., "Inside", |_, _| {}));
                HeaderButton::new(id, Icon::Plus, *name).panel(panel)
            }));
        }
        if let Some(search) = &self.search {
            header = header.search(HeaderSearch::new(search, "Search"));
        }
        div().size_full().child(header)
    }
}

fn narrow(
    cx: &mut TestAppContext,
    width: f32,
    groups: &[(&'static str, usize)],
    (has_search, is_centered): (bool, bool),
) -> (WindowHandle<Root>, Entity<Narrow>) {
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut page = None;
    let window = cx.open_window(size(px(width), px(300.)), |window, cx| {
        let search = has_search.then(|| cx.new(|cx| InputState::new(window, cx)));
        let view = cx.new(|_| Narrow {
            groups: groups.to_vec(),
            search,
            is_centered,
            open: None,
        });
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    (window, page.unwrap())
}

/// Until the header knows how wide its parts are.
fn settle(window: &mut Window, cx: &mut App) {
    for _ in 0..4 {
        window.refresh();
        window.render_frame(cx);
    }
}

/// Opens headers of many widths, `kind` as for [`narrow`].
fn sweep(cx: &mut TestAppContext, kind: (bool, bool)) {
    let mut title = None;
    for number in 0..100_u8 {
        let width = 250. + 7. * f32::from(number);
        let (window, _) = narrow(cx, width, &[("one", 3), ("two", 1)], kind);
        cx.update_window(window.into(), |_, window, cx| {
            settle(window, cx);
            let more = window.try_find("header-more");
            for id in ["one-2", "two-0", "header-title"] {
                let it = window.try_find(id);
                assert!(it.is_some() || more.is_some(), "{id} at {width}");
            }
            for id in [
                "one-2",
                "two-0",
                "header-title",
                "header-more",
                "header-search",
            ] {
                if let Some(it) = window.try_find(id) {
                    let right = it.bounds().right();
                    assert!(right <= px(width - 7.), "{id} to {right} at {width}");
                    if id == "header-title" {
                        let own = it.bounds().size.width;
                        let whole = *title.get_or_insert(own);
                        // Widths are not exact.
                        let is_whole = (own - whole).abs() <= px(1.);
                        assert!(is_whole || kind.1, "a cut title at {width}");
                    }
                }
            }
            window.remove_window();
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn a_header_keeps_all_in_the_window(cx: &mut TestAppContext) {
    sweep(cx, (false, false));
}

#[gpui_kit::test]
fn a_header_with_a_search_field_keeps_all_in_the_window(cx: &mut TestAppContext) {
    sweep(cx, (true, false));
}

#[gpui_kit::test]
fn a_header_with_a_title_in_the_middle_keeps_all_in_the_window(cx: &mut TestAppContext) {
    sweep(cx, (true, true));
}

#[gpui_kit::test]
fn a_group_comes_back_once_it_has_room(cx: &mut TestAppContext) {
    let (window, page) = narrow(cx, 420., &[("wide", 9), ("small", 1)], (false, false));
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        assert!(window.try_find("small-0").is_none());
        for groups in [vec![("small", 1)], vec![("wide", 2)]] {
            let id = format!("{}-0", groups[0].0);
            page.update(cx, |it, cx| {
                it.groups = groups;
                cx.notify();
            });
            settle(window, cx);
            assert!(window.try_find(SharedString::from(id)).is_some());
            assert!(window.try_find("header-more").is_none());
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_panel_opens_under_what_stands_for_its_button(cx: &mut TestAppContext) {
    let (window, page) = narrow(cx, 600., &[("one", 3), ("two", 14)], (false, false));
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        assert!(window.try_find("two-0").is_none());
        page.update(cx, |it, cx| {
            it.open = Some("two");
            cx.notify();
        });
        settle(window, cx);
        let (panel, more) = (window.find("panel"), window.find("header-more"));
        let (panel, more) = (panel.bounds(), more.bounds());
        assert!(panel.top() > more.bottom());
        assert!(panel.left() < more.center().x && more.center().x < panel.right());
    })
    .unwrap();
}

/// One sheet over another, each with the button that leaves it.
struct Nested {
    log: Vec<SharedString>,
    open: usize,
    focus: [FocusHandle; 2],
}

impl Render for Nested {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sheets = ["lower", "upper"].into_iter().zip(&self.focus);
        let sheets = sheets.take(self.open).map(|(name, focus)| {
            let press = cx.listener(move |this, _, window, cx| {
                this.log.push(name.into());
                let page = cx.entity();
                sheet::leave(window, cx, move |_, cx| {
                    page.update(cx, |it, cx| {
                        it.open -= 1;
                        cx.notify();
                    });
                });
            });
            let width = if name == "lower" { 600. } else { 200. };
            let sheet = Sheet::plain(focus, name).width(width);
            sheet.button(Button::new(name, name).on_click(press))
        });
        div().size_full().relative().children(sheets)
    }
}

#[gpui_kit::test]
fn a_sheet_goes_and_leaves_the_one_below(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut page = None;
    let window = cx.open_window(size(px(640.), px(480.)), |window, cx| {
        let view = cx.new(|cx| Nested {
            log: Vec::new(),
            open: 2,
            focus: [cx.focus_handle(), cx.focus_handle()],
        });
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    let page = page.unwrap();
    for (name, log) in [
        // Out of reach under the other.
        ("lower", ""),
        ("upper", "upper"),
        ("lower", "upper lower"),
    ] {
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(name, cx);
            assert_eq!(page.read(cx).log.join(" "), log);
        })
        .unwrap();
        cx.run_until_parked();
    }
    page.read_with(cx, |it, _| assert_eq!(it.open, 0));
}

/// A window with a sidebar.
struct Divided {
    width: f32,
    is_shut: bool,
}

impl Render for Divided {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = Header::new("header").title(HeaderTitle::new("A name", ""));
        let part = |id: &'static str| Button::new(id, id);
        let split = Split::new("split", header, part("in-sidebar"), part("in-content"));
        div().size_full().child(
            split
                .width(self.width)
                .limits(150., 300.)
                .usual_width(220.)
                .keys("Ctrl+B")
                .shut(self.is_shut)
                .on_resize(cx.processor(|this: &mut Self, width, _, cx| {
                    this.width = width;
                    cx.notify();
                }))
                .on_toggle(cx.processor(|this: &mut Self, shut, _, cx| {
                    this.is_shut = shut;
                    cx.notify();
                })),
        )
    }
}

/// A window whose contents follow the room beside the sidebar.
struct Fitted {
    is_shut: bool,
    rooms: Rc<RefCell<Vec<Room>>>,
}

impl Render for Fitted {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rooms = self.rooms.clone();
        let split = Split::by_room("split", Header::new("header"), div(), move |room, _, _| {
            rooms.borrow_mut().push(room);
            div()
                .id("fitted")
                .test_support()
                .w(room.size.width)
                .h(px(20.))
        });
        let split = split.width(200.).carded(true).shut(self.is_shut);
        div().size_full().child(split)
    }
}

#[gpui_kit::test]
fn contents_get_the_room_of_each_picture(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
    });
    let rooms = Rc::<RefCell<Vec<Room>>>::default();
    let mut page = None;
    let window = cx.open_window(size(px(800.), px(400.)), |window, cx| {
        let rooms = rooms.clone();
        let is_shut = false;
        let view = cx.new(|_| Fitted { is_shut, rooms });
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    let page = page.unwrap();
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        let last = rooms.take().pop().unwrap();
        assert_eq!(last.size, size(px(600.), px(348.)));
        assert!(last.card.is_flush());
        let place = window.find("fitted").bounds();
        assert_eq!((place.left(), place.size.width), (px(200.), px(600.)));
        page.update(cx, |it, cx| {
            it.is_shut = true;
            cx.notify();
        });
        for _ in 0..100 {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let widths: Vec<_> = rooms.take().iter().map(|it| it.size.width).collect();
        let is_between = |it: &&_| px(600.) < **it && **it < px(800.);
        assert!(widths.iter().filter(is_between).count() > 3, "{widths:?}");
        assert!(widths.is_sorted(), "{widths:?}");
        assert_eq!(widths.last(), Some(&px(800.)));
    })
    .unwrap();
}

/// The second press of two at one place.
fn double_click(id: &'static str, window: &mut Window, cx: &mut App) {
    let position = window.find(id).bounds().center();
    let (button, click_count) = (MouseButton::Left, 2);
    let press = MouseDownEvent {
        button,
        position,
        click_count,
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::MouseDown(press), cx);
    let end = MouseUpEvent {
        button,
        position,
        click_count,
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::MouseUp(end), cx);
}

/// Drags from one place to others, and lets go there.
fn drag(from: f32, to: &[f32], window: &mut Window, cx: &mut App) {
    let at = |x: f32| point(px(x), px(200.));
    let press = MouseDownEvent {
        button: MouseButton::Left,
        position: at(from),
        click_count: 1,
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::MouseDown(press), cx);
    for x in to {
        let go = MouseMoveEvent {
            position: at(*x),
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        };
        window.dispatch_event(PlatformInput::MouseMove(go), cx);
        window.render_frame(cx);
    }
    let end = MouseUpEvent {
        button: MouseButton::Left,
        position: at(to.last().copied().unwrap_or(from)),
        click_count: 1,
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::MouseUp(end), cx);
    window.render_frame(cx);
}

#[gpui_kit::test]
fn a_sidebar_gets_another_width_and_goes(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut page = None;
    let window = cx.open_window(size(px(800.), px(400.)), |window, cx| {
        let view = cx.new(|_| Divided {
            width: 200.,
            is_shut: false,
        });
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    let page = page.unwrap();
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        for id in ["sidebar-toggle", "in-sidebar", "in-content"] {
            window.press("tab", cx);
            settle(window, cx);
            assert_eq!(window.find(id).focused(), Some(true), "{id}");
        }
        let left = |window: &Window| window.find("in-content").bounds().left();
        assert_eq!(left(window), px(200.));
        assert_eq!(window.find("sidebar-toggle").label(), Some("Hide Sidebar"));
        // Both parts are below the header, which goes over the whole width.
        // Up to the buttons of the window, where the header has them.
        let most = window.try_find("window-minimize");
        let most = most.map_or(800., |it| it.bounds().left().into());
        assert_eq!(Split::header_room(200., false, window, cx), most);
        assert_eq!(Split::sidebar_room(200.), 199.);
        assert!(Split::card(false).is_flush());
        let top = |window: &Window, id: &'static str| window.find(id).bounds().top();
        assert_eq!(top(window, "in-sidebar"), px(60.));
        assert_eq!(top(window, "in-content"), px(52.));
        let title = window.find("header-title").bounds();
        // It is held beside its middle, and follows the pointer all the same.
        drag(202., &[230., 262.], window, cx);
        assert_eq!((page.read(cx).width, left(window)), (260., px(260.)));
        drag(260., &[400., 600.], window, cx);
        assert_eq!(page.read(cx).width, 300.);
        // A double click gives it its usual width back, and one click nothing.
        window.click("split-edge", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).width, 300.);
        double_click("split-edge", window, cx);
        settle(window, cx);
        assert_eq!(page.read(cx).width, 220.);
        drag(220., &[250., 300.], window, cx);
        assert_eq!(page.read(cx).width, 300.);
        // One drag can shut it and open it again.
        drag(300., &[290., 200., 160., 60.], window, cx);
        assert!(page.read(cx).is_shut);
        // It comes back as wide as it was before.
        assert_eq!(page.read(cx).width, 300.);
        assert!(window.try_find("in-sidebar").is_none());
        assert_eq!(left(window), px(0.));
        let toggle = window.find("sidebar-toggle");
        assert_eq!(toggle.label(), Some("Show Sidebar"));
        assert!(toggle.bounds().right() < title.left());
        assert_eq!(window.find("header-title").bounds(), title);
        window.click("sidebar-toggle", cx);
        settle(window, cx);
        assert_eq!(left(window), px(300.));
        drag(300., &[200., 60., 170.], window, cx);
        assert!(!page.read(cx).is_shut);
        assert_eq!(page.read(cx).width, 170.);
    })
    .unwrap();
}

/// A header with a choice in the middle and steps at the end.
struct Timed {
    span: &'static str,
    back: usize,
}

impl Render for Timed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let span = |id: &'static str| {
            let view = view.clone();
            HeaderButton::text(id, id).on_click(move |_, cx| view.update(cx, |it, _| it.span = id))
        };
        let spans = HeaderSegments::new("span", "Span", ["1 min", "5 min", "30 min"].map(span));
        let step = |id: &'static str, icon, to: usize| {
            let view = view.clone();
            HeaderButton::new(id, icon, id)
                .disabled(to == self.back)
                .on_click(move |_, cx| view.update(cx, |it, _| it.back = to))
        };
        let steps = [
            step("back", Icon::ChevronLeft, self.back + 1),
            step("forth", Icon::ChevronRight, self.back.saturating_sub(1)),
        ];
        let header = Header::new("header")
            .title(HeaderTitle::new("A name", "What it does"))
            .middle(spans.chosen(self.span))
            .segments(HeaderSegments::new("step", "Moment", steps))
            .group([HeaderButton::new("last", Icon::Plus, "Last")]);
        div().size_full().child(header)
    }
}

fn timed(cx: &mut TestAppContext, width: f32) -> (WindowHandle<Root>, Entity<Timed>) {
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut page = None;
    let window = cx.open_window(size(px(width), px(300.)), |window, cx| {
        let view = cx.new(|_| Timed {
            span: "5 min",
            back: 0,
        });
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    (window, page.unwrap())
}

#[gpui_kit::test]
fn segments_of_a_header_are_pressed(cx: &mut TestAppContext) {
    let (window, page) = timed(cx, 900.);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        assert_eq!(window.find("span").bounds().center().x, px(450.));
        window.click("30 min", cx);
        assert_eq!(page.read(cx).span, "30 min");
        settle(window, cx);
        // As in a toolbar of the system, a click leaves the keyboard where it is.
        window.press("tab", cx);
        window.press("left", cx);
        assert_eq!(page.read(cx).span, "5 min");
        assert_eq!(window.find("forth").disabled(), Some(true));
        window.click("forth", cx);
        assert_eq!(page.read(cx).back, 0);
        window.click("back", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).back, 1);
        window.click("forth", cx);
        assert_eq!(page.read(cx).back, 0);
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_header_with_segments_keeps_all_in_the_window(cx: &mut TestAppContext) {
    let mut title = None;
    for number in 0..100_u8 {
        let width = 200. + 7. * f32::from(number);
        let (window, _) = timed(cx, width);
        cx.update_window(window.into(), |_, window, cx| {
            settle(window, cx);
            let more = window.try_find("header-more").is_some();
            let mut end = px(0.);
            for id in ["header-title", "span", "step", "last", "header-more"] {
                let Some(it) = window.try_find(id) else {
                    assert!(more || id == "header-more", "{id} at {width}");
                    continue;
                };
                let place = it.bounds();
                assert!(place.left() >= end, "{id} over another one at {width}");
                end = place.right();
                let close = window.try_find("window-minimize");
                let most = close.map_or(px(width), |it| it.bounds().left());
                assert!(end <= most - px(7.), "{id} to {end} at {width}");
                if id == "header-title" {
                    let whole = *title.get_or_insert(place.size.width);
                    let is_whole = (place.size.width - whole).abs() <= px(1.);
                    assert!(is_whole, "a cut title at {width}");
                }
            }
            window.remove_window();
        })
        .unwrap();
    }
}

/// A table over a graph, and a low one that can be removed.
struct Body {
    selected: Option<usize>,
    sorted: (usize, Order),
    pointed: Option<f64>,
    held: Option<f64>,
    is_removed: bool,
    /// How often the graph said where the pointer is.
    told: usize,
}

impl Render for Body {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let columns = [
            Column::new("Name").sorts(Order::Up),
            Column::new("Size").width(80.).numbers().sorts(Order::Down),
            Column::new("Kind").width(80.),
        ];
        let table = Table::new("table", "Files", columns)
            // It does not matter which comes first.
            .selected(self.selected)
            .rows(50, |at, _, _| {
                vec![format!("file {at}").into(), at.to_string().into()]
            })
            .sorted(self.sorted.0, self.sorted.1)
            .on_sort(cx.processor(|this: &mut Self, by, _, _| this.sorted = by))
            .on_select(cx.processor(|this: &mut Self, at, _, _| this.selected = at));
        let points: Vec<_> = (0..=100).map(|it| (f64::from(it), it as f32)).collect();
        let graph = |id: &'static str| {
            let plot = Plot::new(points.clone(), gpui_kit::blue());
            Graph::new(id, "Load", 0., 100.).plot(plot)
        };
        let large = graph("graph")
            .gaps(vec![(40., 60.)])
            .pointed(self.pointed.map(|it| Moment::new(it, "now").value("4")))
            .on_point(cx.processor(|this: &mut Self, at, _, _| {
                this.pointed = at;
                this.told += 1;
            }))
            .held(self.held.map(|it| Moment::new(it, "then")))
            .on_hold(cx.processor(|this: &mut Self, at, _, _| this.held = at));
        let remove = cx.processor(|this: &mut Self, (), _, _| this.is_removed = true);
        let low = GraphRow::new("low", "Load", "4", graph("low-graph"));
        let low = low.on_remove("Remove", move |window, cx| remove((), window, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().h(px(200.)).child(table))
            .child(large)
            .child(low)
    }
}

fn body(cx: &mut TestAppContext, width: f32) -> (WindowHandle<Root>, Entity<Body>) {
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut page = None;
    // The graph is 500 wide.
    let window = cx.open_window(size(px(width), px(500.)), |window, cx| {
        let view = cx.new(|_| Body {
            selected: None,
            sorted: (1, Order::Down),
            pointed: None,
            held: None,
            is_removed: false,
            told: 0,
        });
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    (window, page.unwrap())
}

#[gpui_kit::test]
fn a_row_of_a_table_is_chosen_and_a_title_sorts(cx: &mut TestAppContext) {
    let (window, page) = body(cx, 548.);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        window.click("table-row-2", cx);
        assert_eq!(page.read(cx).selected, Some(2));
        settle(window, cx);
        assert_eq!(window.find("table-row-2").selected(), Some(true));
        window.press("up", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).selected, Some(1));
        for _ in 0..9 {
            window.press("down", cx);
            settle(window, cx);
        }
        assert_eq!(page.read(cx).selected, Some(10));
        // It came into view.
        let row = window.find("table-row-10").bounds();
        assert!(row.bottom() <= window.find("table").bounds().bottom());
        window.press("end", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).selected, Some(10));
        assert!(window.try_find("table-row-49").is_some());

        let title = |at: usize| ElementId::from((SharedString::from("table"), at));
        window.click(title(1), cx);
        assert_eq!(page.read(cx).sorted, (1, Order::Up));
        window.click(title(0), cx);
        assert_eq!(page.read(cx).sorted, (0, Order::Up));
        // This one does not sort.
        window.click(title(2), cx);
        assert_eq!(page.read(cx).sorted, (0, Order::Up));
    })
    .unwrap();
}

/// A table in which more than one row can be chosen, with a button and a field
/// in the rows.
struct Files {
    chosen: Selection,
    menu: MenuHandle,
    name: Entity<InputState>,
    log: Vec<SharedString>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl Files {
    fn chosen(&self) -> Vec<usize> {
        self.chosen.iter().collect()
    }
}

impl Render for Files {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let log = |what: &'static str| {
            let log = cx.processor(move |this: &mut Self, at: usize, _, cx| {
                this.log.push(format!("{what} {at}").into());
                cx.notify();
            });
            Rc::new(log)
        };
        let (retry, open, name) = (log("retry"), log("open"), self.name.clone());
        let step = log("step");
        let entries = cx.processor(|this: &mut Self, at, _, _| {
            this.log.push(format!("menu {at:?}").into());
            vec![Entry::new("Remove", |_, _| {})]
        });
        let rows = move |at: usize, _: &mut Window, _: &mut App| {
            let retry = retry.clone();
            let button = Button::new(("retry", at), "Retry").small();
            let button = button.on_click(move |_, window, cx| retry(at, window, cx));
            let name = match at {
                9 => Cell::element("Name", TextField::new(&name, "Name").small()),
                10 => {
                    let step = step.clone();
                    let step = move |_, window: &mut Window, cx: &mut App| step(at, window, cx);
                    Cell::element("Count", Stepper::new("step", "Count", &name, step))
                }
                _ => Cell::new(format!("file {at}")).icon(Icon::File),
            };
            vec![name, Cell::element("Retry", button)]
        };
        let columns = [
            Column::new("Name").spoken("Name, first to last"),
            Column::new("").width(100.),
        ];
        let page = cx.entity();
        let label = move |at: usize, _: &mut Window, cx: &mut App| {
            let is_chosen = page.read(cx).chosen.contains(at);
            // Only for the rows that are drawn.
            let is_at_top = page.read(cx).scroll.0.borrow().base_handle.offset().y == px(0.);
            assert!(at < 40 || !is_at_top, "row {at} is far below the window");
            format!("file {at}, {}", if is_chosen { "chosen" } else { "waits" })
        };
        let table = Table::new("table", "Files", columns)
            .rows(50, rows)
            .track_focus(&self.focus)
            .track_scroll(&self.scroll)
            .row_label(label)
            .striped()
            .selected_rows(self.chosen.clone())
            .on_select_rows(cx.processor(|this: &mut Self, rows, _, cx| {
                this.chosen = rows;
                cx.notify();
            }))
            .on_open(move |at, window, cx| open(at, window, cx))
            .menu(&self.menu, entries);
        div()
            .size_full()
            .child(div().h(px(400.)).child(table))
            .child(self.menu.clone())
    }
}

fn files(cx: &mut TestAppContext) -> (WindowHandle<Root>, Entity<Files>) {
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut page = None;
    let window = cx.open_window(size(px(500.), px(400.)), |window, cx| {
        let view = cx.new(|cx| Files {
            chosen: Selection::default(),
            menu: MenuHandle::new(cx),
            name: cx.new(|cx| InputState::new(window, cx).default_value("nine")),
            log: Vec::new(),
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
        });
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    (window, page.unwrap())
}

#[gpui_kit::test]
fn an_app_knows_where_the_rows_are(cx: &mut TestAppContext) {
    let (window, page) = files(cx);
    cx.update_window(window.into(), |_, window, cx| {
        let none = UniformListScrollHandle::new();
        assert_eq!((row_bounds(&none, 0), rows_in_view(&none)), (None, 0..0));
        let scroll = page.read(cx).scroll.clone();
        settle(window, cx);
        let title = window.find_by_label("Name, first to last");
        assert_eq!(title.role(), Some(Role::ColumnHeader));
        let table = window.find("table").bounds();
        let first = row_bounds(&scroll, 0).unwrap();
        // The first row is 5 points below the titles.
        assert_eq!(first.top(), table.top() + px(HEADER + 5.));
        assert_eq!(row_bounds(&scroll, 50), None);
        for by in [0., -1., -5., -30., -101., -10_000.] {
            let base = scroll.0.borrow().base_handle.clone();
            let most = base.max_offset().y;
            base.set_offset(point(px(0.), px(by).max(-most)));
            window.refresh();
            settle(window, cx);
            let mut seen = Vec::new();
            for row in 0..50 {
                let id = SharedString::from(format!("table-row-{row}"));
                let Some(it) = window.try_find(id).map(|it| it.bounds()) else {
                    continue;
                };
                assert_eq!(row_bounds(&scroll, row), Some(it), "row {row} at {by}");
                if it.bottom() > table.top() + px(HEADER) && it.top() < table.bottom() {
                    seen.push(row);
                }
            }
            assert!(seen.len() > 10);
            assert_eq!(Vec::from_iter(rows_in_view(&scroll)), seen, "at {by}");
        }
        assert_eq!(rows_in_view(&scroll).end, 50);
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_app_gives_the_keyboard_to_a_table(cx: &mut TestAppContext) {
    let (window, page) = files(cx);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        let focus = page.read(cx).focus.clone();
        assert!(!focus.is_focused(window));
        window.focus(&focus, cx);
        settle(window, cx);
        window.press("down", cx);
        settle(window, cx);
        window.press("shift-down", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen(), [0, 1]);
        // A press gives it to the same handle.
        window.blur(cx);
        settle(window, cx);
        assert!(!focus.is_focused(window));
        window.click("table-row-4", cx);
        settle(window, cx);
        assert!(focus.is_focused(window));
        // Tab goes from the table to what is in its rows, and back.
        window.press("tab", cx);
        settle(window, cx);
        assert!(!focus.is_focused(window));
        window.press("shift-tab", cx);
        settle(window, cx);
        assert!(focus.is_focused(window));
    })
    .unwrap();
}

/// Runs a test again with the tree for a screen reader, which is there only
/// while one is. Whether this is that run.
fn reads(test: &str) -> bool {
    if std::env::var("GPUI_A11Y_ACTIVE").is_ok() {
        return true;
    }
    let again = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("GPUI_A11Y_ACTIVE", "1")
        .status();
    assert!(again.unwrap().success());
    false
}

/// What a screen reader is at instead of the element with the keyboard.
fn read(window: &Window) -> Option<(String, bool)> {
    let tree = window.debug_a11y_tree_json().expect("a tree");
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let at = tree["active_descendant_focus"].as_str()?;
    let row = &tree["nodes"][at]["aria"];
    assert_eq!(row["role"], "Row");
    let label = row["label"].as_str().unwrap().to_owned();
    Some((label, row["selected"] == true))
}

#[gpui_kit::test]
fn a_screen_reader_goes_with_the_row_of_the_keys(cx: &mut TestAppContext) {
    if !reads("a_screen_reader_goes_with_the_row_of_the_keys") {
        return;
    }
    let (window, page) = files(cx);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        page.update(cx, |page, _| page.chosen = Selection::row(2));
        settle(window, cx);
        assert_eq!(read(window), None);
        let focus = page.read(cx).focus.clone();
        window.focus(&focus, cx);
        settle(window, cx);
        assert_eq!(read(window), Some(("file 2, chosen".into(), true)));
        window.press("shift-down", cx);
        settle(window, cx);
        assert_eq!(read(window), Some(("file 3, chosen".into(), true)));
        // Also a row that is not chosen any more.
        let options = ClickOptions::new().with_modifiers(Modifiers::secondary_key(cx));
        window.click_with_options("table-row-3", options, cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen(), [2]);
        assert_eq!(read(window), Some(("file 3, waits".into(), false)));
        // A control in a row has the keyboard itself.
        window.press("tab", cx);
        settle(window, cx);
        assert_eq!(read(window), None);
    })
    .unwrap();
}

/// Controls with a text beside the pointer.
struct Tips;

impl Render for Tips {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let choices = |tip: &'static str| {
            let one = Choice::new(1, "One").note("Below");
            [one.tip(tip), Choice::new(2, "Two").tip("Two")]
        };
        let parts = [
            HeaderButton::new("part", Icon::Plus, "Part").tip("Why part"),
            HeaderButton::new("part-same", Icon::Plus, "Same part"),
        ];
        let header = Header::new("header")
            .group([HeaderButton::new("tool", Icon::Plus, "Tool").tip("Why tool")])
            .middle(HeaderSegments::new("parts", "Parts", parts));
        let button = Button::new("button", "Resume").disabled(true);
        div()
            .size_full()
            .child(header)
            .child(button.tip("Connect first"))
            .child(Button::new("same", "Close").tip("Close"))
            .child(IconButton::new("icon", Icon::Plus, "Add").tip("Add a file"))
            .child(IconButton::new("icon-same", Icon::Plus, "Plus"))
            .child(LinkButton::new("link", "More").tip("Opens the browser"))
            .child(Checkbox::new("check", "Keep", true).tip("For a day"))
            .child(RadioGroup::new(
                "radio",
                "Radio",
                1,
                choices("Why radio"),
                |_, _, _| {},
            ))
            .child(Segmented::new(
                "segments",
                "Segments",
                1,
                choices("Why segment"),
                |_, _, _| {},
            ))
    }
}

#[gpui_kit::test]
fn a_screen_reader_says_what_stands_beside_the_pointer(cx: &mut TestAppContext) {
    if !reads("a_screen_reader_says_what_stands_beside_the_pointer") {
        return;
    }
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
    });
    let window = cx.open_window(size(px(700.), px(500.)), |window, cx| {
        let view = cx.new(|_| Tips);
        Root::new(view, window, cx)
    });
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        let tree = window.debug_a11y_tree_json().expect("a tree");
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let mut said: Vec<_> = tree["nodes"].as_object().unwrap().values().collect();
        said.retain(|it| {
            ["Button", "Link", "CheckBox", "RadioButton"]
                .iter()
                .any(|role| it["aria"]["role"] == **role)
        });
        let mut said: Vec<_> = said
            .iter()
            .map(|it| {
                (
                    it["aria"]["label"].as_str().unwrap(),
                    it["aria"]["description"].as_str(),
                )
            })
            .collect();
        said.sort_unstable();
        let mut expected = vec![
            ("Add", Some("Add a file")),
            ("Close", None),
            ("Keep", Some("For a day")),
            ("More", Some("Opens the browser")),
            ("One", Some("Below\nWhy radio")),
            ("One", Some("Why segment")),
            ("Part", Some("Why part")),
            ("Plus", None),
            ("Resume", Some("Connect first")),
            ("Same part", None),
            ("Tool", Some("Why tool")),
            ("Two", None),
            ("Two", None),
        ];
        // Where the header has the buttons of the window.
        if window.try_find("window-close").is_some() {
            expected.extend(["Close", "Maximize", "Minimize"].map(|it| (it, None)));
            expected.sort_unstable();
        }
        assert_eq!(said, expected);
    })
    .unwrap();
}

#[gpui_kit::test]
fn more_than_one_row_can_be_chosen(cx: &mut TestAppContext) {
    let (window, page) = files(cx);
    cx.update_window(window.into(), |_, window, cx| {
        let click = |row: &'static str, modifiers, window: &mut Window, cx: &mut App| {
            settle(window, cx);
            let options = ClickOptions::new().with_modifiers(modifiers);
            window.click_with_options(row, options, cx);
            settle(window, cx);
        };
        let (none, shift) = (Modifiers::default(), Modifiers::shift());
        let one = Modifiers::secondary_key(cx);
        click("table-row-2", none, window, cx);
        click("table-row-5", shift, window, cx);
        assert_eq!(page.read(cx).chosen(), [2, 3, 4, 5]);
        click("table-row-3", one, window, cx);
        click("table-row-8", one, window, cx);
        assert_eq!(page.read(cx).chosen(), [2, 4, 5, 8]);
        window.press("shift-down", cx);
        settle(window, cx);
        window.press("shift-down", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen(), [2, 4, 5, 8, 9, 10]);
        window.press("shift-up", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen(), [2, 4, 5, 8, 9]);

        // A press on one of them waits for the release, so that an app can drag
        // them all.
        let at = window.find("table-row-4").bounds().center();
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            click_count: 1,
            ..Default::default()
        };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen().len(), 5);
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            click_count: 1,
            ..Default::default()
        };
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen(), [4]);

        window.press("down", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen(), [5]);
        window.press("secondary-a", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen().len(), 50);
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_control_in_a_row_keeps_its_press_and_its_keys(cx: &mut TestAppContext) {
    let (window, page) = files(cx);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        window.click("table-row-1", cx);
        settle(window, cx);
        window.click(("retry", 3_usize), cx);
        settle(window, cx);
        window.double_click(("retry", 3_usize), cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen(), [1]);
        let log = page.read(cx).log.clone();
        assert!(
            !log.is_empty() && log.iter().all(|it| it == "retry 3"),
            "{log:?}"
        );
        window.double_click("table-row-6", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).log.last().unwrap(), "open 6");
        assert_eq!(page.read(cx).chosen(), [6]);

        // The line between the two arrows is the stepper, too.
        page.update(cx, |page, _| page.log.clear());
        let (less, more) = (("step", 0_usize), ("step", 1_usize));
        let (less, more) = (window.find(less).bounds(), window.find(more).bounds());
        let between = point(more.center().x, (more.bottom() + less.top()) / 2.);
        for at in [more.center(), between, less.center()] {
            for click_count in [1, 2] {
                let down = MouseDownEvent {
                    button: MouseButton::Left,
                    position: at,
                    click_count,
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::MouseDown(down), cx);
                let up = MouseUpEvent {
                    button: MouseButton::Left,
                    position: at,
                    click_count,
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::MouseUp(up), cx);
                settle(window, cx);
            }
        }
        assert_eq!(page.read(cx).chosen(), [6]);
        let log = page.read(cx).log.clone();
        assert!(log.iter().all(|it| it.starts_with("step")), "{log:?}");
        assert!(log.len() >= 4, "{log:?}");

        let name = page.read(cx).name.clone();
        window.focus(&name.read(cx).focus_handle(cx), cx);
        settle(window, cx);
        window.press("down", cx);
        window.press("secondary-a", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen(), [6]);
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_right_button_opens_a_menu_and_chooses_nothing(cx: &mut TestAppContext) {
    let (window, page) = files(cx);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        window.click("table-row-1", cx);
        settle(window, cx);
        window.right_click("table-row-4", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).log, ["menu Some(4)"]);
        assert_eq!(page.read(cx).chosen(), [1]);
        assert!(window.try_find(("menu", 0_usize)).is_some());
        window.press("escape", cx);
        settle(window, cx);
        assert!(window.try_find(("menu", 0_usize)).is_none());
        // The table has the keyboard again.
        window.press("down", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).chosen(), [2]);
    })
    .unwrap();
}

/// A table whose rows and columns can be dragged, on a ground that hears of
/// presses.
struct Queue {
    chosen: Selection,
    names: Vec<usize>,
    widths: [f32; 2],
    is_marked: bool,
    is_keyed: bool,
    count: Entity<InputState>,
    log: Vec<SharedString>,
}

impl Queue {
    fn say(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.log.push(what.into());
        cx.notify();
    }
}

impl Render for Queue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let names = self.names.clone();
        let rows = move |at: usize, _: &mut Window, _: &mut App| {
            let name = div().id(("grip", at)).w(px(30.)).child("::");
            let name = name
                .on_drag(at, |_, _, _, cx| cx.new(|_| gpui_kit::Empty))
                .test_support();
            let retry = Button::new(("retry", at), "Retry").small();
            let cells = vec![
                Cell::new(format!("job {}", names[at])).child(name),
                Cell::element("Retry", retry.on_click(|_, _, _| {})),
                Cell::new("9 KB"),
            ];
            match at {
                1 => vec![
                    cells.into_iter().next().unwrap(),
                    Cell::new("long").spans(2),
                ],
                _ => cells,
            }
        };
        let columns = [
            Column::new("Name").sorts(Order::Up),
            Column::new("State").width(self.widths[0]),
            Column::new("Size").width(self.widths[1]),
        ];
        let table = Table::new("queue", "Queue", columns)
            .rows(self.names.len(), rows)
            .ruled()
            .total([Cell::new("9 jobs").spans(3)])
            .on_sort(cx.processor(|this: &mut Self, by, _, cx| this.say(format!("{by:?}"), cx)))
            .selected_rows(self.chosen.clone())
            .on_select_rows(cx.processor(|this: &mut Self, rows: Selection, _, cx| {
                this.chosen = rows;
                cx.notify();
            }))
            .on_resize(cx.processor(|this: &mut Self, (at, width), _, cx| {
                this.widths[at - 1] = width;
                cx.notify();
            }));
        let table = match self.is_marked {
            true => table.drag_selects(),
            false => {
                let moves = |this: &mut Self,
                             (rows, to): (Selection, usize),
                             _: &mut Window,
                             cx: &mut Context<Self>| {
                    this.say(format!("{:?} to {to}", rows.iter().collect::<Vec<_>>()), cx);
                };
                let (movable, keys) = (self.names.clone(), self.names.clone());
                let table = table.movable(move |row| movable[row] > 2);
                let table = table.on_move(cx.processor(moves));
                match self.is_keyed {
                    true => table.row_key(move |row| keys[row]),
                    false => table,
                }
            }
        };
        let press = cx.processor(|this: &mut Self, (), window: &mut Window, cx| {
            if !window.default_prevented() {
                this.say("ground", cx);
            }
        });
        div()
            .size_full()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                press((), window, cx)
            })
            .child(div().h(px(300.)).child(table))
            .child(
                div()
                    .flex()
                    .child(Button::new("other", "Download"))
                    .child(Button::new("off", "Upload").disabled(true))
                    .child(Checkbox::new("check", "Check", true).disabled(true))
                    .child(Switch::new("switch", "Switch", true, |_, _, _| {}).disabled(true))
                    .child(
                        PopupButton::new(
                            "popup",
                            "Popup",
                            "a",
                            [Choice::new("a", "A")],
                            |_, _, _| {},
                        )
                        .disabled(true),
                    )
                    .child(
                        Segmented::new(
                            "segments",
                            "Segments",
                            "a",
                            [Choice::new("a", "A")],
                            |_, _, _| {},
                        )
                        .disabled(true),
                    )
                    .child(IconButton::new("icon", Icon::Trash, "Remove"))
                    .child(Stepper::new("step", "Count", &self.count, |_, _, _| {})),
            )
    }
}

fn queue(cx: &mut TestAppContext, is_marked: bool) -> (WindowHandle<Root>, Entity<Queue>) {
    cx.update(|cx| {
        gpui_lamina::draw_all();
        gpui_lamina::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut page = None;
    let window = cx.open_window(size(px(500.), px(400.)), |window, cx| {
        let view = cx.new(|cx| Queue {
            chosen: Selection::default(),
            names: (0..30).collect(),
            widths: [100., 80.],
            is_marked,
            is_keyed: false,
            count: cx.new(|cx| InputState::new(window, cx)),
            log: Vec::new(),
        });
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    (window, page.unwrap())
}

/// Presses, goes from place to place and releases, with those keys held.
fn swipe(path: &[Point<Pixels>], modifiers: Modifiers, window: &mut Window, cx: &mut App) {
    carry(path, modifiers, window, cx);
    release(*path.last().unwrap(), window, cx);
}

fn release(position: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::default(),
        click_count: 1,
    };
    window.dispatch_event(PlatformInput::MouseUp(up), cx);
    settle(window, cx);
}

/// The same without the release.
fn carry(path: &[Point<Pixels>], modifiers: Modifiers, window: &mut Window, cx: &mut App) {
    settle(window, cx);
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position: path[0],
        modifiers,
        click_count: 1,
        first_mouse: false,
    };
    window.dispatch_event(PlatformInput::MouseDown(down), cx);
    settle(window, cx);
    for position in &path[1..] {
        let event = MouseMoveEvent {
            position: *position,
            pressed_button: Some(MouseButton::Left),
            modifiers,
        };
        window.dispatch_event(PlatformInput::MouseMove(event), cx);
        settle(window, cx);
    }
}

/// A place in a row that is on no control.
fn in_row(row: usize, window: &Window) -> Point<Pixels> {
    let bounds = window
        .find(SharedString::from(format!("queue-row-{row}")))
        .bounds();
    point(bounds.right() - px(20.), bounds.center().y)
}

#[gpui_kit::test]
fn a_rectangle_chooses_the_rows_it_touches(cx: &mut TestAppContext) {
    let (window, page) = queue(cx, true);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        let rows = |cx: &App| page.read(cx).chosen.iter().collect::<Vec<_>>();
        let at: Vec<_> = (0..8).map(|row| in_row(row, window)).collect();
        let none = Modifiers::default();
        swipe(&[at[5], at[3], at[1], at[2]], none, window, cx);
        assert_eq!(rows(cx), [2, 3, 4, 5]);
        swipe(&[at[1], at[3]], Modifiers::secondary_key(cx), window, cx);
        assert_eq!(rows(cx), [1, 4, 5]);
        swipe(&[at[7], at[6]], Modifiers::shift(), window, cx);
        assert_eq!(rows(cx).last(), Some(&6));
        // A click is none.
        swipe(&[at[4], at[4] + point(px(1.), px(1.))], none, window, cx);
        assert_eq!(rows(cx), [4]);
        page.update(cx, |page, cx| {
            page.chosen = Selection::default();
            cx.notify();
        });
        swipe(&[at[2], at[5]], Modifiers::shift(), window, cx);
        assert_eq!(rows(cx), [2, 3, 4, 5]);
        swipe(&[at[4]], none, window, cx);
        // What the app drags, and a button, are not for the rectangle.
        for from in ["grip", "retry"] {
            let from = window.find((from, 6_usize)).bounds().center();
            swipe(&[from, from - point(px(0.), px(60.))], none, window, cx);
            assert!(rows(cx).len() == 1, "{:?}", rows(cx));
        }
        // From below the rows the choice stays with a key, as in AppKit.
        page.update(cx, |page, cx| {
            page.names.truncate(6);
            page.chosen = [0, 4].into_iter().collect();
            cx.notify();
        });
        for keys in [Modifiers::secondary_key(cx), Modifiers::shift()] {
            swipe(&[at[7]], keys, window, cx);
            assert_eq!(rows(cx), [0, 4]);
            carry(&[at[7], at[4]], keys, window, cx);
            assert_eq!(rows(cx), [0, 5]);
            release(at[4], window, cx);
            swipe(&[at[7], at[4], at[5], at[7]], keys, window, cx);
            assert_eq!(rows(cx), [0, 5]);
            swipe(&[at[7], at[4]], keys, window, cx);
        }
        assert_eq!(rows(cx), [0, 4]);
        swipe(&[at[7]], none, window, cx);
        assert_eq!(rows(cx), [0; 0]);
        // Rows that went away meanwhile are not chosen, also when none is left.
        for left in [3, 0] {
            carry(&[at[2], at[6]], Modifiers::secondary_key(cx), window, cx);
            page.update(cx, |page, cx| {
                page.names.truncate(left);
                page.chosen = Selection::default();
                cx.notify();
            });
            settle(window, cx);
            release(at[0] - point(px(0.), px(20.)), window, cx);
            assert!(rows(cx).iter().all(|it| *it < left), "{:?}", rows(cx));
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn rows_go_to_another_place(cx: &mut TestAppContext) {
    let (window, page) = queue(cx, false);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        let at: Vec<_> = (0..9).map(|row| in_row(row, window)).collect();
        let none = Modifiers::default();
        let log = |cx: &mut App| page.update(cx, |page, _| std::mem::take(&mut page.log));
        let rows = |cx: &App| page.read(cx).chosen.iter().collect::<Vec<_>>();
        let below = point(px(0.), px(8.));
        swipe(&[at[4], at[5], at[6] + below], none, window, cx);
        assert_eq!(log(cx), ["[4] to 7"]);
        assert!(rows(cx).is_empty());
        // The press waits for the release.
        carry(&[at[4]], none, window, cx);
        assert!(rows(cx).is_empty());
        swipe(&[at[4]], none, window, cx);
        assert_eq!(rows(cx), [4]);
        page.update(cx, |page, cx| {
            page.chosen = [1, 4, 5].into_iter().collect();
            cx.notify();
        });
        swipe(&[at[5], at[7] + below], none, window, cx);
        assert_eq!(log(cx), ["[4, 5] to 8"]);
        // Where they are, between those that stay, beside the table, and after
        // Escape nothing goes anywhere.
        swipe(&[at[4], at[7], at[4]], none, window, cx);
        swipe(&[at[4], at[0] + below], none, window, cx);
        swipe(&[at[4], at[4] - point(px(900.), px(0.))], none, window, cx);
        swipe(&[at[1], at[6]], none, window, cx);
        carry(&[at[4], at[7]], none, window, cx);
        window.press("escape", cx);
        release(at[8] + below, window, cx);
        // Nor when a row went away meanwhile.
        carry(&[at[4], at[7]], none, window, cx);
        page.update(cx, |page, cx| {
            page.names.pop();
            cx.notify();
        });
        settle(window, cx);
        release(at[7] + below, window, cx);
        let button = window.find(("retry", 4_usize)).bounds().center();
        swipe(&[button, at[7]], none, window, cx);
        assert_eq!(log(cx), [""; 0]);
    })
    .unwrap();
}

#[gpui_kit::test]
fn rows_with_keys_go_on_in_a_list_that_changes(cx: &mut TestAppContext) {
    let (window, page) = queue(cx, false);
    cx.update_window(window.into(), |_, window, cx| {
        page.update(cx, |page, _| page.is_keyed = true);
        settle(window, cx);
        let at: Vec<_> = (0..9).map(|row| in_row(row, window)).collect();
        let below = point(px(0.), px(8.));
        // Drags the job in row 5, with that in row 4 and 6 if they are chosen,
        // while the list becomes another one.
        let drags = |chosen: &[usize], names: &[usize], window: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| {
                (page.names, page.chosen) = ((0..12).collect(), chosen.iter().copied().collect());
                cx.notify();
            });
            carry(&[at[5], at[7]], Modifiers::default(), window, cx);
            page.update(cx, |page, cx| {
                page.names = names.to_vec();
                page.chosen = Selection::default();
                cx.notify();
            });
            settle(window, cx);
            release(at[7] + below, window, cx);
            page.update(cx, |page, _| std::mem::take(&mut page.log))
        };
        let less = [0, 1, 2, 4, 5, 6, 7, 8, 9, 10];
        assert_eq!(drags(&[], &less, window, cx), ["[4] to 8"]);
        let more = [20, 21, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        // They are at that place by now.
        assert_eq!(drags(&[4, 5, 6], &more, window, cx), [""; 0]);
        let turned = [5, 1, 2, 3, 0, 4, 9, 8, 7, 6];
        assert_eq!(drags(&[4, 5, 6], &turned, window, cx), ["[0, 5, 9] to 8"]);
        // Without the one that was pressed, and without all of them.
        let others = [0, 1, 2, 3, 4, 6, 7, 8, 9, 10];
        assert_eq!(drags(&[4, 5, 6], &others, window, cx), ["[4, 5] to 8"]);
        assert_eq!(drags(&[5], &others, window, cx), [""; 0]);
        assert_eq!(drags(&[5], &[], window, cx), [""; 0]);
        // A click is for the row that was pressed.
        for (names, chosen) in [
            (&less[..], &[][..]),
            (&others[..5], &[]),
            (&more[2..], &[5]),
        ] {
            page.update(cx, |page, cx| {
                (page.names, page.chosen) = ((0..12).collect(), Selection::default());
                cx.notify();
            });
            carry(&[at[5]], Modifiers::default(), window, cx);
            page.update(cx, |page, cx| {
                page.names = names.to_vec();
                cx.notify();
            });
            settle(window, cx);
            release(at[5], window, cx);
            assert!(page.read(cx).chosen.iter().eq(chosen.iter().copied()));
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_line_between_two_titles_goes_with_the_pointer(cx: &mut TestAppContext) {
    let (window, page) = queue(cx, true);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        let edge = |at: usize, window: &Window| {
            let bounds = window.find((SharedString::from("queue"), at)).bounds();
            point(bounds.right(), bounds.center().y)
        };
        let none = Modifiers::default();
        for (line, by) in [(0, 30.), (1, -25.), (0, -50.)] {
            let from = edge(line, window) - point(px(1.), px(0.));
            swipe(&[from, from + point(px(by), px(0.))], none, window, cx);
            let to = edge(line, window) - point(px(1.), px(0.));
            assert!(
                (to.x - from.x - px(by)).abs() < px(1.),
                "{line} {by}: {to:?}"
            );
        }
        // Not over the room that the first column needs, and no sort.
        let from = edge(0, window);
        swipe(&[from, from - point(px(900.), px(0.))], none, window, cx);
        assert_eq!(edge(0, window).x, px(10. + 60.));
        assert_eq!(page.read(cx).log, [""; 0]);
        // The wide cell ends where the last column does.
        window.click((SharedString::from("queue"), 0_usize), cx);
        assert_eq!(page.read(cx).log, ["(0, Up)"]);
    })
    .unwrap();
}

#[gpui_kit::test]
fn only_a_press_on_the_ground_gets_there(cx: &mut TestAppContext) {
    let (window, page) = queue(cx, true);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        let mut places = vec![in_row(2, window)];
        for at in 0..3_usize {
            let title = window.find((SharedString::from("queue"), at)).bounds();
            places.extend([title.center(), title.top_right()]);
        }
        places.push(window.find(("retry", 3_usize)).bounds().center());
        let table = window.find("queue").bounds();
        places.push(table.bottom_left() + point(px(30.), px(-8.)));
        places.push(table.bottom_right() - point(px(5.), px(100.)));
        places.push(table.origin + point(px(3.), px(100.)));
        let mut leaks = Vec::new();
        for id in [
            "other", "icon", "off", "check", "switch", "popup", "segments",
        ] {
            places.push(window.find(id).bounds().center());
        }
        places.push(window.find(("step", 1_usize)).bounds().center());
        for (number, at) in places.into_iter().enumerate() {
            swipe(&[at], Modifiers::default(), window, cx);
            if page
                .update(cx, |page, _| std::mem::take(&mut page.log))
                .contains(&"ground".into())
            {
                leaks.push((number, at));
            }
        }
        assert!(leaks.is_empty(), "{leaks:?}");
        swipe(
            &[point(px(400.), px(380.))],
            Modifiers::default(),
            window,
            cx,
        );
        assert_eq!(page.read(cx).log, ["ground"]);
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_table_without_room_scrolls_sideways(cx: &mut TestAppContext) {
    let (window, _) = body(cx, 200.);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        let title = |at: usize| ElementId::from((SharedString::from("table"), at));
        assert!(window.find(title(2)).bounds().right() > px(200.));
        let wheel = ScrollEvent {
            position: point(px(100.), px(100.)),
            delta: ScrollDelta::Pixels(point(px(-500.), px(0.))),
            ..Default::default()
        };
        window.dispatch_event(PlatformInput::Scroll(wheel), cx);
        settle(window, cx);
        // Inside, with the same room as at the left.
        assert_eq!(window.find(title(2)).bounds().right(), px(190.));
        assert_eq!(window.find("table-row-1").bounds().right(), px(190.));
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_graph_finds_the_moment_and_holds_it(cx: &mut TestAppContext) {
    let (window, page) = body(cx, 548.);
    cx.update_window(window.into(), |_, window, cx| {
        settle(window, cx);
        let place = window.find("graph").bounds();
        assert_eq!(place.size.width, px(500.));
        let go = |x: f32, window: &mut Window, cx: &mut App| {
            let position = point(px(x), place.center().y);
            let go = MouseMoveEvent {
                position,
                ..Default::default()
            };
            window.dispatch_event(PlatformInput::MouseMove(go), cx);
            settle(window, cx);
        };
        go(101., window, cx);
        assert_eq!(page.read(cx).pointed, Some(20.));
        assert_eq!(window.find("graph").value(), Some("now, 4"));
        assert_eq!(window.find("graph").bounds(), place);
        // Once for each point.
        go(102., window, cx);
        assert_eq!(page.read(cx).told, 1);
        // There is no record.
        go(250., window, cx);
        assert_eq!(page.read(cx).pointed, None);
        go(401., window, cx);
        assert_eq!(page.read(cx).pointed, Some(80.));
        go(540., window, cx);
        assert_eq!(page.read(cx).pointed, None);

        window.focus_next(cx);
        window.focus_next(cx);
        settle(window, cx);
        window.press("left", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).held, Some(100.));
        window.press("left", cx);
        settle(window, cx);
        assert_eq!(page.read(cx).held, Some(99.));
        window.press("escape", cx);
        assert_eq!(page.read(cx).held, None);
        window.click("low-remove", cx);
        assert!(page.read(cx).is_removed);
    })
    .unwrap();
}
