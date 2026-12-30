//! The view of the scatter plot during the pan and zoom part of `chart-interact`, as a function of
//! time, so every app draws the same points in the same second.

/// One second of pan, then one second of zoom.
pub const PAN_SECONDS: f32 = 1.0;
pub const ZOOM_SECONDS: f32 = 1.0;
/// Both axes of the data run from 0 to this.
const DOMAIN: f32 = 100.0;
const ZOOM_DEPTH: f32 = 16.0;

/// `[x0, y0, size]` of the visible square, in data units, `t` seconds after the start. The pan
/// moves a view of half the domain from the left edge to the right one; the zoom goes from the
/// whole domain in to 1/16 of it around the center and back out.
pub fn at(t: f32) -> [f32; 3] {
    if t < PAN_SECONDS {
        let size = DOMAIN / 2.0;
        return [
            (t / PAN_SECONDS).max(0.0) * (DOMAIN - size),
            DOMAIN / 4.0,
            size,
        ];
    }
    let z = ((t - PAN_SECONDS) / ZOOM_SECONDS).min(1.0);
    let depth = (std::f32::consts::PI * z).sin().max(0.0);
    let size = DOMAIN * ZOOM_DEPTH.powf(-depth);
    [(DOMAIN - size) / 2.0, (DOMAIN - size) / 2.0, size]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_pans_then_zooms_and_stays_inside_the_domain() {
        assert_eq!(at(0.0), [0.0, 25.0, 50.0]);
        assert!((at(1.5)[2] - DOMAIN / ZOOM_DEPTH).abs() < 1e-3);
        for step in 0..=200 {
            let [x0, y0, size] = at(step as f32 / 100.0);
            assert!(x0 >= 0.0 && y0 >= 0.0 && x0 + size <= DOMAIN + 1e-3);
        }
        assert!((at(2.0)[2] - DOMAIN).abs() < 1e-3);
    }
}
