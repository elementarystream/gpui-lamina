//! The font that a feature brings.

use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn a_feature_brings_its_font(cx: &mut TestAppContext) {
    cx.update(|cx| {
        // An app may do so more than once.
        gpui_lamina::init(cx);
        gpui_lamina::init(cx);
        let family = gpui_lamina::theme(cx).ui_font().family;
        let expected = match cfg!(target_os = "macos") {
            true => None,
            false if cfg!(feature = "pretendard") => Some("Pretendard Variable"),
            false if cfg!(feature = "pretendard-std") => Some("Pretendard Std Variable"),
            false => None,
        };
        match expected {
            Some(it) => assert_eq!(family, it),
            None => assert!(!family.contains("Pretendard")),
        }
    });
}
