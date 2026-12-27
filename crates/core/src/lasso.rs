//! The box drawn on the empty desktop while the left button is held, as Windows draws it around icons.

/// So many pixels before a press becomes a box; a click must not flash one.
const START: i32 = 4;

/// Points are desktop pixels, on any screen, so they may be negative.
#[derive(Default)]
pub struct Lasso {
    from: Option<(i32, i32)>,
    open: bool,
}
impl Lasso {
    pub fn press(&mut self, at: (i32, i32)) {
        *self = Lasso { from: Some(at), open: false };
    }
    /// Is the button held since a press on the desktop?
    pub fn held(&self) -> bool {
        self.from.is_some()
    }
    /// The box up to here, as left, top, width and height.
    pub fn drag(&mut self, to: (i32, i32)) -> Option<(i32, i32, i32, i32)> {
        let (x, y) = self.from?;
        let (w, h) = ((to.0 - x).abs(), (to.1 - y).abs());
        self.open |= w.max(h) >= START;
        self.open.then(|| (x.min(to.0), y.min(to.1), w, h))
    }
    /// The button is up; `true` if there was a box to take away.
    pub fn release(&mut self) -> bool {
        std::mem::take(self).open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_click_draws_nothing() {
        let mut l = Lasso::default();
        l.press((100, 100));
        assert_eq!(l.drag((102, 99)), None);
        assert!(!l.release());
        assert_eq!(l.drag((300, 300)), None, "nothing is held any more");
    }
    #[test]
    fn it_opens_in_every_direction_and_across_screens() {
        let mut l = Lasso::default();
        l.press((10, 10));
        assert_eq!(l.drag((60, 40)), Some((10, 10, 50, 30)));
        assert_eq!(l.drag((-90, -30)), Some((-90, -30, 100, 40)));
        assert!(l.release());
        assert!(!l.held());
    }
    #[test]
    fn once_open_it_may_shrink_to_nothing() {
        let mut l = Lasso::default();
        l.press((10, 10));
        l.drag((60, 40));
        assert_eq!(l.drag((10, 10)), Some((10, 10, 0, 0)));
        assert!(l.release(), "it is still there to be taken away");
    }
    #[test]
    fn a_new_press_starts_over() {
        let mut l = Lasso::default();
        l.press((10, 10));
        l.drag((60, 40));
        l.press((200, 200));
        assert_eq!(l.drag((201, 201)), None);
    }
}
