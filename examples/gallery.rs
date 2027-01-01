//! Shows every control. `LAMINA_THEME=dark` shows them on a dark window, and
//! `LAMINA_HEADER=drawn`, `LAMINA_MENU=drawn` and `LAMINA_SHEET=drawn` show the
//! header, the menus and the sheets of the systems that have none.

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, WindowBounds, WindowOptions, div, px,
    size as area,
};
use gpui_lamina::form::Choice;
use gpui_lamina::theme::size;
use gpui_lamina::{
    Alert, Badge, Button, Capsule, CapsuleButton, Checkbox, Entry, Floating, Glyph, Group, Header,
    HeaderButton, HeaderPanel, HeaderSearch, HeaderTab, HeaderTitle, Icon, IconButton, LinkButton,
    ListRow, MenuButton, Message, Notice, PathField, Popover, PopupButton, ProgressBar, Radio,
    RadioGroup, Row, SearchField, Segmented, Sheet, Slider, StatusDot, Stepper, Switch, TextArea,
    TextField, Tone, Tooltip, WindowControls, icon, icons::Icons, menu, menu_bar, palette,
    section_label, sheet, spinner, theme,
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
enum Speed {
    Slow,
    Normal,
    Fast,
}

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Question,
    Settings,
}

/// The panels of the header.
#[derive(Clone, Copy, PartialEq)]
enum Under {
    Title,
    Usb,
    Notes,
}

struct Gallery {
    under: Option<Under>,
    is_paused: bool,
    attached: usize,
    is_open: bool,
    row: usize,
    folder: Entity<InputState>,
    copy: Entity<InputState>,
    name: Entity<InputState>,
    small: Entity<InputState>,
    search: Entity<InputState>,
    find: Entity<InputState>,
    long: Entity<InputState>,
    is_shown: bool,
    fixed: Entity<InputState>,
    path: Entity<InputState>,
    notes: Entity<TextareaState>,
    count: Entity<InputState>,
    number: i32,
    speed: Speed,
    level: f32,
    checked: bool,
    is_on: bool,
    sheet: Option<Open>,
    sheet_focus: FocusHandle,
    last: SharedString,
}

impl Gallery {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_appearance(window, |_, window, cx| {
            theme::follow(window.appearance(), cx);
        })
        .detach();
        Self {
            under: None,
            is_paused: false,
            attached: 1,
            is_open: false,
            row: 0,
            folder: cx.new(|cx| InputState::new(window, cx).placeholder("Folder")),
            copy: cx.new(|cx| InputState::new(window, cx).default_value("Example copy")),
            name: cx.new(|cx| InputState::new(window, cx).placeholder("Name")),
            small: cx.new(|cx| InputState::new(window, cx).placeholder("Name")),
            search: cx.new(|cx| InputState::new(window, cx).placeholder("Search")),
            find: cx.new(|cx| InputState::new(window, cx).placeholder("Search")),
            long: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value("/Users/somebody/Documents/disk image.iso")
            }),
            is_shown: true,
            fixed: cx.new(|cx| InputState::new(window, cx).default_value("Fixed")),
            notes: cx
                .new(|cx| TextareaState::new(window, cx).default_value("First line\nSecond line")),
            path: cx.new(|cx| InputState::new(window, cx).placeholder("File")),
            count: cx.new(|cx| InputState::new(window, cx).default_value("4")),
            number: 4,
            speed: Speed::Normal,
            level: 0.4,
            checked: true,
            is_on: true,
            sheet: None,
            sheet_focus: cx.focus_handle(),
            last: "Nothing chosen yet".into(),
        }
    }

    fn say(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.last = text.into();
        cx.notify();
    }

    fn show(&mut self, sheet: Open, window: &mut Window, cx: &mut Context<Self>) {
        self.sheet = Some(sheet);
        window.focus(&self.sheet_focus, cx);
        cx.notify();
    }

    fn header(&self, cx: &Context<Self>) -> Header {
        let p = palette(cx);
        let pause = match self.is_paused {
            true => HeaderButton::new("pause", Glyph::from(Icon::Play).filled(), "Continue"),
            false => HeaderButton::new("pause", Glyph::from(Icon::Pause).filled(), "Pause"),
        };
        let pause = pause.on_click(act(cx, |this, cx| {
            this.is_paused = !this.is_paused;
            cx.notify();
        }));
        let (status, dot) = match self.is_paused {
            true => ("Paused", p.warn),
            false => ("Running", p.ok),
        };
        let mut machine = self.entries(cx);
        let copy = act(cx, |this, cx| this.open(Under::Title, cx));
        machine.insert(0, Entry::new("Copy…", copy));
        Header::new("header")
            .title(
                HeaderTitle::new("Example", status)
                    .dot(dot)
                    .menu(machine)
                    .panel(self.panel(Under::Title, cx)),
            )
            .group([HeaderButton::new("work", Icon::Layers, "Copying 40 %")
                .worded_as("Copying 100 %")
                .progress(0.4)])
            .group([
                pause,
                HeaderButton::new("restart", Icon::RotateCcw, "Restart")
                    .tip(match self.is_paused {
                        true => "Restart: it is paused",
                        false => "Restart (⌘R)",
                    })
                    .disabled(self.is_paused),
                HeaderButton::new("power", Icon::Power, "Power Off")
                    .on_click(act(cx, |this, cx| this.say("Power Off", cx))),
            ])
            .group([
                HeaderButton::new("snapshots", Icon::Layers, "Snapshots")
                    .marked(true)
                    .menu(self.entries(cx)),
                HeaderButton::new("usb", Icon::Usb, "USB")
                    .badge(self.attached)
                    .on_click(act(cx, |this, cx| this.open(Under::Usb, cx)))
                    .panel(self.panel(Under::Usb, cx)),
            ])
            .group([HeaderButton::new("notes", Icon::TriangleAlert, "2 Notes")
                .worded()
                .on_click(act(cx, |this, cx| this.open(Under::Notes, cx)))
                .panel(self.panel(Under::Notes, cx))])
            .group([HeaderButton::text("connect", "Connect")
                .on_click(act(cx, |this, cx| this.say("Connect", cx)))])
            .group([HeaderButton::new("details", Icon::PanelRight, "Details")
                .pressed(self.is_shown)
                .on_click(act(cx, |this, cx| {
                    this.is_shown = !this.is_shown;
                    cx.notify();
                }))])
            .search(HeaderSearch::new(&self.find, "Search"))
            .disabled(self.sheet.is_some())
    }

    fn open(&mut self, under: Under, cx: &mut Context<Self>) {
        self.under = Some(under);
        cx.notify();
    }

    fn panel(&self, under: Under, cx: &Context<Self>) -> Option<HeaderPanel> {
        if self.under != Some(under) {
            return None;
        }
        let close = act(cx, |this, cx| {
            this.under = None;
            cx.notify();
        });
        let title = |text: &'static str| div().text_size(px(size::HEADLINE)).child(text);
        let content = div().flex().flex_col().gap(px(10.)).p(px(14.));
        Some(match under {
            Under::Title => {
                let content = content
                    .child(title("Copy “Example”"))
                    .child(TextField::new(&self.copy, "Name"))
                    .child(div().flex().justify_end().child(
                        Button::new("copy", "Copy").primary().on_click(cx.listener(
                            |this, _, _, cx| {
                                this.under = None;
                                let name = this.copy.read(cx).value();
                                this.say(format!("Copied as {name}"), cx);
                            },
                        )),
                    ));
                HeaderPanel::new(280., content, close).focus(&self.copy.focus_handle(cx))
            }
            Under::Usb => {
                let attached = (0..self.attached).map(|index| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(icon(Icon::Folder, 14., palette(cx).text3))
                        .child(format!("Folder {}", index + 1))
                });
                let content = content
                    .child(title("USB"))
                    .child(PopupButton::new(
                        "usb-speed",
                        "Speed",
                        self.speed,
                        speeds(),
                        cx.processor(|this: &mut Self, speed, _, cx| {
                            this.speed = speed;
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(TextField::new(&self.folder, "Folder"))
                            .child(Button::new("attach", "Attach").on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.attached += 1;
                                    cx.notify();
                                },
                            )))
                            .child(Button::new("eject", "Eject").on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.attached = 0;
                                    cx.notify();
                                },
                            ))),
                    )
                    .children(attached);
                HeaderPanel::new(360., content, close)
            }
            Under::Notes => HeaderPanel::new(
                300.,
                content
                    .child(title("2 Notes"))
                    .child("The disk is almost full.")
                    .child("The clock of the machine is slow."),
                close,
            ),
        })
    }

    fn entries(&self, cx: &Context<Self>) -> Vec<Entry> {
        let entry = |name: &'static str| {
            let this = cx.weak_entity();
            Entry::new(name, move |_, cx| {
                // The window can be gone.
                let _ = this.update(cx, |this, cx| this.say(name, cx));
            })
        };
        vec![
            entry("Edit…"),
            entry("Duplicate"),
            entry("Not now")
                .disabled(true)
                .tip("The machine has to be off for this"),
            Entry::submenu(
                "Move to",
                vec![
                    entry("Desktop").checked(true),
                    entry("Documents"),
                    Entry::separator(),
                    Entry::submenu("Another disk", vec![entry("Data"), entry("Backup")]),
                ],
            ),
            Entry::separator(),
            Entry::note("This cannot be undone"),
            entry("Remove…"),
        ]
    }

    fn buttons(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        vec![
            row("Push buttons")
                .child(Button::new("plain", "Cancel"))
                .child(Button::new("primary", "Save").primary())
                .child(
                    Button::new("sheet", "Delete…")
                        .destructive()
                        .icon(Icon::Trash)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.show(Open::Question, window, cx);
                        })),
                )
                .child(Button::new("form", "Settings…").on_click(
                    cx.listener(|this, _, window, cx| this.show(Open::Settings, window, cx)),
                ))
                .child(
                    Button::new("preferences", "Preferences…")
                        .on_click(|_, _, cx| Preferences::open(cx)),
                )
                .child(Button::new("off", "Disabled").disabled(true))
                .into_any_element(),
            row("Large")
                .child(
                    Button::new("large", "Start")
                        .primary()
                        .large()
                        .icon(Icon::Play),
                )
                .child(Button::new("large-plain", "Choose…").large())
                .into_any_element(),
            row("In rows and bars")
                .child(IconButton::new("add", Icon::Plus, "Add"))
                .child(IconButton::new("settings", Icon::Settings, "Settings"))
                .child(IconButton::new("no-camera", Icon::Camera, "Screenshot").disabled(true))
                .child(
                    Capsule::new("bar")
                        .label("Machine")
                        .child(CapsuleButton::new("bar-pause", Icon::Pause, "Pause"))
                        .child(CapsuleButton::new("bar-reset", Icon::RotateCcw, "Reset")),
                )
                .into_any_element(),
            row("Menus")
                .child(MenuButton::new("menu", "More", self.entries(cx)).icon(Icon::Ellipsis))
                .child(
                    MenuButton::sign("sign", Icon::Camera, "Screenshot", self.entries(cx)).below(),
                )
                .child(PopupButton::new(
                    "popup",
                    "Speed",
                    self.speed,
                    speeds(),
                    cx.processor(|this: &mut Self, speed, _, cx| {
                        this.speed = speed;
                        cx.notify();
                    }),
                ))
                .into_any_element(),
        ]
    }

    /// A menu with all that an entry can have.
    fn extras(&self, cx: &Context<Self>) -> Vec<Entry> {
        let entry =
            |name: &'static str| Entry::new(name, act(cx, move |this, cx| this.say(name, cx)));
        vec![
            entry("New Window").icon(Icon::Plus).shortcut("⌘N"),
            entry("Save As…").shortcut("⇧⌘S"),
            Entry::separator(),
            Entry::note("Speed"),
            entry("Slow").detail("Checks every step"),
            entry("Normal").checked(true),
            entry("Fast").detail("Skips the checks").disabled(true),
            Entry::separator(),
            Entry::submenu("Open With", vec![entry("Terminal"), entry("Finder")])
                .icon(Icon::Folder),
            entry("Delete…").icon(Icon::Trash),
        ]
    }

    fn popover(&self, cx: &Context<Self>) -> Div {
        let toggle = |open| {
            cx.processor(move |this: &mut Self, (), _, cx| {
                this.is_open = open;
                cx.notify();
            })
        };
        let (show, close) = (toggle(true), toggle(false));
        let panel = || {
            Popover::new("size-panel", 220., move |window, cx| close((), window, cx)).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .p(px(14.))
                    .child(div().text_size(px(size::HEADLINE)).child("Size"))
                    .child(ProgressBar::new("size", "Size", Some(0.6)))
                    .child("12.4 GB of 20 GB"),
            )
        };
        div()
            .relative()
            .child(
                Button::new("size-button", "Size…")
                    .on_click(move |_, window, cx| show((), window, cx)),
            )
            .children(self.is_open.then(panel))
    }

    /// Lines of a list, and what stands alone.
    fn more(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let p = palette(cx);
        let line = |index: usize, name: &'static str| {
            ListRow::new(("line", index), name)
                .icon(Icon::Monitor)
                .selected(self.row == index)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.row = index;
                    cx.notify();
                }))
        };
        vec![
            row("Panels")
                .child(self.popover(cx))
                .child(MenuButton::new("extras", "Extras", self.extras(cx)).below())
                .child(LinkButton::new("back", "Back").icon(Icon::ChevronLeft))
                .child(Radio::new("radio", "Alone", true))
                .into_any_element(),
            row("Window")
                .child(WindowControls::new("lights").on_close(|_, _| {}))
                .child(LinkButton::new("more", "Learn More"))
                .into_any_element(),
            row("Small signs")
                .child(StatusDot::new(p.ok))
                .child(StatusDot::new(p.text3).hollow(true))
                .child(Badge::new("COPY"))
                .child(
                    IconButton::new("on", Icon::Star, "Favourite")
                        .small()
                        .active(true),
                )
                .child(Tooltip::new("A tooltip"))
                .child(Capsule::new("tools").child(
                    CapsuleButton::new("layers", Icon::Layers, "Layers").menu(self.entries(cx)),
                ))
                .child(Capsule::new("words").child(CapsuleButton::text("live", "Live").dot(p.err)))
                .into_any_element(),
            div()
                .flex()
                .flex_col()
                .child(line(0, "First").detail("Running").tone(Tone::Ok))
                .child(
                    line(1, "Second")
                        .detail("Powered off")
                        .child(Badge::new("COPY"))
                        .child(
                            MenuButton::sign("row", Icon::Ellipsis, "Commands", self.entries(cx))
                                .below()
                                .borderless(),
                        )
                        .leads_on(),
                )
                .child(line(2, "Third").low())
                .into_any_element(),
            Notice::new("box", "Free some space before you go on.")
                .title("The disk is almost full")
                .tone(Tone::Danger)
                .boxed()
                .into_any_element(),
        ]
    }

    fn values(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let choose = || {
            cx.processor(|this: &mut Self, speed, _, cx| {
                this.speed = speed;
                cx.notify();
            })
        };
        vec![
            row("Text field")
                .child(TextField::new(&self.name, "Name").width(110.))
                .child(div().flex_none().w(px(130.)).child(TextArea::new(
                    &self.notes,
                    "Notes",
                    56.,
                )))
                .child(
                    TextField::new(&self.fixed, "Fixed")
                        .width(80.)
                        .disabled(true),
                )
                .into_any_element(),
            row("Small fields")
                .child(TextField::new(&self.small, "Name").width(110.).small())
                .child(SearchField::new(&self.search, "Search").width(130.).small())
                .into_any_element(),
            row("Stepper")
                .child(Stepper::new(
                    "count",
                    "Count",
                    &self.count,
                    cx.processor(|this: &mut Self, step: i32, window, cx| {
                        this.number = (this.number + step).clamp(0, 16);
                        let text = this.number.to_string();
                        this.count
                            .update(cx, |input, cx| input.set_value(text, window, cx));
                    }),
                ))
                .into_any_element(),
            row("Switches")
                .child(self.switch("switch", cx))
                .child(Switch::new("off-switch", "Off", false, |_, _, _| {}).disabled(true))
                .into_any_element(),
            row("Path field")
                .child(div().w(px(240.)).child(self.path_field(cx)))
                .into_any_element(),
            row("Slider")
                .child(Slider::new(
                    "level",
                    "Level",
                    self.level,
                    cx.processor(|this: &mut Self, level, _, cx| {
                        this.level = level;
                        cx.notify();
                    }),
                ))
                .child(format!("{:.0} %", self.level * 100.))
                .into_any_element(),
            row("Segments")
                .child(Segmented::new(
                    "segments",
                    "Speed",
                    self.speed,
                    speeds(),
                    choose(),
                ))
                .into_any_element(),
            row("Not all of them")
                .child(Segmented::new(
                    "some-segments",
                    "Speed",
                    self.speed,
                    some_speeds(),
                    choose(),
                ))
                .child(PopupButton::new(
                    "some",
                    "Speed",
                    self.speed,
                    some_speeds(),
                    choose(),
                ))
                .into_any_element(),
            row("In columns")
                .child(
                    div().w(px(220.)).child(
                        RadioGroup::new("columns", "Speed", self.speed, some_speeds(), choose())
                            .columns(2),
                    ),
                )
                .into_any_element(),
            row("A text for a long one")
                .child(
                    TextField::new(&self.long, "File")
                        .width(150.)
                        .shown("/Users/…/disk image.iso"),
                )
                .into_any_element(),
            row("Radio buttons")
                .items_start()
                .child(RadioGroup::new(
                    "radios",
                    "Speed",
                    self.speed,
                    speeds(),
                    choose(),
                ))
                .into_any_element(),
            row("Check boxes")
                .items_start()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            Checkbox::new("check", "Keep the disk", self.checked)
                                .note("It stays when the window closes")
                                .on_change(cx.processor(|this: &mut Self, on, _, cx| {
                                    this.checked = on;
                                    cx.notify();
                                })),
                        )
                        .child(Checkbox::new("off-check", "Not available", true).disabled(true)),
                )
                .into_any_element(),
        ]
    }

    fn signs(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = palette(cx);
        vec![
            row("Badges")
                .child(Badge::new("RUNNING").tone(Tone::Ok))
                .child(Badge::new("PAUSED").tone(Tone::Warning))
                .child(Badge::new("FAILED").tone(Tone::Danger))
                .child(Badge::new("BASE").tone(Tone::Accent))
                .into_any_element(),
            Notice::new("notice", "Something is not as it should be.")
                .button(
                    Button::new("notice-do", "Do It")
                        .on_click(cx.listener(|this, _, _, cx| this.say("Did it", cx))),
                )
                .into_any_element(),
            row("Progress")
                .child(
                    div()
                        .flex_1()
                        .child(ProgressBar::new("progress", "Example", Some(0.4))),
                )
                .into_any_element(),
            row("Icons")
                .children(
                    [
                        Icon::CirclePlay,
                        Icon::CirclePause,
                        Icon::CirclePower,
                        Icon::Hourglass,
                        Icon::CircleAlert,
                        Icon::Monitor,
                        Icon::MonitorOff,
                        Icon::Usb,
                        Icon::Cable,
                        Icon::Folder,
                    ]
                    .map(|it| icon(it, 18., p.text2)),
                )
                .child(spinner("work", 18., p.accent, window, cx))
                .into_any_element(),
            Floating::new("message", 320.)
                .child(
                    Message::new("ended", "Cannot pause “Example”", "It does not answer.")
                        .tone(Tone::Danger)
                        .on_close(
                            Icon::Close,
                            "Close",
                            cx.listener(|this, _, _, cx| this.say("Closed", cx)),
                        )
                        .button(Button::new("again", "Try Again").primary()),
                )
                .child(
                    Message::new("done", "The copy is done", "It is in the list now.")
                        .tone(Tone::Ok)
                        .next(true),
                )
                .into_any_element(),
        ]
    }

    fn question(&self, cx: &Context<Self>) -> Alert {
        let answer = |answer: &'static str| {
            act(cx, move |this: &mut Self, cx| {
                this.sheet = None;
                this.say(answer, cx);
            })
        };
        Alert::new("question", "Delete “Example”?")
            .text(
                "Its disk goes to the trash. The copies made from it stay. The space of 12.4 GB \
                 is free when you empty the trash.",
            )
            .destructive("Delete", answer("Deleted"))
            .cancel("Cancel", answer("Cancelled"))
    }

    fn switch(&self, id: &'static str, cx: &Context<Self>) -> Switch {
        let change = cx.processor(|this: &mut Self, on, _, cx| {
            this.is_on = on;
            cx.notify();
        });
        Switch::new(id, "Sound", self.is_on, change)
    }

    fn path_field(&self, cx: &Context<Self>) -> PathField {
        let choose = cx.processor(|this: &mut Self, (), _, cx| this.say("Choose a file", cx));
        PathField::new(&self.path, "Disk", move |window, cx| choose((), window, cx))
    }

    /// A sheet with rows of settings, which scroll under its title.
    fn settings(&self, cx: &Context<Self>) -> Sheet {
        let close = || {
            cx.processor(|this: &mut Self, (), _, cx| {
                this.sheet = None;
                this.say("Closed", cx);
            })
        };
        let escape = Rc::new(close());
        let done = escape.clone();
        let sound = Row::new("Sound")
            .note("What the machine plays")
            .control(self.switch("sound", cx));
        let general = Group::new("General")
            .row(sound)
            .row(Row::new("Disk").wide(self.path_field(cx)))
            .footer("A change counts from the next start.");
        let content = div()
            .id("settings")
            .size_full()
            .overflow_y_scroll()
            .p(px(20.))
            .child(general);
        Sheet::new(&self.sheet_focus, Icon::Settings, "Settings of “Example”")
            .width(560.)
            .content(330., content)
            .leading(Button::new("defaults", "Defaults"))
            .on_dismiss(move |window, cx| {
                let escape = escape.clone();
                sheet::leave(window, cx, move |window, cx| escape((), window, cx));
            })
            .button(
                Button::new("done", "Done")
                    .primary()
                    .on_click(move |_, window, cx| {
                        let done = done.clone();
                        sheet::leave(window, cx, move |window, cx| done((), window, cx));
                    }),
            )
    }
}

fn act(
    cx: &Context<Gallery>,
    act: impl Fn(&mut Gallery, &mut Context<Gallery>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let act = cx.processor(move |this: &mut Gallery, (), _, cx| act(this, cx));
    move |window, cx| act((), window, cx)
}

fn some_speeds() -> [Choice<Speed>; 3] {
    [
        Choice::new(Speed::Slow, "Slow").tone(Tone::Danger),
        Choice::new(Speed::Normal, "Normal"),
        Choice::new(Speed::Fast, "Fast")
            .separated()
            .disabled(true)
            .tip("Not on this machine"),
    ]
}

fn speeds() -> [Choice<Speed>; 3] {
    [
        Choice::new(Speed::Slow, "Slow").note("Checks every step"),
        Choice::new(Speed::Normal, "Normal"),
        Choice::new(Speed::Fast, "Fast"),
    ]
}

fn row(name: &'static str) -> Div {
    div().flex().items_center().gap(px(10.)).child(
        div()
            .w(px(120.))
            .flex_none()
            .text_size(px(size::SMALL))
            .child(name),
    )
}

fn group(title: &'static str, rows: Vec<AnyElement>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(section_label(title, cx))
        .children(rows)
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let left = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(28.))
            .child(group("Buttons and menus", self.buttons(cx), cx))
            .child(group("Signs", self.signs(window, cx), cx))
            .child(menu::context_menu(
                "context",
                div()
                    .p(px(14.))
                    .rounded(px(8.))
                    .bg(p.bg_sidebar)
                    .child("Right-click here"),
                self.entries(cx),
                window,
                cx,
            ))
            .child(div().text_color(p.text3).child(self.last.clone()));
        let right = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(28.))
            .child(group("Values", self.values(cx), cx))
            .child(group("Rows and panels", self.more(cx), cx));
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.text)
            .text_size(px(size::BASE))
            .font(theme(cx).ui_font())
            .child(self.header(cx))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .gap(px(32.))
                    .p(px(28.))
                    .child(left)
                    .child(right),
            )
            .children(self.sheet.map(|it| match it {
                Open::Question => self.question(cx).into_any_element(),
                Open::Settings => self.settings(cx).into_any_element(),
            }))
    }
}

/// A window with tabs in its header.
struct Preferences {
    page: SharedString,
}

impl Preferences {
    fn open(cx: &mut App) {
        let bounds = Bounds::centered(None, area(px(520.), px(260.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(Header::title_bar_with_tabs("Preferences")),
            window_decorations: Header::decorations(),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |_, cx| {
            cx.new(|_| Self {
                page: "general".into(),
            })
        })
        .detach();
    }
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let choose = cx.processor(|this: &mut Self, page, _, cx| {
            this.page = page;
            cx.notify();
        });
        let tabs = [
            HeaderTab::new("general", Icon::Settings, "General"),
            HeaderTab::new("folders", Icon::Folder, "Folders"),
            HeaderTab::new("snapshots", Icon::Layers, "Snapshots"),
        ];
        div()
            .size_full()
            .bg(p.bg)
            .text_color(p.text)
            .text_size(px(size::BASE))
            .font(theme(cx).ui_font())
            .child(Header::new("preferences").tabs(self.page.clone(), tabs, choose))
            .child(div().p(px(28.)).child(format!("Page: {}", self.page)))
    }
}

fn main() {
    gpui_kit::application().with_assets(Icons).run(|cx| {
        gpui_lamina::init(cx);
        menu_bar::install("Gallery", env!("CARGO_PKG_VERSION"), Vec::new(), cx);
        let bounds = Bounds::centered(None, area(px(1240.), px(960.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(Header::title_bar("Gallery")),
            window_decorations: Header::decorations(),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Gallery::new(window, cx))
        })
        .detach();
    });
}
