use super::Settings;

/// So far apart are the pictures at full size, in points of the screen.
const APART: f64 = 22_000.0;

/// The small pictures of the basic forms.
impl Settings {
    /// How far apart the pictures are, in points of the screen.
    pub fn thumbnail_distance(&self) -> f64 {
        APART * 10_f64.powf(f64::from(self.thumbnail_zoom) / 10.0 - 3.0)
    }

    /// Makes the pictures larger, or smaller with a negative number of steps.
    pub fn zoom_thumbnails(&mut self, steps: i8) {
        self.thumbnail_zoom = self.thumbnail_zoom.saturating_add_signed(steps).clamp(3, 20);
    }

    /// Turns all pictures. The way from one picture to the next is half a turn.
    pub fn turn_thumbnails(&mut self, right: f64, down: f64) {
        let turn = 180.0 / self.thumbnail_distance();
        let [across, up] = self.thumbnail_turn;
        self.thumbnail_turn =
            [across - right * turn, up + down * turn].map(|angle| (angle + 180.0).rem_euclid(360.0) - 180.0);
    }
}
