//! The interface. It reads snapshots of [`crate::state`] and requests actions.
mod bar;
mod editor;
mod panel;
mod settings;
#[cfg(test)]
mod tests;
mod theme;
mod translate;

pub use bar::Bar;
pub use panel::Panel;
pub use theme::Icons;

use gpui_kit::{actions, App, KeyBinding, RenderImage};
use image::{Frame, RgbaImage};
use std::sync::Arc;

actions!(
    clipnest,
    [Cancel, Confirm, Finish, Previous, Next, Undo, Redo]
);

/// Call after `gpui_kit::init`: later bindings win over the text field's own.
pub fn init(cx: &mut App) {
    theme::init(cx);
    // Command on macOS, Control elsewhere.
    let secondary = |mac, other| {
        if cfg!(target_os = "macos") {
            mac
        } else {
            other
        }
    };
    let mut keys = Vec::new();
    for context in ["Panel", "Panel > Input"] {
        keys.extend([
            KeyBinding::new("escape", Cancel, Some(context)),
            KeyBinding::new("up", Previous, Some(context)),
            KeyBinding::new("down", Next, Some(context)),
            KeyBinding::new("enter", Confirm, Some(context)),
        ]);
    }
    for context in ["ImageEditor", "ImageEditor > Input"] {
        keys.extend([
            KeyBinding::new("escape", Cancel, Some(context)),
            KeyBinding::new("enter", Confirm, Some(context)),
            KeyBinding::new(secondary("cmd-enter", "ctrl-enter"), Finish, Some(context)),
        ]);
    }
    keys.extend([
        KeyBinding::new(secondary("cmd-z", "ctrl-z"), Undo, Some("ImageEditor")),
        KeyBinding::new(
            secondary("cmd-shift-z", "ctrl-shift-z"),
            Redo,
            Some("ImageEditor"),
        ),
    ]);
    cx.bind_keys(keys);
}

/// GPUI draws BGRA pixels.
fn render_image(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new([Frame::new(image)]))
}
