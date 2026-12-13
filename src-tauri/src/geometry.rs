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

#[cfg(test)]
mod tests {
    use super::*;

    const FHD: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };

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
}
