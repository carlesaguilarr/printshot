#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
    Inside,
    Outside,
}

impl Rect {
    pub const fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { l, t, r, b }
    }

    /// Normalized rectangle inclusive of both endpoints (+1 on r/b).
    pub fn from_points(a: Point, b: Point) -> Self {
        let (l, r) = if a.x <= b.x { (a.x, b.x + 1) } else { (b.x, a.x + 1) };
        let (t, b_y) = if a.y <= b.y { (a.y, b.y + 1) } else { (b.y, a.y + 1) };
        Self { l, t, r, b: b_y }
    }

    pub fn normalize(self) -> Self {
        let (l, r) = if self.l <= self.r { (self.l, self.r) } else { (self.r, self.l) };
        let (t, b) = if self.t <= self.b { (self.t, self.b) } else { (self.b, self.t) };
        Self { l, t, r, b }
    }

    pub fn width(self) -> i32 {
        (self.r - self.l).max(0)
    }

    pub fn height(self) -> i32 {
        (self.b - self.t).max(0)
    }

    pub fn is_empty(self) -> bool {
        self.r <= self.l || self.b <= self.t
    }

    pub fn contains(self, pt: Point) -> bool {
        pt.x >= self.l && pt.x < self.r && pt.y >= self.t && pt.y < self.b
    }

    pub fn intersect(self, other: Rect) -> Rect {
        Rect {
            l: self.l.max(other.l),
            t: self.t.max(other.t),
            r: self.r.min(other.r),
            b: self.b.min(other.b),
        }
    }

    pub fn clamp_to(self, bounds: Rect) -> Rect {
        self.intersect(bounds)
    }

    pub fn offset(self, dx: i32, dy: i32) -> Rect {
        Rect {
            l: self.l + dx,
            t: self.t + dy,
            r: self.r + dx,
            b: self.b + dy,
        }
    }
}

pub fn hit_handle(rect: Rect, pt: Point, tol: i32) -> Handle {
    if rect.is_empty() {
        return Handle::Outside;
    }
    let near_l = (pt.x - rect.l).abs() <= tol;
    let near_r = (pt.x - rect.r).abs() <= tol;
    let near_t = (pt.y - rect.t).abs() <= tol;
    let near_b = (pt.y - rect.b).abs() <= tol;

    let in_x_span = pt.x >= rect.l - tol && pt.x <= rect.r + tol;
    let in_y_span = pt.y >= rect.t - tol && pt.y <= rect.b + tol;

    if near_l && near_t {
        return Handle::NW;
    }
    if near_r && near_t {
        return Handle::NE;
    }
    if near_l && near_b {
        return Handle::SW;
    }
    if near_r && near_b {
        return Handle::SE;
    }
    if near_t && in_x_span {
        return Handle::N;
    }
    if near_b && in_x_span {
        return Handle::S;
    }
    if near_l && in_y_span {
        return Handle::W;
    }
    if near_r && in_y_span {
        return Handle::E;
    }
    if rect.contains(pt) {
        Handle::Inside
    } else {
        Handle::Outside
    }
}

pub fn resize(rect: Rect, handle: Handle, pt: Point) -> Rect {
    let mut r = rect;
    match handle {
        Handle::N => r.t = pt.y,
        Handle::S => r.b = pt.y,
        Handle::W => r.l = pt.x,
        Handle::E => r.r = pt.x,
        Handle::NW => {
            r.l = pt.x;
            r.t = pt.y;
        }
        Handle::NE => {
            r.r = pt.x;
            r.t = pt.y;
        }
        Handle::SW => {
            r.l = pt.x;
            r.b = pt.y;
        }
        Handle::SE => {
            r.r = pt.x;
            r.b = pt.y;
        }
        Handle::Inside | Handle::Outside => {}
    }
    r.normalize()
}

pub fn move_within(rect: Rect, dx: i32, dy: i32, bounds: Rect) -> Rect {
    let w = rect.width();
    let h = rect.height();
    if bounds.width() <= 0 || bounds.height() <= 0 {
        return rect;
    }
    let max_l = (bounds.r - w).max(bounds.l);
    let max_t = (bounds.b - h).max(bounds.t);
    let l = (rect.l + dx).clamp(bounds.l, max_l);
    let t = (rect.t + dy).clamp(bounds.t, max_t);
    Rect {
        l,
        t,
        r: (l + w).min(bounds.r),
        b: (t + h).min(bounds.b),
    }
}

/// Computes the new origin coordinate along one axis so the cursor stays at the
/// same fractional position inside the resized span.
pub fn zoom_anchor(win_start: i32, win_len: i32, cursor: i32, new_len: i32) -> i32 {
    if win_len <= 0 {
        return cursor - new_len / 2;
    }
    let frac = (cursor - win_start) as f64 / win_len as f64;
    (cursor as f64 - frac * new_len as f64).round() as i32
}

/// Snaps the segment `start -> end` to the nearest 45-degree multiple while preserving length.
pub fn snap_angle_45(start: Point, end: Point) -> Point {
    let dx = (end.x - start.x) as f64;
    let dy = (end.y - start.y) as f64;
    if dx == 0.0 && dy == 0.0 {
        return end;
    }
    let len = dx.hypot(dy);
    let step = std::f64::consts::FRAC_PI_4;
    let snapped = (dy.atan2(dx) / step).round() * step;
    Point::new(
        start.x + (len * snapped.cos()).round() as i32,
        start.y + (len * snapped.sin()).round() as i32,
    )
}

/// Constrains `end` relative to `start` so `|dx| == |dy|` (square / circle).
pub fn constrain_square(start: Point, end: Point) -> Point {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let side = dx.abs().max(dy.abs());
    let sx = if dx >= 0 { 1 } else { -1 };
    let sy = if dy >= 0 { 1 } else { -1 };
    Point::new(start.x + sx * side, start.y + sy * side)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_points_normalizes_and_includes_both_endpoints() {
        let r1 = Rect::from_points(Point::new(10, 20), Point::new(30, 50));
        let r2 = Rect::from_points(Point::new(30, 50), Point::new(10, 20));
        assert_eq!(r1, Rect::new(10, 20, 31, 51));
        assert_eq!(r1, r2);
        assert_eq!(r1.width(), 21);
        assert_eq!(r1.height(), 31);
    }

    #[test]
    fn hit_handle_corners_edges_inside_outside() {
        let r = Rect::new(100, 100, 200, 200);
        assert_eq!(hit_handle(r, Point::new(100, 100), 6), Handle::NW);
        assert_eq!(hit_handle(r, Point::new(202, 98), 6), Handle::NE);
        assert_eq!(hit_handle(r, Point::new(97, 204), 6), Handle::SW);
        assert_eq!(hit_handle(r, Point::new(200, 200), 6), Handle::SE);

        assert_eq!(hit_handle(r, Point::new(150, 102), 6), Handle::N);
        assert_eq!(hit_handle(r, Point::new(150, 198), 6), Handle::S);
        assert_eq!(hit_handle(r, Point::new(103, 150), 6), Handle::W);
        assert_eq!(hit_handle(r, Point::new(197, 150), 6), Handle::E);

        assert_eq!(hit_handle(r, Point::new(150, 150), 6), Handle::Inside);
        assert_eq!(hit_handle(r, Point::new(50, 50), 6), Handle::Outside);
    }

    #[test]
    fn resize_past_opposite_edge_renormalizes() {
        let r = Rect::new(100, 100, 200, 200);
        let resized = resize(r, Handle::NW, Point::new(250, 260));
        assert_eq!(resized, Rect::new(200, 200, 250, 260));
        assert_eq!(resized.width(), 50);
        assert_eq!(resized.height(), 60);
    }

    #[test]
    fn move_within_clamps_to_bounds() {
        let bounds = Rect::new(0, 0, 1000, 800);
        let r = Rect::new(900, 700, 980, 780);
        assert_eq!(
            move_within(r, 100, 100, bounds),
            Rect::new(920, 720, 1000, 800)
        );
        assert_eq!(
            move_within(r, -2000, -2000, bounds),
            Rect::new(0, 0, 80, 80)
        );
    }

    #[test]
    fn zoom_anchor_keeps_cursor_fraction() {
        // Cursor at 25% of [100, 300) => 150. New len 400 => 25% is 100 => new_start = 50.
        let new_l = zoom_anchor(100, 200, 150, 400);
        assert_eq!(new_l, 50);
        // Check fraction preserved at center
        let new_c = zoom_anchor(-200, 100, -150, 200);
        assert_eq!(new_c, -250);
    }

    #[test]
    fn snap_angle_45_snaps_cardinal_and_diagonal() {
        let s = Point::new(100, 100);
        // Slightly off horizontal -> snaps to horizontal (dy = 0)
        let p_horiz = snap_angle_45(s, Point::new(200, 108));
        assert_eq!(p_horiz.y, 100);
        assert!(p_horiz.x > 195);

        // Near 45 degrees -> dx == dy
        let p_diag = snap_angle_45(s, Point::new(198, 205));
        assert_eq!(p_diag.x - s.x, p_diag.y - s.y);

        // Near -90 degrees (up)
        let p_up = snap_angle_45(s, Point::new(105, 0));
        assert_eq!(p_up.x, 100);
        assert!(p_up.y < 5);
    }

    #[test]
    fn constrain_square_uses_max_axis_and_preserves_quadrant() {
        let s = Point::new(50, 50);
        assert_eq!(constrain_square(s, Point::new(80, 60)), Point::new(80, 80));
        assert_eq!(constrain_square(s, Point::new(20, 40)), Point::new(20, 20));
        assert_eq!(constrain_square(s, Point::new(40, 10)), Point::new(10, 10));
    }
}
