//! Pure window-geometry helpers (physical pixels).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// Height of the strip at the top of the overlay the user grabs to drag it.
pub const TITLE_STRIP: u32 = 32;
/// Minimum visible width of that strip for the window to count as reachable.
pub const MIN_VISIBLE_STRIP: u32 = 100;
/// Margin from the monitor edge when placing the window.
pub const EDGE_MARGIN: i32 = 24;

/// Default placement: top-right corner of `monitor`.
pub fn default_rect(monitor: Rect, w: u32, h: u32) -> Rect {
    let w = w.min(monitor.w);
    let h = h.min(monitor.h);
    let right = monitor.x + monitor.w as i32;
    let bottom = monitor.y + monitor.h as i32;
    let x = (right - w as i32 - EDGE_MARGIN).max(monitor.x);
    let y = (monitor.y + EDGE_MARGIN).min(bottom - h as i32).max(monitor.y);
    Rect { x, y, w, h }
}

/// Keeps a saved rectangle if its drag strip is reachable on some monitor (shrinking it to that
/// monitor if it is larger); otherwise moves it to the default spot on the primary monitor.
pub fn fit_to_monitors(saved: Rect, monitors: &[Rect], primary: usize) -> Rect {
    if monitors.is_empty() {
        return saved;
    }
    let strip = Rect { h: TITLE_STRIP, ..saved };
    let reachable = monitors.iter().find(|m| {
        let (iw, ih) = intersection(strip, **m);
        iw >= MIN_VISIBLE_STRIP && ih >= TITLE_STRIP / 2
    });
    match reachable {
        Some(m) if saved.w > m.w || saved.h > m.h => {
            let w = saved.w.min(m.w);
            let h = saved.h.min(m.h);
            Rect {
                x: saved.x.clamp(m.x, m.x + (m.w - w) as i32),
                y: saved.y.clamp(m.y, m.y + (m.h - h) as i32),
                w,
                h,
            }
        }
        Some(_) => saved,
        None => {
            let target = monitors.get(primary).unwrap_or(&monitors[0]);
            default_rect(*target, saved.w, saved.h)
        }
    }
}

/// Width and height of the overlap of two rectangles (0 if disjoint).
fn intersection(a: Rect, b: Rect) -> (u32, u32) {
    let x1 = a.x.max(b.x) as i64;
    let x2 = (a.x as i64 + a.w as i64).min(b.x as i64 + b.w as i64);
    let y1 = a.y.max(b.y) as i64;
    let y2 = (a.y as i64 + a.h as i64).min(b.y as i64 + b.h as i64);
    ((x2 - x1).max(0) as u32, (y2 - y1).max(0) as u32)
}

/// Shifts the window by (dx, dy) unless that would leave its drag strip unreachable.
pub fn moved(r: Rect, dx: i32, dy: i32, monitors: &[Rect]) -> Rect {
    let candidate = Rect { x: r.x + dx, y: r.y + dy, ..r };
    if monitors.is_empty() || fit_to_monitors(candidate, monitors, 0) == candidate { candidate } else { r }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

const CLOCKWISE: [Corner; 4] = [Corner::TopLeft, Corner::TopRight, Corner::BottomRight, Corner::BottomLeft];

/// The window in `corner` of `monitor`, `EDGE_MARGIN` from its edges.
pub fn corner_rect(monitor: Rect, w: u32, h: u32, corner: Corner) -> Rect {
    let (w, h) = (w.min(monitor.w), h.min(monitor.h));
    let left = monitor.x + EDGE_MARGIN.min(((monitor.w - w) / 2) as i32);
    let top = monitor.y + EDGE_MARGIN.min(((monitor.h - h) / 2) as i32);
    let right = monitor.x + monitor.w as i32 - w as i32 - (left - monitor.x);
    let bottom = monitor.y + monitor.h as i32 - h as i32 - (top - monitor.y);
    let (x, y) = match corner {
        Corner::TopLeft => (left, top),
        Corner::TopRight => (right, top),
        Corner::BottomRight => (right, bottom),
        Corner::BottomLeft => (left, bottom),
    };
    Rect { x, y, w, h }
}

/// The monitor the window overlaps most (the first one if it overlaps none).
/// A strip at the top centre of the monitor, right under a laptop's webcam.
/// `scale`: the monitor's DPI factor (sizes are in logical pixels).
pub fn camera_strip(monitor: Rect, scale: f64) -> Rect {
    let px = |v: f64| (v * scale).round() as u32;
    let w = px(620.0).min((f64::from(monitor.w) * 0.45).round() as u32).min(monitor.w);
    let h = px(150.0).min(monitor.h);
    let x = monitor.x + i32::try_from((monitor.w - w) / 2).unwrap_or(0);
    let y = monitor.y + i32::try_from(px(6.0)).unwrap_or(0);
    Rect { x, y, w, h }
}

pub fn monitor_of(r: Rect, monitors: &[Rect]) -> Option<Rect> {
    monitors
        .iter()
        .copied()
        .max_by_key(|m| {
            let (w, h) = intersection(r, *m);
            u64::from(w) * u64::from(h)
        })
}

/// Next spot of "snap to corner": from a corner, the next one clockwise; from anywhere else,
/// the nearest corner.
pub fn next_corner(r: Rect, monitor: Rect) -> Rect {
    if let Some(i) = CLOCKWISE.iter().position(|c| corner_rect(monitor, r.w, r.h, *c) == r) {
        return corner_rect(monitor, r.w, r.h, CLOCKWISE[(i + 1) % 4]);
    }
    let centre = |q: Rect| (q.x as i64 + q.w as i64 / 2, q.y as i64 + q.h as i64 / 2);
    let (cx, cy) = centre(r);
    CLOCKWISE
        .iter()
        .map(|c| corner_rect(monitor, r.w, r.h, *c))
        .min_by_key(|q| {
            let (qx, qy) = centre(*q);
            (qx - cx).pow(2) + (qy - cy).pow(2)
        })
        .unwrap_or(r)
}

/// Centres a `w`×`h` window on `monitor`, moved sideways off `avoid` (the always-on-top overlay
/// would cover it). Without room on either side it goes to the edge that overlaps least.
pub fn centred_beside(w: u32, h: u32, avoid: Option<Rect>, monitor: Rect) -> Rect {
    let (w, h) = (w.min(monitor.w), h.min(monitor.h));
    let y = monitor.y + (monitor.h - h) as i32 / 2;
    let centred = Rect { x: monitor.x + (monitor.w - w) as i32 / 2, y, w, h };
    let overlaps = |a: &Rect| matches!(intersection(centred, *a), (w, h) if w > 0 && h > 0);
    let Some(avoid) = avoid.filter(overlaps) else { return centred };
    let (min_x, max_x) = (monitor.x, monitor.x + (monitor.w - w) as i32);
    let left = (avoid.x - EDGE_MARGIN - w as i32).clamp(min_x, max_x);
    let right = (avoid.x + avoid.w as i32 + EDGE_MARGIN).clamp(min_x, max_x);
    [left, right].map(|x| Rect { x, ..centred }).into_iter().min_by_key(|r| intersection(*r, avoid).0).unwrap_or(centred)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_window_opens_beside_the_overlay() {
        let overlay = Rect { x: 1436, y: 24, w: 460, h: 660 };
        assert_eq!(centred_beside(980, 720, None, FHD), Rect { x: 470, y: 180, w: 980, h: 720 });
        let beside = centred_beside(980, 720, Some(overlay), FHD);
        assert_eq!(beside.x, 1436 - EDGE_MARGIN - 980);
        let on_the_left = Rect { x: 24, ..overlay };
        assert_eq!(centred_beside(980, 720, Some(on_the_left), FHD).x, 24 + 460 + EDGE_MARGIN);
        let far = Rect { x: 1500, ..overlay };
        assert_eq!(centred_beside(980, 720, Some(far), FHD).x, 470, "no overlap, stays centred");
        // A small screen has no room: take the side that covers least.
        let small = Rect { x: 0, y: 0, w: 1280, h: 720 };
        assert_eq!(centred_beside(980, 720, Some(Rect { x: 796, ..overlay }), small).x, 0);
    }

    const FHD: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };

    #[test]
    fn moving_stops_before_the_window_becomes_unreachable() {
        let r = Rect { x: 100, y: 100, w: 400, h: 600 };
        assert_eq!(moved(r, 40, 0, &[FHD]), Rect { x: 140, ..r });
        let edge = Rect { x: 1920 - 100, y: 100, w: 400, h: 600 };
        assert_eq!(moved(edge, 40, 0, &[FHD]), edge, "strip would go below the visible minimum");
        let top = Rect { x: 100, y: 0, w: 400, h: 600 };
        assert_eq!(moved(top, 0, -40, &[FHD]), top);
    }

    #[test]
    fn corners_cycle_clockwise_and_snap_to_the_nearest_first() {
        let r = Rect { x: 900, y: 700, w: 400, h: 300 };
        let br = next_corner(r, FHD);
        assert_eq!(br, Rect { x: 1920 - 400 - EDGE_MARGIN, y: 1080 - 300 - EDGE_MARGIN, w: 400, h: 300 });
        let bl = next_corner(br, FHD);
        assert_eq!(bl, Rect { x: EDGE_MARGIN, ..br });
        let tl = next_corner(bl, FHD);
        assert_eq!(tl, Rect { x: EDGE_MARGIN, y: EDGE_MARGIN, w: 400, h: 300 });
        assert_eq!(next_corner(tl, FHD).x, 1920 - 400 - EDGE_MARGIN);
    }

    #[test]
    fn monitor_of_picks_the_biggest_overlap() {
        let right = Rect { x: 1920, y: 0, w: 2560, h: 1440 };
        let r = Rect { x: 1800, y: 100, w: 400, h: 300 };
        assert_eq!(monitor_of(r, &[FHD, right]), Some(right));
        assert_eq!(monitor_of(r, &[]), None);
    }

    #[test]
    fn fully_visible_unchanged() {
        let r = Rect { x: 100, y: 100, w: 460, h: 620 };
        assert_eq!(fit_to_monitors(r, &[FHD], 0), r);
    }

    #[test]
    fn offscreen_moves_to_primary() {
        let r = Rect { x: 5000, y: 100, w: 460, h: 620 };
        let out = fit_to_monitors(r, &[FHD], 0);
        assert_eq!(out, default_rect(FHD, 460, 620));
        assert!(out.x >= 0 && out.x + out.w as i32 <= 1920);
        assert!(out.y >= 0 && out.y + out.h as i32 <= 1080);
    }

    #[test]
    fn offscreen_uses_given_primary() {
        let left = Rect { x: -2560, y: 0, w: 2560, h: 1440 };
        let r = Rect { x: 9000, y: 9000, w: 460, h: 620 };
        let out = fit_to_monitors(r, &[left, FHD], 1);
        assert_eq!(out, default_rect(FHD, 460, 620));
    }

    #[test]
    fn window_on_secondary_monitor_kept() {
        let left = Rect { x: -2560, y: 0, w: 2560, h: 1440 };
        let r = Rect { x: -1000, y: 200, w: 460, h: 620 };
        assert_eq!(fit_to_monitors(r, &[FHD, left], 0), r);
    }

    #[test]
    fn larger_than_monitor_shrinks() {
        let r = Rect { x: 0, y: 0, w: 3000, h: 2000 };
        let out = fit_to_monitors(r, &[FHD], 0);
        assert_eq!(out, Rect { x: 0, y: 0, w: 1920, h: 1080 });
    }

    #[test]
    fn partially_visible_kept_if_strip_reachable() {
        // 120 px of the strip visible on the right edge.
        let r = Rect { x: 1800, y: 300, w: 460, h: 620 };
        assert_eq!(fit_to_monitors(r, &[FHD], 0), r);
    }

    #[test]
    fn strip_above_monitor_moves() {
        // Window top is above the monitor: the drag strip is unreachable.
        let r = Rect { x: 100, y: -200, w: 460, h: 620 };
        assert_eq!(fit_to_monitors(r, &[FHD], 0), default_rect(FHD, 460, 620));
    }

    #[test]
    fn no_monitors_returns_saved() {
        let r = Rect { x: 5, y: 5, w: 10, h: 10 };
        assert_eq!(fit_to_monitors(r, &[], 0), r);
    }

    #[test]
    fn camera_strip_sits_at_the_top_centre() {
        let m = Rect { x: 1920, y: 0, w: 2560, h: 1440 };
        let r = camera_strip(m, 1.5);
        assert_eq!((r.w, r.h), (930, 225));
        assert_eq!(r.x, 1920 + (2560 - 930) / 2);
        assert_eq!(r.y, 9);
        let small = camera_strip(Rect { x: 0, y: 0, w: 1280, h: 720 }, 1.0);
        assert_eq!(small.w, 576, "no wider than 45 % of the screen");
    }
}
