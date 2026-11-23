//! Moving through a page with the arrow keys. A page names its columns from left to right (a rail, a list, a
//! detail), and while it draws, puts each control it wants reachable into a row of one of them. Up and Down
//! go from row to row in a column, Left and Right along a row and, at its end, into the next column, where
//! the keyboard lands on what it last had there, or on the column's home.
use gpui::{App, Bounds, Div, FocusHandle, Pixels, ScrollHandle, Stateful, Window, canvas, prelude::*, px};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}
impl Dir {
    pub fn of(key: &str) -> Option<Self> {
        Some(match key {
            "up" => Self::Up,
            "down" => Self::Down,
            "left" => Self::Left,
            "right" => Self::Right,
            _ => return None,
        })
    }
}

/// A place in a grid: column, row, and place in the row.
pub type Pos = (usize, usize, usize);

#[derive(Clone, Debug, Default)]
pub struct Column {
    pub tag: &'static str,
    pub rows: Vec<Vec<String>>,
    /// Where the keyboard goes in this column when nothing else says: the chosen row, the confirming button.
    pub home: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Grid {
    pub cols: Vec<Column>,
}
impl Grid {
    pub fn find(&self, id: &str) -> Option<Pos> {
        self.cols
            .iter()
            .enumerate()
            .find_map(|(c, col)| col.rows.iter().enumerate().find_map(|(r, row)| row.iter().position(|x| x == id).map(|i| (c, r, i))))
    }
    fn col(&self, tag: &str) -> Option<usize> {
        self.cols.iter().position(|c| c.tag == tag)
    }
    fn cell(&self, c: usize, r: usize, i: usize) -> Option<String> {
        let row = self.cols.get(c)?.rows.get(r)?;
        row.get(i.min(row.len().checked_sub(1)?)).cloned()
    }
    /// Where the keyboard lands in a column: what it last had there while that is still in it, else the
    /// column's home, else its first control.
    pub fn entry(&self, c: usize, last: Option<&str>) -> Option<String> {
        let col = self.cols.get(c)?;
        let has = |id: &&str| col.rows.iter().any(|row| row.iter().any(|x| x == id));
        last.filter(has).or(col.home.as_deref().filter(has)).map(str::to_string).or_else(|| self.cell(c, 0, 0))
    }
    /// The column's home, else its first control: where a page sends the keyboard on purpose.
    pub fn home(&self, tag: &str) -> Option<String> {
        self.entry(self.col(tag)?, None)
    }
    pub fn step(&self, from: &str, dir: Dir, last: &HashMap<&'static str, String>) -> Option<String> {
        let (c, r, i) = self.find(from)?;
        let rows = &self.cols[c].rows;
        let enter = |c: usize| self.entry(c, last.get(self.cols[c].tag).map(String::as_str));
        match dir {
            Dir::Up => self.cell(c, r.checked_sub(1)?, i),
            Dir::Down => self.cell(c, r + 1, i),
            Dir::Left if i > 0 => self.cell(c, r, i - 1),
            Dir::Left => (0..c).rev().find_map(enter),
            Dir::Right if i + 1 < rows[r].len() => self.cell(c, r, i + 1),
            Dir::Right => (c + 1..self.cols.len()).find_map(enter),
        }
    }
    /// What takes the place of a control that went (an answered request, a cleared report): the one now
    /// at its row in its column, or the row before, or the column's home, or any column's.
    pub fn near(&self, (c, r, i): Pos) -> Option<String> {
        let rows = self.cols.get(c).map_or(0, |col| col.rows.len());
        if rows > 0 {
            return self.cell(c, r.min(rows - 1), i);
        }
        (0..self.cols.len()).find_map(|c| self.entry(c, None))
    }
}

#[derive(Default)]
struct Inner {
    handles: HashMap<String, FocusHandle>,
    grid: Grid,
    used: HashSet<String>,
    last: HashMap<&'static str, String>,
    /// The control that had the keyboard when the page was last drawn, where it was, and its handle.
    held: Option<(String, Pos, FocusHandle)>,
    /// What should take the keyboard once the page is drawn: the first of these that is there, each a
    /// control or a column (its home).
    want: Vec<String>,
}

/// Where a control the keyboard went to is, as column and id.
pub type Place = (&'static str, String);

/// What a draw did with the keyboard.
pub struct Ended {
    /// Where it sent the keyboard, if anywhere.
    pub moved: Option<Place>,
    /// A wanted control or home was there.
    pub found: bool,
    /// The control that had the keyboard went, and nothing took its place: the page should take it.
    pub lost: bool,
}

/// One page's arrow-key map, filled again on every draw. Interior mutability lets the drawing code, which
/// mostly borrows the page immutably, add to it.
#[derive(Default)]
pub struct KeyNav {
    inner: RefCell<Inner>,
    /// Where each control was last drawn, in window coordinates: to scroll it into view.
    bounds: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
}

impl KeyNav {
    /// Starts a draw: the page's columns, left to right.
    pub fn begin(&self, tags: &[&'static str]) {
        let mut s = self.inner.borrow_mut();
        s.grid = Grid { cols: tags.iter().map(|tag| Column { tag, ..Default::default() }).collect() };
        s.used.clear();
    }
    /// Starts a new row in a column.
    pub fn row(&self, tag: &str) {
        if let Some(col) = self.inner.borrow_mut().grid.cols.iter_mut().find(|c| c.tag == tag) {
            col.rows.push(vec![]);
        }
    }
    /// Puts a control at the end of the column's last row: it takes the keyboard through this map, and says
    /// where it is drawn. The element must be positioned (`relative`).
    pub fn attach(&self, tag: &str, id: &str, el: Stateful<Div>, cx: &App) -> Stateful<Div> {
        let mut s = self.inner.borrow_mut();
        let handle = s.handles.entry(id.to_string()).or_insert_with(|| cx.focus_handle().tab_stop(true).tab_index(0)).clone();
        s.used.insert(id.to_string());
        if let Some(col) = s.grid.cols.iter_mut().find(|c| c.tag == tag) {
            match col.rows.last_mut() {
                Some(row) => row.push(id.to_string()),
                None => col.rows.push(vec![id.to_string()]),
            }
        }
        let (bounds, id) = (self.bounds.clone(), id.to_string());
        el.track_focus(&handle).child(
            canvas(
                move |b, _, _| {
                    bounds.borrow_mut().insert(id.clone(), b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }
    pub fn home(&self, tag: &str, id: &str) {
        if let Some(col) = self.inner.borrow_mut().grid.cols.iter_mut().find(|c| c.tag == tag) {
            col.home = Some(id.to_string());
        }
    }
    /// Forgets where the keyboard last was in a column: its controls now stand for something else.
    pub fn forget(&self, tag: &str) {
        self.inner.borrow_mut().last.remove(tag);
    }
    /// Once the page is drawn, the keyboard goes to the first of these that is there: a control by its id, or
    /// a column's home by the column's name.
    pub fn want<S: AsRef<str>>(&self, wanted: &[S]) {
        self.inner.borrow_mut().want = wanted.iter().map(|w| w.as_ref().to_string()).collect();
    }
    /// The control that had the keyboard when the page was last drawn: for the self-test's report.
    pub fn held(&self) -> Option<String> {
        self.inner.borrow().held.as_ref().map(|(id, _, _)| id.clone())
    }
    /// Where a control was last drawn.
    pub fn bounds(&self, id: &str) -> Option<Bounds<Pixels>> {
        self.bounds.borrow().get(id).copied()
    }
    /// Scrolls `handle` so that all of a control shows, or as much of its top as fits.
    pub fn reveal(&self, id: &str, handle: &ScrollHandle) {
        let Some(b) = self.bounds(id) else { return };
        let (view, mut offset, max) = (handle.bounds(), handle.offset(), handle.max_offset());
        if b.bottom() > view.bottom() {
            offset.y -= b.bottom() - view.bottom();
        }
        if b.top() < view.top() {
            offset.y += view.top() - b.top();
        }
        offset.y = offset.y.max(-max.y).min(px(0.));
        handle.set_offset(offset);
    }
    /// The control that has the keyboard, and its column.
    pub fn focused(&self, window: &Window) -> Option<Place> {
        let s = self.inner.borrow();
        let (id, _) = s.handles.iter().find(|(id, h)| s.used.contains(*id) && h.is_focused(window))?;
        let (c, _, _) = s.grid.find(id)?;
        Some((s.grid.cols[c].tag, id.clone()))
    }
    /// Gives a control the keyboard now.
    pub fn focus(&self, id: &str, window: &mut Window, cx: &mut App) -> Option<Place> {
        let handle = self.inner.borrow().handles.get(id).cloned()?;
        window.focus(&handle, cx);
        let s = self.inner.borrow();
        s.grid.find(id).map(|(c, _, _)| (s.grid.cols[c].tag, id.to_string()))
    }
    /// An arrow key: where it moved the keyboard.
    pub fn key(&self, dir: Dir, window: &mut Window, cx: &mut App) -> Option<Place> {
        let (_, from) = self.focused(window)?;
        let to = {
            let s = self.inner.borrow();
            s.grid.step(&from, dir, &s.last)?
        };
        self.focus(&to, window, cx)
    }
    /// Sends the keyboard to a column's home now.
    pub fn go(&self, tag: &str, window: &mut Window, cx: &mut App) -> Option<Place> {
        let to = self.inner.borrow().grid.home(tag)?;
        self.focus(&to, window, cx)
    }
    /// Ends a draw: a wanted control or home takes the keyboard, or, when the control that had it went away,
    /// the one now in its place does.
    pub fn end(&self, window: &mut Window, cx: &mut App) -> Ended {
        let (to, found, gone) = {
            let mut s = self.inner.borrow_mut();
            let used = s.used.clone();
            s.handles.retain(|id, _| used.contains(id));
            self.bounds.borrow_mut().retain(|id, _| used.contains(id));
            let want = std::mem::take(&mut s.want);
            let wanted = want.iter().find_map(|w| s.grid.home(w).or_else(|| s.grid.find(w).map(|_| w.clone())));
            // Only while the keyboard is still on the control that went: it was not taken elsewhere.
            let gone = s.held.as_ref().filter(|(id, _, h)| s.grid.find(id).is_none() && h.is_focused(window)).map(|(_, pos, _)| *pos);
            let to = wanted.clone().or_else(|| gone.and_then(|pos| s.grid.near(pos)));
            (to, wanted.is_some(), gone.is_some())
        };
        let moved = to.and_then(|to| self.focus(&to, window, cx));
        let now = self.focused(window);
        let mut s = self.inner.borrow_mut();
        s.held = now.as_ref().and_then(|(_, id)| Some((id.clone(), s.grid.find(id)?, s.handles.get(id)?.clone())));
        if let Some((tag, id)) = now {
            s.last.insert(tag, id);
        }
        Ended { lost: gone && moved.is_none(), moved, found }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Grid {
        let col = |tag, rows: &[&[&str]], home: Option<&str>| Column {
            tag,
            rows: rows.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect(),
            home: home.map(str::to_string),
        };
        Grid {
            cols: vec![
                col("rail", &[&["queue"], &["log"], &["all"], &["shop"]], Some("queue")),
                col("list", &[&["a", "a-clear"], &["b"], &["c", "c-clear"]], None),
                col("detail", &[&["allow", "always", "deny"], &["chat", "locate"]], Some("allow")),
            ],
        }
    }

    #[test]
    fn arrows_move_along_rows_and_columns() {
        let g = grid();
        let none = HashMap::new();
        assert_eq!(g.step("a", Dir::Down, &none).as_deref(), Some("b"));
        assert_eq!(g.step("a", Dir::Up, &none), None, "the top stays the top");
        assert_eq!(g.step("c", Dir::Down, &none), None);
        assert_eq!(g.step("a", Dir::Right, &none).as_deref(), Some("a-clear"));
        assert_eq!(g.step("a-clear", Dir::Down, &none).as_deref(), Some("b"), "a shorter row takes its last");
        assert_eq!(g.step("deny", Dir::Down, &none).as_deref(), Some("locate"));
        assert_eq!(g.step("a", Dir::Left, &none).as_deref(), Some("queue"), "into a column: its home");
        assert_eq!(g.step("a-clear", Dir::Right, &none).as_deref(), Some("allow"));
        assert_eq!(g.step("chat", Dir::Left, &none).as_deref(), Some("a"), "no home: the first");
        assert_eq!(g.step("queue", Dir::Left, &none), None);
    }

    #[test]
    fn a_column_is_entered_where_the_keyboard_last_was() {
        let g = grid();
        let last = HashMap::from([("list", "c".to_string()), ("rail", "gone".to_string())]);
        assert_eq!(g.step("queue", Dir::Right, &last).as_deref(), Some("c"));
        assert_eq!(g.step("b", Dir::Left, &last).as_deref(), Some("queue"), "what went is not returned to");
    }

    #[test]
    fn what_takes_the_place_of_a_control_that_went() {
        let g = grid();
        assert_eq!(g.near((1, 1, 0)).as_deref(), Some("b"), "the row that moved up into its place");
        assert_eq!(g.near((1, 7, 0)).as_deref(), Some("c"), "past the end: the last row");
        let mut empty = grid();
        empty.cols[1].rows.clear();
        assert_eq!(empty.near((1, 0, 0)).as_deref(), Some("queue"), "an emptied column: the first home");
        assert_eq!(g.home("detail").as_deref(), Some("allow"));
        assert_eq!(g.home("list").as_deref(), Some("a"));
    }
}
