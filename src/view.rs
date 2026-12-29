//! The viewer's view model: a complex-plane centre in unbounded-precision
//! fixed-point plus the zoom `scale`.
//!
//! The centre lives on [`FxN`] — the zero-allocation fixed-point core —
//! whose grid grows with the zoom depth, so the view stays resolvable at
//! any magnification the f64 `scale` allows (~10^324×).

use crate::fxn::{frac_for_scale, FxN};

/// Zoom level (in complex-plane units per pixel) of the initial view.
pub const BASE_SCALE: f64 = 0.004;

/// Smallest / largest zoom level we allow. The floor is the smallest
/// (subnormal) f64: `View::scale` is itself an f64, so this is the hardest
/// limit the viewer has — ~10^324× magnification, and the fixed-point
/// coordinates ([`crate::fxn`]) keep resolving structure well past it. The
/// ceiling is the view the app starts on ([`BASE_SCALE`]): zooming out
/// never goes wider than the baseline.
pub const MIN_SCALE: f64 = 5e-324; // == f64::from_bits(1)
pub const MAX_SCALE: f64 = BASE_SCALE;

/// Everything needed to render one frame.
///
/// The centre lives in unbounded-precision fixed-point ([`FxN`]) whose grid
/// grows with [`View::scale`], so the view stays resolvable at any zoom
/// depth; `scale` itself is an f64, which bounds zoom at [`MIN_SCALE`].
#[derive(Clone)]
pub struct View {
    pub center_re: FxN,
    pub center_im: FxN,
    /// Complex-plane units per pixel (square pixels).
    pub scale: f64,
}

impl View {
    /// A view centred on (`center_re`, `center_im`) at the given scale, with
    /// the centre's fixed-point grid provisioned for that scale.
    pub fn new(center_re: f64, center_im: f64, scale: f64) -> View {
        let frac = frac_for_scale(scale);
        View {
            center_re: FxN::from_f64(center_re, frac),
            center_im: FxN::from_f64(center_im, frac),
            scale,
        }
    }

    /// A view from exact fixed-point centres (a hand-off restored at any
    /// depth). The centres keep the grid they were saved on — at least as
    /// fine as `scale` needs, since zooming only ever refines it.
    pub fn from_exact(center_re: FxN, center_im: FxN, scale: f64) -> View {
        View { center_re, center_im, scale }
    }
}

impl Default for View {
    fn default() -> Self {
        View::new(-0.6, 0.0, BASE_SCALE)
    }
}

impl View {
    /// How many decimal orders of magnitude we have zoomed in from the start.
    pub fn depth(&self) -> f64 {
        (BASE_SCALE / self.scale).log10().max(0.0)
    }

    /// Iteration budget grows with zoom depth so fine boundary structure
    /// stays resolved instead of turning into flat black. The ceiling is
    /// generous: deep frames are expensive anyway (see [`crate::fxn`]), and
    /// capping the budget would just turn filaments black.
    pub fn max_iter(&self) -> u32 {
        (150.0 + 60.0 * self.depth())
            .clamp(150.0, 100_000.0)
            .round() as u32
    }

    /// Complex point under screen pixel (`mx`, `my`).
    pub fn point_at(&self, mx: f64, my: f64, width: u32, height: u32) -> (FxN, FxN) {
        let re = self
            .center_re
            .add(&FxN::from_f64((mx - width as f64 * 0.5) * self.scale, self.center_re.frac));
        let im = self
            .center_im
            .add(&FxN::from_f64(-(my - height as f64 * 0.5) * self.scale, self.center_im.frac));
        (re, im)
    }

    /// Zoom by `factor`, keeping the complex point under screen pixel
    /// (`mx`, `my`) fixed on screen.
    pub fn zoom_at(&mut self, factor: f64, mx: f64, my: f64, width: u32, height: u32) {
        let new_scale = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        let k = new_scale / self.scale;
        if k == 1.0 {
            return;
        }
        // Provision the centre's grid for the new depth first: left-shift is
        // exact, so no digit is lost, and every later step of the anchor
        // trajectory is then recomputed on the finer grid.
        let frac = frac_for_scale(new_scale);
        self.center_re.rescale_up(frac);
        self.center_im.rescale_up(frac);
        // Offset of the cursor from the screen center, in complex units.
        let (p_re, p_im) = self.point_at(mx, my, width, height);
        let off_re = p_re.sub(&self.center_re);
        let off_im = p_im.sub(&self.center_im);
        // center' = p - offset * k  ==  center + offset * (1 - k)
        let t = 1.0 - k;
        self.center_re = self.center_re.add(&off_re.mul_f64(t));
        self.center_im = self.center_im.add(&off_im.mul_f64(t));
        self.scale = new_scale;
    }

    /// Pan by a screen-pixel offset.
    pub fn pan(&mut self, dpx: f64, dpy: f64) {
        self.center_re = self.center_re.add_f64(dpx * self.scale);
        self.center_im = self.center_im.add_f64(-dpy * self.scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_cursor_point_fixed() {
        let mut v = View::default();
        let (re0, im0) = v.point_at(900.0, 200.0, 1280, 720);
        v.zoom_at(0.4, 900.0, 200.0, 1280, 720);
        let (re1, im1) = v.point_at(900.0, 200.0, 1280, 720);
        assert!((re0.to_f64() - re1.to_f64()).abs() < 1e-15);
        assert!((im0.to_f64() - im1.to_f64()).abs() < 1e-15);
        assert!((v.scale - View::default().scale * 0.4).abs() < 1e-18);
    }

    /// Wheel-notch zoom from the default view down to 1e-200 — far past the
    /// old double-double wall. Each `zoom_at` re-provisions the centre's
    /// fixed-point grid (an exact left-shift), so the point under the cursor
    /// stays pinned to within the f64 rounding of the pixel offset itself —
    /// the same ~1e-15 tolerance a single zoom step has, with no degradation
    /// over the 1700+ notches — and the centre coordinate still resolves a
    /// one-pixel neighbour at that depth.
    #[test]
    fn deep_zoom_keeps_anchor_pinned() {
        let (w, h) = (1280u32, 720u32);
        let (cx, cy) = (900.0f64, 200.0f64);
        let mut v = View::default();
        let anchor = v.point_at(cx, cy, w, h);
        let target = 1e-200;
        let mut notches = 0;
        while v.scale > target {
            v.zoom_at(1.0 / 1.3, cx, cy, w, h);
            notches += 1;
        }
        assert!(notches > 1700, "expected ~1734 notches, got {notches}");
        let p = v.point_at(cx, cy, w, h);
        let drift = p.0.sub(&anchor.0).to_f64().hypot(p.1.sub(&anchor.1).to_f64());
        assert!(drift < 1e-15, "anchor drifted {drift:e} at scale {}", v.scale);
        // A point one pixel away from the centre is still distinct there.
        assert_ne!(v.center_re.add_f64(v.scale), v.center_re);
    }

    /// Zooming out stops at the baseline view: from the default view a
    /// zoom-out changes nothing at all, and a zoomed-in view zoomed out
    /// past the baseline lands on it exactly (the starting scale, bit for
    /// bit) and no further.
    #[test]
    fn zooming_out_stops_at_the_baseline_view() {
        let (w, h) = (1280u32, 720u32);
        let baseline = View::default();
        assert_eq!(MAX_SCALE, baseline.scale);
        let mut stuck = baseline.clone();
        stuck.zoom_at(10.0, 640.0, 360.0, w, h);
        assert_eq!(stuck.scale, baseline.scale);
        assert_eq!(stuck.center_re, baseline.center_re);
        assert_eq!(stuck.center_im, baseline.center_im);

        let mut view = baseline.clone();
        for _ in 0..40 {
            view.zoom_at(1.0 / 1.3, 900.0, 200.0, w, h);
        }
        assert!(view.scale < baseline.scale / 1e4);
        for _ in 0..100 {
            view.zoom_at(1.3, 900.0, 200.0, w, h);
            assert!(view.scale <= MAX_SCALE, "zoomed out past the baseline: {}", view.scale);
        }
        assert_eq!(view.scale.to_bits(), baseline.scale.to_bits());
    }

    #[test]
    fn iteration_budget_grows_with_depth() {
        let v = View { scale: BASE_SCALE / 1e9, ..View::default() };
        assert!(v.max_iter() > View::default().max_iter());
        assert!(v.max_iter() <= 100_000);
    }
}