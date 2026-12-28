//! How large the image shows and which part of it. Everything is in device pixels, so 100% is one
//! pixel of the image on each pixel of the screen, whatever its density.

/// The smallest and the largest zoom.
pub const MIN: f32 = 0.02;
pub const MAX: f32 = 16.0;
/// What a step of the wheel or of the buttons multiplies by.
pub const STEP: f32 = 1.25;
/// The levels of the menu.
pub const LEVELS: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];

/// How the image takes the room it has.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Zoom {
    /// All of it shows.
    #[default]
    Fit,
    /// As wide as the window.
    Width,
    /// The window is full and what is left over does not show.
    Fill,
    Factor(f32),
}

/// An image in a window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub image: (f32, f32),
    pub window: (f32, f32),
    pub zoom: Zoom,
    /// Whether an image smaller than the window grows to fill it.
    pub enlarge: bool,
    /// The point of the image in the middle of the window, from 0 to 1.
    pub center: (f32, f32),
}

impl View {
    /// The pixels of the screen for each pixel of the image.
    pub fn scale(&self) -> f32 {
        let (width, height) = (self.image.0.max(1.0), self.image.1.max(1.0));
        let (across, down) = (self.window.0 / width, self.window.1 / height);
        let wanted = match self.zoom {
            Zoom::Fit if self.enlarge => across.min(down),
            Zoom::Fit => across.min(down).min(1.0),
            Zoom::Width => across,
            Zoom::Fill => across.max(down),
            Zoom::Factor(factor) => return factor.clamp(MIN, MAX),
        };
        // A panorama can fit under the smallest zoom.
        wanted.clamp(f32::MIN_POSITIVE, MAX)
    }

    /// The size of the image on the screen.
    pub fn shown(&self) -> (f32, f32) {
        let scale = self.scale();
        (self.image.0 * scale, self.image.1 * scale)
    }

    /// Whether part of the image is outside the window. Half a pixel is a rounding error.
    pub fn overflows(&self) -> bool {
        let (width, height) = self.shown();
        width > self.window.0 + 0.5 || height > self.window.1 + 0.5
    }

    /// The top left corner of the image in the window.
    pub fn origin(&self) -> (f32, f32) {
        let (width, height) = self.shown();
        let (x, y) = self.clamped();
        (
            self.window.0 / 2.0 - x * width,
            self.window.1 / 2.0 - y * height,
        )
    }

    /// The center, moved so that no side of the window is empty while the image overflows it.
    pub fn clamped(&self) -> (f32, f32) {
        let shown = self.shown();
        let axis = |center: f32, shown: f32, window: f32| {
            let half = window / 2.0 / shown.max(f32::MIN_POSITIVE);
            match half >= 0.5 {
                true => 0.5,
                false => center.clamp(half, 1.0 - half),
            }
        };
        (
            axis(self.center.0, shown.0, self.window.0),
            axis(self.center.1, shown.1, self.window.1),
        )
    }

    /// Changes the zoom keeping the point of the image under `at` where it is.
    pub fn zoom_at(&mut self, scale: f32, at: (f32, f32)) {
        let (origin, old) = (self.origin(), self.shown());
        let point = (
            (at.0 - origin.0) / old.0.max(f32::MIN_POSITIVE),
            (at.1 - origin.1) / old.1.max(f32::MIN_POSITIVE),
        );
        self.zoom = Zoom::Factor(scale.clamp(MIN, MAX));
        let new = self.shown();
        self.center = (
            point.0 + (self.window.0 / 2.0 - at.0) / new.0,
            point.1 + (self.window.1 / 2.0 - at.1) / new.1,
        );
        self.center = self.clamped();
    }

    /// Moves the image by `x` and `y` pixels of the screen.
    pub fn pan(&mut self, x: f32, y: f32) {
        let shown = self.shown();
        let center = self.clamped();
        self.center = (center.0 - x / shown.0, center.1 - y / shown.1);
        self.center = self.clamped();
    }

    /// The part of the image in the window: left, top, width and height, from 0 to 1.
    pub fn visible(&self) -> (f32, f32, f32, f32) {
        let (origin, shown) = (self.origin(), self.shown());
        let axis = |origin: f32, shown: f32, window: f32| {
            let start = (-origin / shown).clamp(0.0, 1.0);
            let end = ((window - origin) / shown).clamp(0.0, 1.0);
            (start, end - start)
        };
        let (left, width) = axis(origin.0, shown.0, self.window.0);
        let (top, height) = axis(origin.1, shown.1, self.window.1);
        (left, top, width, height)
    }
}

/// The place of a zoom in the slider, from 0 to 1: each step of it multiplies the zoom.
pub fn to_slider(scale: f32) -> f32 {
    (scale.clamp(MIN, MAX) / MIN).ln() / (MAX / MIN).ln()
}

pub fn from_slider(value: f32) -> f32 {
    MIN * (MAX / MIN).powf(value.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(image: (f32, f32), zoom: Zoom) -> View {
        View {
            image,
            window: (1000.0, 500.0),
            zoom,
            enlarge: false,
            center: (0.5, 0.5),
        }
    }

    fn close(a: (f32, f32), b: (f32, f32)) {
        assert!(
            (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01,
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn each_way_of_taking_the_room() {
        let photo = (4000.0, 1000.0);
        assert_eq!(view(photo, Zoom::Fit).scale(), 0.25);
        assert_eq!(view(photo, Zoom::Width).scale(), 0.25);
        assert_eq!(view(photo, Zoom::Fill).scale(), 0.5);
        assert_eq!(view(photo, Zoom::Factor(2.0)).scale(), 2.0);
        assert_eq!(view((100.0, 100.0), Zoom::Fit).scale(), 1.0);
        let grown = View {
            enlarge: true,
            ..view((100.0, 100.0), Zoom::Fit)
        };
        assert_eq!(grown.scale(), 5.0);
    }

    #[test]
    fn the_image_is_centered_and_leaves_no_gap() {
        close(view((500.0, 500.0), Zoom::Fit).origin(), (250.0, 0.0));
        let mut large = view((2000.0, 2000.0), Zoom::Factor(1.0));
        close(large.origin(), (-500.0, -750.0));
        large.pan(5000.0, 5000.0);
        close(large.origin(), (0.0, 0.0));
        large.pan(-9000.0, -100.0);
        close(large.origin(), (-1000.0, -100.0));
    }

    #[test]
    fn the_point_under_the_pointer_stays() {
        let mut view = view((2000.0, 2000.0), Zoom::Factor(1.0));
        let at = (700.0, 200.0);
        let point = |view: &View| {
            let (origin, shown) = (view.origin(), view.shown());
            ((at.0 - origin.0) / shown.0, (at.1 - origin.1) / shown.1)
        };
        let before = point(&view);
        view.zoom_at(3.0, at);
        assert_eq!(view.scale(), 3.0);
        close(point(&view), before);
        view.zoom_at(1.0, at);
        close(point(&view), before);
    }

    #[test]
    fn the_map_shows_the_part_in_the_window() {
        assert_eq!(
            view((500.0, 500.0), Zoom::Fit).visible(),
            (0.0, 0.0, 1.0, 1.0)
        );
        let (left, top, width, height) = view((2000.0, 1000.0), Zoom::Factor(1.0)).visible();
        close((left, top), (0.25, 0.25));
        close((width, height), (0.5, 0.5));
    }

    #[test]
    fn the_slider_goes_there_and_back() {
        for scale in [MIN, 0.25, 1.0, MAX] {
            assert!((from_slider(to_slider(scale)) - scale).abs() < scale * 0.001);
        }
    }
}
