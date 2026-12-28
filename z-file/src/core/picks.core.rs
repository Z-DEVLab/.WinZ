//! What is selected in a list.
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picks {
    set: BTreeSet<usize>,
    /// The one the keyboard is on.
    pub focus: Option<usize>,
    anchor: usize,
}

impl Picks {
    pub fn has(&self, i: usize) -> bool {
        self.set.contains(&i)
    }
    pub fn len(&self) -> usize {
        self.set.len()
    }
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.set.iter().copied()
    }
    /// The one to preview: the last touched one, if it is selected.
    pub fn main(&self) -> Option<usize> {
        self.focus
            .filter(|i| self.has(*i))
            .or_else(|| self.set.first().copied())
    }
    pub fn clear(&mut self) {
        self.set.clear();
    }
    pub fn only(&mut self, i: usize) {
        self.set.clear();
        self.set.insert(i);
        self.focus = Some(i);
        self.anchor = i;
    }
    pub fn toggle(&mut self, i: usize) {
        if !self.set.remove(&i) {
            self.set.insert(i);
        }
        self.focus = Some(i);
        self.anchor = i;
    }
    pub fn reach(&mut self, i: usize) {
        let (a, b) = (self.anchor.min(i), self.anchor.max(i));
        self.set = (a..=b).collect();
        self.focus = Some(i);
    }
    pub fn all(&mut self, count: usize) {
        self.set = (0..count).collect();
        if count > 0 && self.focus.is_none() {
            self.focus = Some(0);
        }
    }
    pub fn set(&mut self, picked: impl IntoIterator<Item = usize>) {
        self.set = picked.into_iter().collect();
    }
    /// With the arrow keys.
    pub fn step(&mut self, by: isize, count: usize, extend: bool) {
        if count == 0 {
            return;
        }
        let to = match self.focus {
            Some(at) => at.saturating_add_signed(by).min(count - 1),
            // The way in is at the near end, but Home and End go where they say.
            None if by.unsigned_abs() >= count => {
                if by > 0 {
                    count - 1
                } else {
                    0
                }
            }
            None if by < 0 => count - 1,
            None => 0,
        };
        if extend {
            self.reach(to);
        } else {
            self.only(to);
        }
    }
    /// The list has been read again: `to` says where each old entry is now.
    pub fn follow(&mut self, to: impl Fn(usize) -> Option<usize>) {
        self.set = self.set.iter().filter_map(|i| to(*i)).collect();
        self.focus = self.focus.and_then(&to);
        self.anchor = to(self.anchor).or(self.focus).unwrap_or(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(p: &Picks) -> Vec<usize> {
        p.iter().collect()
    }

    #[test]
    fn shift_reaches_from_the_last_plain_click() {
        let mut p = Picks::default();
        p.only(3);
        p.reach(5);
        assert_eq!(list(&p), [3, 4, 5]);
        p.reach(1);
        assert_eq!(list(&p), [1, 2, 3], "it turns around the anchor");
        p.toggle(2);
        assert_eq!(list(&p), [1, 3]);
        assert_eq!(p.main(), Some(1), "what was just switched off is not shown");
    }

    #[test]
    fn arrows_stay_in_the_list() {
        let mut p = Picks::default();
        p.step(1, 3, false);
        assert_eq!(p.main(), Some(0));
        p.step(9, 3, false);
        assert_eq!(p.main(), Some(2));
        p.step(-1, 3, true);
        assert_eq!(list(&p), [1, 2]);
        p.step(1, 0, false);
        assert_eq!(list(&p), [1, 2]);
    }

    #[test]
    fn a_new_list_keeps_what_is_still_there() {
        let mut p = Picks::default();
        p.only(1);
        p.reach(3);
        p.follow(|i| (i != 2).then_some(i + 10));
        assert_eq!(list(&p), [11, 13]);
        assert_eq!(p.focus, Some(13));
    }

    #[test]
    fn home_and_end_work_with_nothing_selected() {
        let mut p = Picks::default();
        p.step(5, 5, false);
        assert_eq!(list(&p), [4]);
        p.clear();
        p.focus = None;
        p.step(-5, 5, false);
        assert_eq!(list(&p), [0]);
    }
}
