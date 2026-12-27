# gpui-lamina

[![crates.io](https://img.shields.io/crates/v/gpui-lamina.svg)](https://crates.io/crates/gpui-lamina)
[![CI](https://github.com/elementarystream/gpui-lamina/actions/workflows/ci.yml/badge.svg)](https://github.com/elementarystream/gpui-lamina/actions/workflows/ci.yml)

> **Controls, colours, icons, and menus for a GPUI desktop app built to feel at home on a Mac.**

Plain surfaces, one accent, and the measures and motion curves of macOS 26. Describe a window header, menu, or alert once: on macOS it delegates to AppKit — Liquid Glass toolbars on macOS 26, system menus, alerts, and SF Symbols — and the same drawing serves Linux and Windows, where the system has no such controls of its own.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://github.com/user-attachments/assets/f0fc8cbd-58ff-4824-a0cf-a3f79cd36ca0">
    <img alt="The gallery example, with a toolbar, buttons, menus, badges, messages, text fields, switches and lists" src="https://github.com/user-attachments/assets/b61be2c1-0a66-4871-ade5-8721f1cf1e4a" width="1272">
  </picture>
</p>

## Features

- **Native macOS chrome, drawn fallback**: One `Header` definition renders as a macOS 26 Liquid Glass toolbar with system popovers, or a GPUI-drawn bar with identical measures elsewhere.
- **System menus, alerts, and icons**: Context menus, pop-up menus, alerts, and SF Symbols use AppKit on macOS and fall back to GPUI-drawn surfaces and Lucide icons.
- **Measured macOS 26 motion**: Popovers, menus, alerts, and toolbars animate with spring and Bezier curves fitted frame-by-frame in [`src/motion.rs`](src/motion.rs).
- **Stateless controls**: Every component takes its state and callbacks explicitly, keeping state in the app.
- **System or custom look**: Follows light/dark appearance and the system accent colour automatically, or overrides palettes and SVG icons via `Look` and `Glyph`.

## Quick Start

Run the examples locally:

```bash
git clone https://github.com/elementarystream/gpui-lamina.git
cd gpui-lamina
cargo run --example gallery    # every control
cargo run --example own_look   # custom colours and icons
```

<details>
<summary>Linux build dependencies</summary>

```bash
sudo apt-get install -y libfontconfig-dev libwayland-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev
```

</details>

Add to an app's `Cargo.toml`:

```toml
[dependencies]
gpui-lamina = "0.1.0"
gpui-fast = "=0.1.24"
gpui-kit = { version = "=1.1.0", default-features = false, features = ["assets", "component", "gpui-fast", "x11"] }
```

> [!WARNING]
> An app must use the exact `gpui-kit` and `gpui-fast` versions pinned in [`Cargo.toml`](Cargo.toml), since GPUI may only appear once in a binary. Requires Rust 1.100+ (edition 2024).

Serve `Icons` as the app's assets, and call `gpui_lamina::init` before a window opens:

```rust
use gpui_kit::{prelude::*, *};
use gpui_lamina::{Button, Header, HeaderTitle, icons::Icons, palette};

struct Hello;

impl Render for Hello {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = Header::new("header").title(HeaderTitle::new("Hello", "Ready"));
        let button = Button::new("start", "Start").primary();
        let content = div().flex().p_7().child(button);

        div().size_full().bg(palette(cx).bg).child(header).child(content)
    }
}

fn main() {
    gpui_kit::application().with_assets(Icons).run(|cx| {
        gpui_lamina::init(cx);

        let options = WindowOptions {
            titlebar: Some(Header::title_bar("Hello")),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| Hello)).detach();
    });
}
```

[`examples/own_look.rs`](examples/own_look.rs) is an app with its own colours and icons.

## Contributing

Before committing, run the checks CI enforces:

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked
```

Nothing in this crate may depend on an app.

<details>
<summary>Testing local changes in an app</summary>

Add a `[patch]` section in the app workspace's `Cargo.toml` pointing to your local checkout of `gpui-lamina`, and do not commit it.

</details>

## License

MIT — see [`LICENSE`](LICENSE).

> [!NOTE]
> Bundled icons are from Lucide under the ISC license (see [`LICENSE-LUCIDE`](LICENSE-LUCIDE)); an app that uses them must ship that file.
