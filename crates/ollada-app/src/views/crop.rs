//! The frame of a crop over the image, and dragging it.

use gpui_kit::*;
use ollada_core::{Handle, Ratio, Rect, crop};

use crate::state::frame::{self, Area};
use crate::theme::metrics::{CROP_MARK_LENGTH, CROP_MARK_WIDTH, CROP_REACH};
use crate::theme::over;

use super::root::{AppView, Drag, Tool};
use super::stage::image_area;

impl AppView {
    /// The frame and the size of the image it is on, while cropping.
    pub(super) fn crop_frame(&self) -> Option<(Rect, (u32, u32))> {
        match self.tool {
            Some(Tool::Crop { frame, whole, .. }) => Some((frame, whole)),
            _ => None,
        }
    }

    /// What of the frame is under the pointer.
    pub(super) fn crop_handle(&self, at: Point<Pixels>, window: &Window) -> Option<Handle> {
        let (rect, whole) = self.crop_frame()?;
        let image = image_area(&self.view()?);
        let area = frame::on_screen(rect, whole, image);
        let reach = CROP_REACH * window.scale_factor();
        frame::handle_at(area, self.stage_point(at, window), reach)
    }

    pub(super) fn hover_crop(
        &mut self,
        at: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let found = self.crop_handle(at, window);
        if found != self.crop_hover {
            self.crop_hover = found;
            cx.notify();
        }
    }

    pub(super) fn start_crop_drag(
        &mut self,
        handle: Handle,
        from: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if let Some((frame, _)) = self.crop_frame() {
            self.drag = Some(Drag::Crop {
                handle,
                from,
                frame,
            });
            cx.notify();
        }
    }

    pub(super) fn drag_crop(
        &mut self,
        handle: Handle,
        start: Rect,
        from: Point<Pixels>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(view), Some(Tool::Crop { ratio, whole, .. })) = (self.view(), self.tool) else {
            return;
        };
        let scale = window.scale_factor();
        let by = (
            f32::from(at.x - from.x) * scale,
            f32::from(at.y - from.y) * scale,
        );
        let by = frame::to_image(by, whole, image_area(&view));
        let new = crop::drag(start, handle, by, ratio.value(whole), whole);
        self.set_crop(new, ratio, window, cx);
    }

    pub(super) fn set_crop(
        &mut self,
        new: Rect,
        new_ratio: Ratio,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Tool::Crop { ratio, frame, .. }) = &mut self.tool {
            *ratio = new_ratio;
            *frame = new;
            self.fields.show((new.width, new.height), window, cx);
            cx.notify();
        }
    }
}

/// The pointer over a part of the frame.
pub(super) fn cursor(handle: Handle) -> CursorStyle {
    match (handle.x, handle.y) {
        (0, 0) => CursorStyle::OpenHand,
        (0, _) => CursorStyle::ResizeUpDown,
        (_, 0) => CursorStyle::ResizeLeftRight,
        (x, y) if x == y => CursorStyle::ResizeUpLeftDownRight,
        _ => CursorStyle::ResizeUpRightDownLeft,
    }
}

/// Darkens what goes out and draws the frame with its thirds and its marks. `image` is where the
/// image is, in device pixels of the window.
pub(super) fn paint(rect: Rect, whole: (u32, u32), image: Area, window: &mut Window) {
    let scale = window.scale_factor();
    let (x, y, width, height) = frame::on_screen(rect, whole, image);
    let (right, bottom) = (x + width, y + height);
    let quad = |left: f32, top: f32, right: f32, bottom: f32| {
        Bounds::from_corners(
            point(px(left / scale), px(top / scale)),
            point(px(right.max(left) / scale), px(bottom.max(top) / scale)),
        )
    };
    let (image_right, image_bottom) = (image.0 + image.2, image.1 + image.3);
    for part in [
        quad(image.0, image.1, image_right, y),
        quad(image.0, bottom, image_right, image_bottom),
        quad(image.0, y, x, bottom),
        quad(right, y, image_right, bottom),
    ] {
        window.paint_quad(fill(part, over::cropped_out()));
    }
    let line = scale.max(1.0);
    for third in [1.0, 2.0] {
        let (across, down) = (x + width * third / 3.0, y + height * third / 3.0);
        window.paint_quad(fill(quad(across, y, across + line, bottom), over::thirds()));
        window.paint_quad(fill(quad(x, down, right, down + line), over::thirds()));
    }
    window.paint_quad(outline(
        quad(x, y, right, bottom),
        over::frame(),
        BorderStyle::default(),
    ));
    // Inside the frame, so they show when it is as large as the image area.
    let thick = CROP_MARK_WIDTH * scale;
    let long = (CROP_MARK_LENGTH * scale)
        .min(width / 2.0)
        .min(height / 2.0);
    for handle in Handle::ALL {
        let span = |handle: i8, start: f32, end: f32, length: f32| match handle {
            -1 => (start, start + length),
            1 => (end - length, end),
            _ => {
                let middle = (start + end) / 2.0;
                (middle - length / 2.0, middle + length / 2.0)
            }
        };
        if handle.y != 0 {
            let (left, end) = span(handle.x, x, right, long);
            let (top, low) = span(handle.y, y, bottom, thick);
            window.paint_quad(fill(quad(left, top, end, low), over::frame()));
        }
        if handle.x != 0 {
            let (left, end) = span(handle.x, x, right, thick);
            let (top, low) = span(handle.y, y, bottom, long);
            window.paint_quad(fill(quad(left, top, end, low), over::frame()));
        }
    }
}
