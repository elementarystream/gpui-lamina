//! An app with its own colours and icons.

use gpui_kit::{
    AppContext as _, AssetSource, Context, IntoElement, ParentElement as _, Render, Result,
    SharedString, Styled as _, Window, WindowOptions, div, px, rgb,
};
use gpui_lamina::icons::Icons;
use gpui_lamina::theme::size;
use gpui_lamina::{
    Button, Checkbox, Glyph, Header, HeaderButton, HeaderTitle, Icon, Look, Palette, Switch, icon,
    palette, set_look, theme,
};
use std::borrow::Cow;

const RING: &str = "own/ring.svg";

struct Own;

impl AssetSource for Own {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let ring = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"
            stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><circle
            cx="12" cy="12" r="4"/></svg>"#;
        Ok((path == RING).then_some(Cow::Borrowed(ring)))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(vec![RING.into()])
    }
}

fn look() -> Look {
    Look {
        light: Palette {
            accent: rgb(0x7a3cff).into(),
            bg_chrome: rgb(0xf4f0ff).into(),
            ..Palette::light()
        },
        dark: Palette {
            accent: rgb(0x9b6bff).into(),
            bg_chrome: rgb(0x2a2438).into(),
            ..Palette::dark()
        },
        follows_accent: false,
    }
}

struct Example {
    is_on: bool,
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let ring = || Glyph::new(RING);
        let change = cx.processor(|this: &mut Self, on, _, cx| {
            this.is_on = on;
            cx.notify();
        });
        let header = Header::new("header")
            .title(HeaderTitle::new("Own Look", "Colours and icons of the app"))
            .group([
                HeaderButton::new("file", ring(), "A file of the app"),
                HeaderButton::new("symbol", ring().symbol("circle.circle"), "A symbol"),
                HeaderButton::new("icon", Icon::Car, "An icon of the crate"),
            ]);
        let controls = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .p(px(28.))
            .child(Button::new("save", "Save").primary().icon(ring()))
            .child(Button::new("cancel", "Cancel").icon(Icon::Folder))
            .child(Checkbox::new("check", "Keep", true))
            .child(Switch::new("switch", "On", self.is_on, change))
            .child(icon(ring(), 18., p.accent));
        div()
            .size_full()
            .bg(p.bg)
            .text_color(p.text)
            .text_size(px(size::BASE))
            .font(theme(cx).ui_font())
            .child(header)
            .child(controls)
    }
}

fn main() {
    let app = gpui_kit::application().with_assets(Icons.and(Own));
    app.run(|cx| {
        set_look(look(), cx);
        gpui_lamina::init(cx);
        let options = WindowOptions {
            titlebar: Some(Header::title_bar("Own Look")),
            window_decorations: Header::decorations(),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| Example { is_on: true })).detach();
    });
}
