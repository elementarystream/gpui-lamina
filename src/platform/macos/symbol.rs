//! The symbols of macOS (SF Symbols) as pictures for GPUI, in the sizes and the
//! weight that AppKit gives them.

use crate::icons::{Glyph, Spot, Symbol};
use block2::RcBlock;
use gpui_kit::{AssetSource, Hsla, RenderImage, point, px, size};
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2::{AllocAnyThread as _, MainThreadMarker};
use objc2_app_kit::{
    NSBitmapImageRep, NSButton, NSDeviceRGBColorSpace, NSFontWeightMedium, NSFontWeightRegular,
    NSGraphicsContext, NSImage, NSImageSymbolConfiguration, NSImageSymbolScale,
};
use objc2_foundation::{NSData, NSPoint, NSRect, NSSize, NSString};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

const POINTS: f64 = 13.;
const SMALL_POINTS: f64 = 11.;
const TAB_POINTS: f64 = 20.;
const EMPTY_POINTS: f64 = 36.;

type Key = (String, Spot, [u8; 4], u32);

thread_local! {
    /// There are as many as an app has icons, times a few colours.
    static DRAWN: RefCell<HashMap<Key, Option<Symbol>>> = RefCell::default();
}

/// `None` for a name that this macOS does not know. `scale` is the number of
/// pixels in a point.
pub(crate) fn draw(name: &str, spot: Spot, color: Hsla, scale: f32) -> Option<Symbol> {
    let color = color.to_rgb();
    let color = [color.r, color.g, color.b, color.a].map(|it| (it * 255.).round() as u8);
    let key = (name.to_owned(), spot, color, scale.to_bits());
    DRAWN.with_borrow_mut(|drawn| {
        drawn
            .entry(key)
            .or_insert_with(|| symbol(name, spot).and_then(|it| paint(&it, spot, color, scale)))
            .clone()
    })
}

fn symbol(name: &str, spot: Spot) -> Option<Retained<NSImage>> {
    let name = NSString::from_str(name);
    // SAFETY: a constant of AppKit.
    let weight = unsafe {
        match spot {
            Spot::Bar | Spot::Menu => NSFontWeightMedium,
            _ => NSFontWeightRegular,
        }
    };
    let look = NSImageSymbolConfiguration::configurationWithPointSize_weight_scale(
        match spot {
            Spot::SmallField => SMALL_POINTS,
            Spot::Tab => TAB_POINTS,
            Spot::Empty => EMPTY_POINTS,
            _ => POINTS,
        },
        weight,
        match spot {
            Spot::Menu => NSImageSymbolScale::Small,
            Spot::Button | Spot::Tab | Spot::Empty | Spot::Field | Spot::SmallField => {
                NSImageSymbolScale::Medium
            }
            Spot::List | Spot::Bar => NSImageSymbolScale::Large,
        },
    );
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&name, None)?
        .imageWithSymbolConfiguration(&look)
}

/// The room of a symbol in a push button without a title. AppKit rounds it by
/// rules of its own, so a button has to tell it.
fn alone(image: &NSImage, own: f64) -> f64 {
    /// The ends of a button.
    const ENDS: f64 = 24.;
    let Some(mtm) = MainThreadMarker::new() else {
        return own;
    };
    // SAFETY: without a target there is nothing that the action could reach.
    let button = unsafe { NSButton::buttonWithImage_target_action(image, None, None, mtm) };
    button.sizeToFit();
    let room = button.frame().size.width - ENDS;
    if (room - own).abs() <= 3. { room } else { own }
}

fn paint(image: &NSImage, spot: Spot, [r, g, b, a]: [u8; 4], scale: f32) -> Option<Symbol> {
    let points = image.size();
    let pixels = |length: f64| (length * f64::from(scale)).ceil() as usize;
    let (columns, rows) = (pixels(points.width), pixels(points.height));
    // SAFETY: without planes of ours the bitmap makes its own, of four bytes
    // for a pixel.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            columns as isize,
            rows as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            4 * columns as isize,
            32,
        )
    }?;
    bitmap.setSize(points);
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    image.drawInRect(NSRect::new(NSPoint::ZERO, points));
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    let data = bitmap.bitmapData();
    if data.is_null() {
        return None;
    }
    // SAFETY: the bitmap has this many bytes, and lives until the end of this
    // function.
    let drawn = unsafe { std::slice::from_raw_parts(data, 4 * columns * rows) };
    // Only how much of a pixel the symbol covers matters. GPUI takes the
    // colour not multiplied by the alpha, with blue first.
    let colored = drawn
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| [b, g, r, (u16::from(pixel[3]) * u16::from(a) / 255) as u8])
        .collect();
    let picture = image::RgbaImage::from_raw(columns as u32, rows as u32, colored)?;
    // What AppKit aligns may be off the middle of the picture. It counts from
    // the bottom.
    let aligned = image.alignmentRect();
    let width = aligned.size.width;
    let shift = point(
        px((points.width / 2. - aligned.origin.x - width / 2.) as f32),
        px((aligned.origin.y + aligned.size.height / 2. - points.height / 2.) as f32),
    );
    let alone = match spot {
        Spot::Button => alone(image, width.ceil()),
        _ => width,
    };
    Some(Symbol {
        picture: Arc::new(RenderImage::new(vec![image::Frame::new(picture)])),
        size: size(px(points.width as f32), px(points.height as f32)),
        width: px(width as f32),
        alone: px(alone as f32),
        shift,
    })
}

/// The picture of an icon for AppKit: the symbol of the system, or the file with
/// that side.
pub(super) fn image(
    glyph: &Glyph,
    label: &str,
    side: f64,
    assets: &dyn AssetSource,
) -> Option<Retained<NSImage>> {
    if let Some(symbol) = named(glyph, label) {
        return Some(symbol);
    }
    let file = assets.load(&glyph.path).ok()??;
    // A template needs a colour of its own; which one does not matter.
    let file = String::from_utf8_lossy(&file).replace("currentColor", "black");
    let image = picture(&file, side)?;
    image.setTemplate(true);
    image.setAccessibilityDescription(Some(&NSString::from_str(label)));
    Some(image)
}

/// The symbol of the system that a glyph names, if this system has it.
fn named(glyph: &Glyph, label: &str) -> Option<Retained<NSImage>> {
    let name = NSString::from_str(glyph.symbol.as_ref()?);
    let label = NSString::from_str(label);
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&name, Some(&label))
}

/// The icon of a tab. The system draws a picture that is no symbol 32 points
/// large, so that one has a rim that makes up for it.
pub(super) fn of_tab(
    glyph: &Glyph,
    label: &str,
    assets: &dyn AssetSource,
) -> Option<Retained<NSImage>> {
    const SIDE: f64 = 24.;
    const DRAWN: f64 = 32.;
    if let Some(symbol) = named(glyph, label) {
        return Some(symbol);
    }
    let image = image(glyph, label, SIDE, assets)?;
    let rim = (DRAWN - SIDE) / 2.;
    let inside = NSRect::new(NSPoint::new(rim, rim), NSSize::new(SIDE, SIDE));
    let draw = RcBlock::new(move |_: NSRect| {
        image.drawInRect(inside);
        Bool::YES
    });
    let whole = NSSize::new(DRAWN, DRAWN);
    let padded = NSImage::imageWithSize_flipped_drawingHandler(whole, false, &draw);
    padded.setTemplate(true);
    padded.setAccessibilityDescription(Some(&NSString::from_str(label)));
    Some(padded)
}

/// The picture of an SVG file in its own colours.
pub(super) fn picture(file: &str, side: f64) -> Option<Retained<NSImage>> {
    let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(file.as_bytes()))?;
    image.setSize(NSSize::new(side, side));
    Some(image)
}
