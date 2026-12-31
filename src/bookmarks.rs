//! What is seen of the bookmarks: the bar under the toolbar, the box that the star opens,
//! a folder's list, and the panel to look through and arrange them.

use crate::canvas::{Canvas, Icon, Rect, mix, rect};
use crate::marks::{Mark, Marks, under};
use crate::model;
use crate::panels::Side;
use crate::ui::{Act, Area, Colors, Panel, Set, Ui, Writing};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// What lies over the window until a tap beside it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Over {
    None,
    /// The box about a bookmark (true: it was just added).
    Mark(u32, bool),
    /// A folder's list, from this x on.
    Folder(u32, i32),
    /// The browser's menu.
    Menu,
    /// The menu of what is under a finger held still (menus.rs).
    Spot,
    /// What unlocks the saved passwords (keys.rs).
    Unlock,
}

/// What only the window's side can do (main.rs).
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    /// The HTML files in Downloads: `set_files`.
    List,
    /// One of them: `bring_in`.
    Read(String),
    /// Save this one there: `saved_as`.
    Write(String),
}

/// A bookmark held to be moved, and the folder it is over.
#[derive(Clone, Copy)]
pub(crate) struct Lift {
    id: u32,
    into: Option<u32>,
}

#[derive(Default)]
pub(crate) struct Shelf {
    /// The bookmarks as they were before something was deleted, and its name.
    undo: Option<(String, Marks)>,
    pub search: String,
    /// The folders to choose from are shown (for the bookmark in the box or the panel).
    pub pick: bool,
    pub lift: Option<Lift>,
    /// The panel's rows, as drawn last.
    rows: Vec<(Rect, u32)>,
    files: Vec<String>,
    /// How bringing in or saving went.
    said: String,
    /// Where the last bookmark went.
    folder: u32,
    ask: Option<Ask>,
    pub save: bool,
    turn: u32,
}

const MOST: usize = 200;

impl Ui {
    // ---- Their file ------------------------------------------------------------------------

    /// The bookmarks from their two files (each is written in turn, so one is always whole).
    pub fn load_marks(&mut self, files: [&str; 2]) {
        match files.into_iter().filter_map(Marks::load).max_by_key(|m| m.1) {
            Some((m, turn)) => (self.model.marks, self.shelf.turn) = (m, turn),
            None => self.shelf.save = true,
        }
    }

    /// What to write down when they changed, and into which of the two files.
    pub fn take_marks(&mut self) -> Option<(usize, String)> {
        core::mem::take(&mut self.shelf.save).then(|| {
            self.shelf.turn += 1;
            (self.shelf.turn as usize % 2, self.model.marks.save(self.shelf.turn))
        })
    }

    /// That didn't work: the other file stays the good one, and it is tried again with the
    /// next change.
    pub fn marks_not_saved(&mut self) {
        self.shelf.turn -= 1;
        self.shelf.said = "The bookmarks couldn't be saved. Is the drive full?".to_string();
        self.redraw();
    }

    fn marks_changed(&mut self) {
        self.shelf.save = true;
        self.redraw();
    }

    pub fn take_ask(&mut self) -> Option<Ask> {
        self.shelf.ask.take()
    }

    pub fn set_files(&mut self, names: &str) {
        self.shelf.files = names.lines().filter(|n| !n.is_empty()).map(String::from).collect();
        self.shelf.files.sort();
        self.redraw();
    }

    pub fn bring_in(&mut self, html: Option<&str>) {
        self.shelf.said = match html.map(|h| self.model.marks.bring_in(h)) {
            None => "That file couldn't be read.".to_string(),
            Some((0, _)) => "There are no bookmarks in that file.".to_string(),
            Some((n, top)) => {
                self.shelf.undo = None;
                self.marks_changed();
                let place = if top == 0 { "on the bookmarks bar" } else { "in the folder Imported" };
                format!("Brought in {n} bookmark{}, {place}.", if n == 1 { "" } else { "s" })
            }
        };
        self.redraw();
    }

    pub fn saved_as(&mut self, name: Option<&str>) {
        self.shelf.said = name.map_or("The file couldn't be saved.".to_string(), |n| format!("Saved in Downloads as {n}."));
        self.shelf.ask = Some(Ask::List);
        self.redraw();
    }

    // ---- What a tap does -------------------------------------------------------------------

    /// The star: bookmark this page, or show the bookmark it has.
    pub(crate) fn star(&mut self) {
        let url = self.model.tab().url().to_string();
        if url.is_empty() {
            return;
        }
        if matches!(self.over, Over::Mark(..)) {
            self.over = Over::None;
            return;
        }
        let old = self.model.marks.at(&url);
        let id = old.unwrap_or_else(|| {
            let title = self.title(self.model.current());
            self.marks_changed();
            self.model.marks.add(self.shelf.folder, &title, &url)
        });
        self.shelf.pick = false;
        self.over = Over::Mark(id, old.is_none());
        self.limit[Area::Over as usize] = 0;
        if self.keyboard {
            self.write(Writing::Name(id));
        }
    }

    pub(crate) fn show_marks(&mut self, folder: u32) {
        self.shelf.pick = false;
        self.show_panel(Panel::Marks(folder));
    }

    pub(crate) fn mark_tools(&mut self) {
        self.shelf.said.clear();
        self.shelf.ask = Some(Ask::List);
        self.show_panel(Panel::MarkTools);
    }

    pub(crate) fn folder_menu(&mut self, id: u32) {
        let x = match (self.over, self.hits.iter().find(|h| h.1 == Act::Folder(id))) {
            (Over::Folder(on, _), _) if on == id => {
                self.over = Over::None;
                return;
            }
            // (Deeper: in the same place.)
            (Over::Folder(on, x), _) if self.model.marks.within(id, on) || self.model.marks.within(on, id) => x,
            (_, Some((r, _))) => r.x,
            _ => 0,
        };
        self.over = Over::Folder(id, x);
        self.over_scroll = 0;
    }

    pub(crate) fn open_mark(&mut self, id: u32, new_tab: bool) {
        let Some(m) = self.model.marks.get(id).cloned() else { return };
        if m.is_folder() {
            return self.show_marks(id);
        }
        if new_tab {
            self.model.open(&m.url);
        } else {
            self.visit(m.url);
        }
        self.changed();
    }

    pub(crate) fn open_all(&mut self, folder: u32) {
        for m in self.model.marks.inside(folder).into_iter().filter(|m| !m.is_folder()).take(20) {
            self.model.open(&m.url);
        }
        self.changed();
    }

    pub(crate) fn edit_mark(&mut self, id: u32) {
        self.shelf.pick = false;
        self.show_panel(Panel::EditMark(id));
    }

    pub(crate) fn remove_mark(&mut self, id: u32) {
        let Some(m) = self.model.marks.get(id).cloned() else { return };
        self.shelf.undo = Some((m.title(), self.model.marks.clone()));
        self.model.marks.remove(id);
        self.over = Over::None;
        if self.panel == Panel::EditMark(id) {
            self.show_marks(m.parent);
        }
        self.marks_changed();
    }

    pub(crate) fn undo_remove(&mut self) {
        if let Some((_, old)) = self.shelf.undo.take() {
            self.model.marks = old;
            self.marks_changed();
        }
    }

    /// The bookmark whose folder is being chosen.
    fn picking(&self) -> Option<u32> {
        match (self.over, self.panel) {
            (Over::Mark(id, _), _) | (_, Panel::EditMark(id)) => Some(id).filter(|_| self.shelf.pick),
            _ => None,
        }
    }

    pub(crate) fn put_mark(&mut self, folder: u32) {
        if let Some(id) = self.picking() {
            self.model.marks.put_in(id, folder);
            if self.model.marks.get(id).is_some_and(|m| !m.is_folder()) {
                self.shelf.folder = folder;
            }
            self.shelf.pick = false;
            self.shelf.undo = None;
            self.marks_changed();
        }
    }

    pub(crate) fn pick_file(&mut self, k: usize) {
        self.shelf.ask = self.shelf.files.get(k).cloned().map(Ask::Read);
    }

    pub(crate) fn save_html(&mut self) {
        self.shelf.ask = Some(Ask::Write(self.model.marks.to_html()));
    }

    /// Start typing in a box, with what it holds selected.
    pub(crate) fn write(&mut self, w: Writing) {
        let get = |id| self.model.marks.get(id);
        let t = match w {
            Writing::Address => self.model.tab().url().to_string(),
            Writing::Name(id) => get(id).map(Mark::title).unwrap_or_default(),
            Writing::Url(id) => get(id).map(|m| m.url.clone()).unwrap_or_default(),
            Writing::Search => self.shelf.search.clone(),
            Writing::Folder => String::new(),
            Writing::SearchPast => self.past.search.clone(),
            Writing::Find => self.seek.as_ref().map(|s| s.text.clone()).unwrap_or_default(),
            Writing::SearchKeys => self.keys.search.clone(),
            Writing::Master | Writing::Again | Writing::Pin | Writing::Old => String::new(),
        };
        self.start_typing(w, &t);
    }

    /// The box with the caret loses it: what was typed counts.
    pub fn stop_typing(&mut self) {
        let Some(mut t) = self.typing.take() else { return };
        self.dirty = true;
        if self.writing.is_secret() {
            self.keys_typed(&t);
            return t.wipe();
        }
        let t = t.trim();
        match self.writing {
            Writing::Address => return,
            Writing::Search => return self.shelf.search = t.to_string(),
            Writing::SearchPast => return self.past.search = t.to_string(),
            Writing::SearchKeys => return self.keys.search = t.to_string(),
            Writing::Master | Writing::Again | Writing::Pin | Writing::Old => return,
            Writing::Find => {
                if let Some(s) = self.seek.as_mut() {
                    s.text = t.to_string();
                }
                return;
            }
            Writing::Name(id) => self.model.marks.rename(id, t),
            Writing::Url(id) => {
                let url = model::address(t, 0);
                if !url.starts_with(model::ENGINES[0].1) || t == url {
                    self.model.marks.set_url(id, &url);
                }
            }
            Writing::Folder if t.is_empty() => return,
            Writing::Folder => match (self.picking(), self.panel) {
                (Some(_), _) => {
                    let new = self.model.marks.add(0, t, "");
                    self.put_mark(new);
                }
                (_, Panel::Marks(p)) => {
                    self.model.marks.add(p, t, "");
                }
                _ => return,
            },
        }
        self.shelf.undo = None;
        self.marks_changed();
    }

    // ---- Moving one by hand ----------------------------------------------------------------

    /// Row `id` was held: it goes where the finger goes.
    pub(crate) fn lift(&mut self, id: u32) {
        if self.shelf.search.is_empty() {
            self.shelf.lift = Some(Lift { id, into: None });
            self.redraw();
        }
    }

    pub(crate) fn carry(&mut self, x: i32, y: i32) {
        let Some(l) = self.shelf.lift.as_mut() else { return };
        self.dirty = true;
        l.into = None;
        let Some(&(_, over)) = self.shelf.rows.iter().find(|r| r.0.has(x, y)) else { return };
        let folder = |id| self.model.marks.get(id).is_some_and(Mark::is_folder);
        if over == l.id {
        } else if folder(over) && !folder(l.id) {
            l.into = Some(over);
        } else if folder(over) == folder(l.id) {
            self.model.marks.swap_to(l.id, over);
            // (Until the next picture the rows are where they were.)
            self.shelf.rows.clear();
            self.shelf.undo = None;
            self.shelf.save = true;
        }
    }

    /// Near the panel's ends the list moves along.
    pub(crate) fn carry_on(&mut self) {
        if self.shelf.lift.is_none() {
            return;
        }
        let Some(r) = self.areas.iter().find(|a| a.1 == Area::Panel).map(|a| a.0) else { return };
        let (y, near, step) = (self.finger.1, self.s(60), self.s(8));
        let by = if y < r.y + near { -step } else if y > r.bottom() - near { step } else { 0 };
        if by != 0 {
            self.scroll(Area::Panel, by);
        }
    }

    pub(crate) fn put_down(&mut self) {
        let Some(l) = self.shelf.lift.take() else { return };
        if let Some(to) = l.into {
            self.model.marks.put_in(l.id, to);
            self.shelf.undo = None;
            self.shelf.save = true;
        }
        self.redraw();
    }

    // ---- Drawing ---------------------------------------------------------------------------

    fn mark_icon(&self, c: &mut Canvas, r: Rect, m: &Mark, k: &Colors) {
        if m.is_folder() {
            return c.icon(r, Icon::Folder, self.s(26), k.accent);
        }
        self.site_icon(c, r, &m.url, &m.title());
    }

    /// A site's little square, with the first letter of `t`.
    pub(crate) fn site_icon(&self, c: &mut Canvas, r: Rect, url: &str, t: &str) {
        let d = self.s(24);
        let b = rect(r.x + (r.w - d) / 2, r.y + (r.h - d) / 2, d, d);
        c.round(b, self.s(7), Ui::site_color(url));
        let l = t.chars().next().and_then(|c| c.to_uppercase().next()).unwrap_or('?');
        c.centred(b, l.encode_utf8(&mut [0; 4]), self.s(16), true, 0xFFFFFF);
    }

    /// Three dots: more about something.
    pub(crate) fn dots(&mut self, c: &mut Canvas, r: Rect, a: Act, k: &Colors) {
        if self.pressed(a) {
            c.round(r.inset(self.s(4)), self.s(12), k.on);
        }
        let (d, g) = (self.s(5).max(2), self.s(9).max(4));
        for i in -1..=1 {
            c.round(rect(r.x + (r.w - d) / 2 + i * g, r.y + (r.h - d) / 2, d, d), d / 2, k.dim);
        }
        self.hit(c, r, a);
    }

    pub(crate) fn draw_marks_bar(&mut self, c: &mut Canvas, r: Rect, k: &Colors) {
        c.fill(rect(r.x, r.y, r.w, 1), k.rule);
        let size = self.s(20);
        let pad = self.s(12);
        // All of them, at the right.
        let all = "All bookmarks";
        let long = r.w > self.s(900);
        let w = self.s(44) + if long { c.fonts.width(all, size, false) + pad } else { 0 };
        let b = rect(r.right() - w - self.s(8), r.y, w, r.h);
        let on = Act::Marks(0);
        if self.pressed(on) {
            c.round(b.inset(self.s(5)), self.s(11), k.on);
        }
        c.icon(rect(b.x, b.y, self.s(44), b.h), Icon::Folder, self.s(26), k.accent);
        if long {
            c.line(rect(b.x + self.s(44), b.y, w - self.s(44), b.h), all, size, false, k.text);
        }
        self.hit(c, b, on);
        let end = b.x - self.s(10);
        let marks = self.model.marks.inside(0);
        let mut x = r.x + self.s(8);
        if marks.is_empty() {
            c.line(rect(x + pad, r.y, end - x - pad, r.h), "Tap the star to keep a page here", size, false, k.dim);
            return;
        }
        for (i, m) in marks.iter().enumerate() {
            let t = m.title();
            let w = self.s(44) + c.fonts.width(&t, size, false).min(self.s(200)) + pad + 1;
            // Those with no room are behind the arrow.
            let more = if i + 1 < marks.len() { self.s(44) } else { 0 };
            if x + w + more > end {
                let b = rect(x, r.y, self.s(44), r.h);
                c.icon(b, Icon::Chevron, self.s(26), k.dim);
                self.hit(c, b, on);
                return;
            }
            let b = rect(x, r.y, w, r.h);
            let act = if m.is_folder() { Act::Folder(m.id) } else { Act::Open(m.id) };
            if self.pressed(act) || matches!(self.over, Over::Folder(f, _) if f == m.id) {
                c.round(b.inset(self.s(5)), self.s(11), k.on);
            }
            self.mark_icon(c, rect(x + self.s(4), r.y, self.s(40), r.h), m, k);
            c.line(rect(x + self.s(44), r.y, w - self.s(44) - pad / 2, r.h), &t, size, false, k.text);
            self.hit(c, b, act);
            x += w;
        }
    }

    /// The box or list over the page; `room`: where it may be.
    pub(crate) fn draw_over(&mut self, c: &mut Canvas, room: Rect, k: &Colors) {
        let gone = match self.over {
            Over::None => return,
            Over::Menu | Over::Spot | Over::Unlock => false,
            Over::Mark(id, _) | Over::Folder(id, _) => id != 0 && self.model.marks.get(id).is_none(),
        };
        if gone {
            self.over = Over::None;
            return;
        }
        // A tap anywhere else puts it away.
        self.hits.push((rect(0, 0, self.w, self.h), Act::CloseOver));
        let w = self.s(if matches!(self.over, Over::Mark(..) | Over::Unlock) { 480 } else { 420 }).min(room.w);
        let x = match self.over {
            Over::Folder(_, x) => x.min(room.right() - w - self.s(8)),
            _ => {
                let from = if self.over == Over::Menu { Act::Menu } else { Act::Mark };
                let star = self.hits.iter().find(|h| h.1 == from).map_or(room.right(), |h| h.0.right());
                star.min(room.right() - self.s(8)) - w
            }
        }
        .max(room.x);
        let m = self.s(if matches!(self.over, Over::Menu | Over::Spot) { 12 } else { 20 });
        let inside = self.over_h;
        // (How tall it is shows as it is drawn: the first time off the picture.)
        let h = (inside + 2 * m).min(room.h);
        // The menu comes out of its button.
        let low = self.over == Over::Menu && self.model.layout == model::Layout::Bottom;
        let r = rect(x, if low { room.bottom() - h } else { room.y.min(room.bottom() - h) }.max(0), w, h);
        let r = if self.over == Over::Spot {
            let (x, y) = self.spot_place(room, w, h);
            rect(x, y, w, h)
        } else if self.over == Over::Unlock {
            self.unlock_at(room, w, h)
        } else {
            r
        };
        c.round(r.inset(-1), self.s(20), k.rule);
        c.round(r, self.s(19), k.panel);
        self.hits.push((r, Act::Nothing));
        self.areas.push((r, Area::Over));
        let was = c.clip;
        c.clip = rect(r.x, r.y + m / 2, r.w, (r.h - m).max(0)).and(was);
        let top = r.y + m - self.over_scroll;
        let a = rect(r.x + m, top, r.w - 2 * m, 0);
        let end = match self.over {
            Over::Mark(id, new) => self.mark_box(c, a, id, new, k),
            Over::Folder(id, _) => self.folder_list(c, a, id, k),
            Over::Menu => self.menu_list(c, a, k),
            Over::Spot => self.spot_list(c, a, k),
            Over::Unlock => self.unlock_box(c, a, k),
            Over::None => top,
        };
        c.clip = was;
        self.limit[Area::Over as usize] = (end - top + 2 * m - r.h).max(0);
        self.over_scroll = self.over_scroll.min(self.limit[Area::Over as usize]);
        if self.over_h != end - top {
            self.over_h = end - top;
            // Now with the right height.
            self.draw_again = true;
        }
    }

    fn mark_box(&mut self, c: &mut Canvas, a: Rect, id: u32, new: bool, k: &Colors) -> i32 {
        let title = if self.shelf.pick { "Choose a folder" } else if new { "Bookmark saved" } else { "Bookmark" };
        c.line(rect(a.x, a.y, a.w, self.s(36)), title, self.s(26), true, k.text);
        let y = a.y + self.s(50);
        if self.shelf.pick {
            return self.pick_list(c, a, y, id, k);
        }
        let y = self.mark_fields(c, a, y, id, false, k);
        let (g, w, h) = (self.s(12), (a.w - self.s(12)) / 2, self.s(54));
        self.wide_button(c, rect(a.x, y, w, h), "Remove", Act::Remove(id), 0, k);
        self.wide_button(c, rect(a.x + w + g, y, w, h), "Done", Act::CloseOver, 2, k);
        y + h
    }

    /// `kind`: 0 removes something, 1 plain, 2 the main one.
    pub(crate) fn wide_button(&mut self, c: &mut Canvas, r: Rect, t: &str, a: Act, kind: u8, k: &Colors) {
        let red = if self.is_dark() { 0xFF7B72 } else { 0xC62828 };
        let col = if kind == 2 { k.accent } else { k.field };
        c.round(r, self.s(14), if self.pressed(a) { mix(col, k.dim, 60) } else { col });
        c.centred(r, t, self.s(22), kind == 2, [red, k.text, 0xFFFFFF][kind as usize]);
        self.hit(c, r, a);
    }

    /// Its name, its address (`all`) and its folder.
    fn mark_fields(&mut self, c: &mut Canvas, a: Rect, mut y: i32, id: u32, all: bool, k: &Colors) -> i32 {
        let Some(m) = self.model.marks.get(id).cloned() else { return y };
        y = self.label(c, a, y, "Name", k);
        y = self.text_box(c, a, y, Writing::Name(id), &m.title(), "Name", k);
        if all && !m.is_folder() {
            y = self.label(c, a, y, "Address", k);
            y = self.text_box(c, a, y, Writing::Url(id), &m.url, "Address", k);
        }
        y = self.label(c, a, y, "Folder", k);
        let r = rect(a.x, y, a.w, self.s(56));
        c.round(r, self.s(14), if self.pressed(Act::Pick) { k.on } else { k.field });
        c.icon(rect(r.x + self.s(8), r.y, self.s(40), r.h), Icon::Folder, self.s(26), k.accent);
        c.line(rect(r.x + self.s(54), r.y, r.w - self.s(100), r.h), &self.model.marks.folder_name(m.parent), self.s(22), false, k.text);
        c.icon(rect(r.right() - self.s(46), r.y, self.s(40), r.h), Icon::Chevron, self.s(26), k.dim);
        self.hit(c, r, Act::Pick);
        r.bottom() + self.s(18)
    }

    /// A box to type in, and what it holds while nobody types there.
    pub(crate) fn text_box(&mut self, c: &mut Canvas, a: Rect, y: i32, w: Writing, value: &str, hint: &str, k: &Colors) -> i32 {
        let r = rect(a.x, y, a.w, self.s(56));
        let on = self.typing.is_some() && self.writing == w;
        if on {
            c.ring(r, self.s(14), self.s(2).max(2), k.accent, k.field);
        } else {
            c.round(r, self.s(14), k.field);
        }
        let mut t = r.inset(self.s(4));
        (t.x, t.w) = (t.x + self.s(12), t.w - self.s(24));
        if matches!(w, Writing::Search | Writing::SearchPast | Writing::SearchKeys) {
            c.icon(rect(t.x - self.s(6), r.y, self.s(34), r.h), Icon::Find, self.s(25), k.dim);
            (t.x, t.w) = (t.x + self.s(36), t.w - self.s(36));
        }
        if on {
            self.draw_typed(c, t, self.s(22), hint, k);
        } else if value.is_empty() {
            c.line(t, hint, self.s(22), false, k.dim);
        } else {
            c.line(t, value, self.s(22), false, k.text);
        }
        self.hit(c, r, Act::Write(w));
        r.bottom() + self.s(16)
    }

    /// The folders `id` can go to.
    fn pick_list(&mut self, c: &mut Canvas, a: Rect, mut y: i32, id: u32, k: &Colors) -> i32 {
        let now = self.model.marks.get(id).map_or(0, |m| m.parent);
        let mut all: Vec<(i32, u32, String)> = [(0, 0, self.model.marks.folder_name(0))].into();
        all.extend(self.model.marks.folders().into_iter().filter(|(_, f)| !self.model.marks.within(f.id, id)).map(|(d, f)| (d + 1, f.id, f.title())));
        // (First, so it stays in sight over the keys.)
        y = self.text_box(c, a, y, Writing::Folder, "", "New folder", k) - self.s(6);
        let rh = self.s(58);
        for (deep, f, name) in all {
            let r = rect(a.x, y, a.w, rh);
            if self.pressed(Act::Put(f)) {
                c.round(r, self.s(14), k.on);
            }
            let x = r.x + self.s(26) * deep.min(6);
            c.icon(rect(x, y, self.s(44), rh), Icon::Folder, self.s(26), k.accent);
            c.line(rect(x + self.s(50), y, r.right() - x - self.s(96), rh), &name, self.s(22), f == now, k.text);
            if f == now {
                c.icon(rect(r.right() - self.s(44), y, self.s(40), rh), Icon::Check, self.s(26), k.accent);
            }
            self.hit(c, r, Act::Put(f));
            y += rh;
        }
        y
    }

    fn folder_list(&mut self, c: &mut Canvas, a: Rect, id: u32, k: &Colors) -> i32 {
        let marks = self.model.marks.inside(id);
        let (rh, mut y) = (self.s(56), a.y);
        let parent = self.model.marks.get(id).map_or(0, |m| m.parent);
        if parent != 0 {
            let r = rect(a.x, y, a.w, rh);
            c.icon(rect(r.x, y, self.s(44), rh), Icon::Back, self.s(26), k.accent);
            c.line(rect(r.x + self.s(50), y, r.w - self.s(50), rh), &self.model.marks.folder_name(id), self.s(21), true, k.text);
            self.hit(c, r, Act::Folder(parent));
            y += rh;
        }
        if marks.is_empty() {
            c.line(rect(a.x, y, a.w, rh), "This folder is empty", self.s(21), false, k.dim);
            y += rh;
        }
        for m in &marks {
            let r = rect(a.x, y, a.w, rh);
            y += rh;
            if r.and(c.clip).h == 0 {
                continue;
            }
            let act = if m.is_folder() { Act::Folder(m.id) } else { Act::Open(m.id) };
            if self.pressed(act) {
                c.round(r, self.s(13), k.on);
            }
            self.mark_icon(c, rect(r.x, r.y, self.s(44), rh), m, k);
            let side = if m.is_folder() { self.s(36) } else { 0 };
            c.line(rect(r.x + self.s(50), r.y, r.w - self.s(56) - side, rh), &m.title(), self.s(21), false, k.text);
            if side > 0 {
                c.icon(rect(r.right() - side, r.y, side, rh), Icon::Chevron, self.s(24), k.dim);
            }
            self.hit(c, r, act);
        }
        c.fill(rect(a.x, y + self.s(6), a.w, 1), k.rule);
        y += self.s(12);
        let pages = marks.iter().filter(|m| !m.is_folder()).count();
        let all = format!("Open all {pages} in tabs");
        let rows = [(all.as_str(), Act::OpenAll(id), (2..=20).contains(&pages)), ("Edit this folder", Act::Edit(id), true)];
        for (t, act, _) in rows.into_iter().filter(|r| r.2) {
            let r = rect(a.x, y, a.w, rh);
            if self.pressed(act) {
                c.round(r, self.s(13), k.on);
            }
            c.line(rect(r.x + self.s(12), y, r.w - self.s(24), rh), t, self.s(21), false, k.text);
            self.hit(c, r, act);
            y += rh;
        }
        y
    }

    /// The menu behind the three dots.
    fn menu_list(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let page = !self.model.tab().url().is_empty();
        let rows = [
            (Icon::Plus, "New tab", "Ctrl T", Act::NewTab, true),
            (Icon::Mask, "New private tab", "Ctrl Shift N", Act::NewPrivate, true),
            (Icon::Undo, "Reopen closed tab", "Ctrl Shift T", Act::Reopen, !self.model.closed.is_empty()),
            (Icon::Star, "Bookmarks", "Ctrl Shift O", Act::Marks(0), true),
            (Icon::Clock, "History", "Ctrl H", Act::History, true),
            (Icon::ToTray, "Downloads", "Ctrl J", Act::Downloads, true),
            (Icon::Key, "Passwords", "", Act::Keys, true),
            (Icon::Find, "Find in page", "Ctrl F", Act::Find(true), page),
            (Icon::Reader, if self.is_reading() { "Leave reading view" } else { "Reading view" }, "Ctrl Shift R", Act::Reader, page),
            (Icon::Tune, "Customise", "", Act::Tune, true),
        ];
        let (rh, mut y) = (self.s(58), a.y);
        for (i, name, keys, act, live) in rows {
            if matches!(act, Act::Marks(_) | Act::Find(_) | Act::Tune) {
                c.fill(rect(a.x - self.s(12), y + self.s(6), a.w + self.s(24), 1), k.rule);
                y += self.s(13);
            }
            let r = rect(a.x, y, a.w, rh);
            if live && self.pressed(act) {
                c.round(r, self.s(13), k.on);
            }
            let ink = if live { k.text } else { mix(k.panel, k.dim, 140) };
            c.icon(rect(r.x + self.s(4), y, self.s(44), rh), i, self.s(26), if live { k.dim } else { ink });
            c.line(rect(r.x + self.s(58), y, r.w - self.s(64), rh), name, self.s(22), false, ink);
            c.right_text(rect(r.x, y, r.w - self.s(12), rh), keys, self.s(18), false, if live { k.dim } else { ink });
            if live {
                self.hit(c, r, act);
            }
            y += rh;
        }
        y
    }

    // ---- The panel -------------------------------------------------------------------------

    pub(crate) fn marks_panel(&mut self, c: &mut Canvas, a: Rect, p: u32, k: &Colors) -> i32 {
        self.shelf.rows.clear();
        let found = self.typing.as_ref().filter(|_| self.writing == Writing::Search).map_or(self.shelf.search.clone(), |t| t.to_string());
        let searching = !found.trim().is_empty();
        let (title, back) = match self.model.marks.get(p) {
            Some(m) => (m.title(), Some(Act::Marks(m.parent))),
            None => ("Bookmarks".to_string(), None),
        };
        let list = if searching { self.model.marks.find(&found) } else { self.model.marks.inside(p) };
        let pages = list.iter().filter(|m| !m.is_folder()).count();
        let sub = format!("{pages} page{}{}", if pages == 1 { "" } else { "s" }, if searching { " found" } else { "" });
        let b = self.s(56);
        let mut y = self.head(c, rect(a.x, a.y, a.w - 2 * b, a.h), &title, &sub, back, k);
        let at = rect(a.right() - b, a.y - self.s(8), b, b);
        self.dots(c, at, Act::MarkTools, k);
        let plus = rect(at.x - b, at.y, b, b);
        if self.pressed(Act::Write(Writing::Folder)) {
            c.round(plus.inset(self.s(4)), self.s(12), k.on);
        }
        c.icon(plus, Icon::Plus, self.s(28), k.text);
        self.hit(c, plus, Act::Write(Writing::Folder));
        y = self.text_box(c, a, y - self.s(6), Writing::Search, &found, "Search bookmarks", k);
        if let Some((name, _)) = &self.shelf.undo {
            let t = format!("Deleted {name}");
            y = self.rows(c, a, y, &[(&t, Side::Text("Undo"), Act::Undo)], k);
        }
        if self.typing.is_some() && self.writing == Writing::Folder {
            y = self.text_box(c, a, y, Writing::Folder, "", "Name of the new folder", k);
        }
        for folders in [true, false] {
            let part: Vec<&Mark> = list.iter().filter(|m| m.is_folder() == folders).take(if searching { MOST } else { usize::MAX }).collect();
            if part.is_empty() {
                continue;
            }
            let rh = self.s(if folders { 64 } else { 74 });
            let card = rect(a.x, y, a.w, rh * part.len() as i32);
            self.long_card(c, card, rh, k);
            for (i, m) in part.into_iter().enumerate() {
                let r = rect(card.x, card.y + i as i32 * rh, card.w, rh);
                if r.and(c.clip).h > 0 {
                    self.mark_row(c, r, m, i > 0, k);
                }
            }
            y = card.bottom() + self.s(18);
        }
        let note = match (list.is_empty(), searching) {
            (true, true) => "No bookmark has these words.",
            (true, false) => "Nothing here yet. Tap the star on a page to keep it.",
            (false, false) => "Hold a bookmark to move it. The dots rename, move or delete it.",
            _ => "",
        };
        self.say_small(c, a, y, note, k.dim)
    }

    /// The card under rows `rh` high. (Of a long list only what can be seen is drawn.)
    pub(crate) fn long_card(&self, c: &mut Canvas, card: Rect, rh: i32, k: &Colors) {
        let y = card.y.max(c.clip.y - rh);
        let end = card.bottom().min(c.clip.bottom() + rh);
        if end > y {
            c.round(rect(card.x, y, card.w, end - y), self.s(17), k.card);
        }
    }

    /// Small text under a list. Returns the y below it.
    pub(crate) fn say_small(&self, c: &mut Canvas, a: Rect, mut y: i32, t: &str, ink: u32) -> i32 {
        for l in c.fonts.wrap(t, self.s(19), false, a.w - self.s(12)).into_iter().filter(|l| !l.is_empty()) {
            c.text(a.x + self.s(4), y, &l, self.s(19), false, ink);
            y += self.s(27);
        }
        y
    }

    /// An icon at the end of a row.
    pub(crate) fn small_button(&mut self, c: &mut Canvas, r: Rect, i: Icon, a: Act, k: &Colors) {
        if self.pressed(a) {
            c.round(r.inset(self.s(6)), self.s(12), k.on);
        }
        c.icon(r, i, self.s(24), k.dim);
        self.hit(c, r, a);
    }

    fn mark_row(&mut self, c: &mut Canvas, r: Rect, m: &Mark, line: bool, k: &Colors) {
        let act = Act::Row(m.id);
        let lift = self.shelf.lift;
        if lift.is_some_and(|l| l.id == m.id || l.into == Some(m.id)) {
            c.ring(r, self.s(15), self.s(2).max(2), k.accent, k.on);
        } else if self.pressed(act) {
            c.round(r, self.s(17), mix(k.card, k.dim, 50));
        } else if line {
            c.fill(rect(r.x + self.s(18), r.y, r.w - self.s(18), 1), k.rule);
        }
        self.mark_icon(c, rect(r.x + self.s(10), r.y, self.s(44), r.h), m, k);
        let d = self.s(56);
        let mut t = rect(r.x + self.s(62), r.y, r.w - self.s(68) - d, r.h);
        if m.is_folder() {
            let n = self.model.marks.inside(m.id).len().to_string();
            let w = c.fonts.width(&n, self.s(20), false) + self.s(8);
            c.right_text(t, &n, self.s(20), false, k.dim);
            t.w -= w;
            c.line(t, &m.title(), self.s(22), false, k.text);
        } else {
            c.line(rect(t.x, r.y + self.s(10), t.w, self.s(32)), &m.title(), self.s(22), false, k.text);
            c.line(rect(t.x, r.y + self.s(40), t.w, self.s(24)), &under(&m.url), self.s(17), false, k.dim);
        }
        self.hit(c, r, act);
        self.shelf.rows.push((r.and(c.clip), m.id));
        self.dots(c, rect(r.right() - d, r.y, d, r.h), Act::Edit(m.id), k);
    }

    pub(crate) fn edit_panel(&mut self, c: &mut Canvas, a: Rect, id: u32, k: &Colors) -> i32 {
        let Some(m) = self.model.marks.get(id).cloned() else {
            self.panel = Panel::Marks(0);
            return self.marks_panel(c, a, 0, k);
        };
        if self.shelf.pick {
            let y = self.head(c, a, "Choose a folder", &m.title(), Some(Act::Pick), k);
            return self.pick_list(c, a, y, id, k);
        }
        let (title, sub) = if m.is_folder() { ("Edit folder", format!("{} inside", self.model.marks.inside(id).len())) } else { ("Edit bookmark", model::host(&m.url).to_string()) };
        let mut y = self.head(c, a, title, &sub, Some(Act::Marks(m.parent)), k);
        y = self.mark_fields(c, a, y, id, true, k) + self.s(6);
        let h = self.s(56);
        if !m.is_folder() {
            self.wide_button(c, rect(a.x, y, a.w, h), "Open in a new tab", Act::OpenNew(id), 1, k);
            y += h + self.s(12);
        }
        self.wide_button(c, rect(a.x, y, a.w, h), if m.is_folder() { "Delete with all in it" } else { "Delete" }, Act::Remove(id), 0, k);
        y + h + self.s(12)
    }

    pub(crate) fn tools_panel(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let sub = format!("{} in all", self.model.marks.count());
        let mut y = self.head(c, a, "More for bookmarks", &sub, Some(Act::Marks(0)), k);
        let bar = self.model.bar;
        y = self.rows(c, a, y, &[("Bookmarks bar", Side::Switch(bar), Act::Set(Set::Bar)), ("Save all to a file", Side::More(""), Act::SaveHtml)], k);
        let mut text = |ui: &Ui, c: &mut Canvas, t: &str, ink: u32| {
            for l in c.fonts.wrap(t, ui.s(19), false, a.w - ui.s(12)) {
                c.text(a.x + ui.s(4), y, &l, ui.s(19), false, ink);
                y += ui.s(27);
            }
            y += ui.s(14);
        };
        if !self.shelf.said.is_empty() {
            text(self, c, &self.shelf.said, k.accent);
        }
        text(self, c, "To bring bookmarks in from another browser, export them there as an HTML file and put it in Downloads. It shows up here:", k.dim);
        let files = self.shelf.files.clone();
        if files.is_empty() {
            text(self, c, "No HTML file in Downloads.", k.dim);
            return y;
        }
        let rows: Vec<(&str, Side, Act)> = files.iter().enumerate().take(MOST).map(|(i, f)| (f.as_str(), Side::Text("Bring in"), Act::File(i))).collect();
        self.rows(c, a, y, &rows, k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Key;

    fn start() -> Ui {
        let mut ui = Ui::new("");
        ui.resize(1536, 890, 60, 230, 1000);
        ui.model.marks = Marks::default();
        ui.keyboard = true;
        ui
    }

    fn shown(ui: &mut Ui) {
        let mut px = alloc::vec![0; (ui.w * ui.h) as usize];
        while ui.dirty() {
            ui.draw(&mut px);
        }
    }

    fn at(ui: &mut Ui, a: Act) -> (i32, i32) {
        shown(ui);
        let r = ui.hits.iter().rev().find(|h| h.1 == a).unwrap_or_else(|| panic!("{a:?} isn't on screen")).0;
        let p = (r.x + r.w / 2, r.y + r.h / 2);
        assert_eq!(ui.find(p.0, p.1), Some(a), "something covers {a:?}");
        p
    }

    fn tap(ui: &mut Ui, a: Act) {
        let (x, y) = at(ui, a);
        ui.down(x, y, 0);
        ui.up(50);
    }

    fn typed(ui: &mut Ui, t: &str) {
        t.chars().for_each(|c| ui.key(Key::Char(c)));
    }

    fn names(ui: &Ui, p: u32) -> Vec<String> {
        ui.model.marks.inside(p).iter().map(Mark::title).collect()
    }

    #[test]
    fn the_star_keeps_a_page_with_a_name_and_a_folder() {
        let mut ui = start();
        ui.model.go("https://a.org/x");
        tap(&mut ui, Act::Mark);
        let id = ui.model.marks.at("https://a.org/x").unwrap();
        // The name is selected: typing replaces it.
        typed(&mut ui, "My page");
        tap(&mut ui, Act::Pick);
        tap(&mut ui, Act::Write(Writing::Folder));
        typed(&mut ui, "Reading");
        ui.key(Key::Enter);
        shown(&mut ui);
        assert_eq!(names(&ui, 0), ["Reading"]);
        assert_eq!(names(&ui, ui.model.marks.inside(0)[0].id), ["My page"]);
        tap(&mut ui, Act::CloseOver);
        assert_eq!(ui.over, Over::None);
        // The next one goes to the same folder; the star again shows it, Remove removes it.
        ui.model.go("https://b.org/");
        ui.key(Key::Ctrl('D'));
        ui.key(Key::Enter);
        assert_eq!((ui.over, names(&ui, ui.model.marks.inside(0)[0].id).len()), (Over::None, 2));
        ui.key(Key::Ctrl('D'));
        let b = ui.model.marks.at("https://b.org/").unwrap();
        tap(&mut ui, Act::Remove(b));
        assert!(ui.model.marks.at("https://b.org/").is_none() && ui.model.marks.get(id).is_some());
        assert!(ui.take_marks().is_some() && ui.take_marks().is_none());
    }

    #[test]
    fn a_tap_beside_the_box_closes_it_and_reaches_no_page() {
        let mut ui = start();
        ui.model.go(model::SAMPLE);
        ui.keyboard = false;
        tap(&mut ui, Act::Mark);
        shown(&mut ui);
        ui.down(100, 600, 0);
        ui.up(50);
        assert_eq!(ui.over, Over::None);
        assert!(ui.model.marks.at(model::SAMPLE).is_some(), "it stays saved");
    }

    #[test]
    fn the_bar_opens_pages_and_folders() {
        let mut ui = start();
        let f = ui.model.marks.add(0, "News", "");
        let deep = ui.model.marks.add(f, "World", "");
        let a = ui.model.marks.add(deep, "", "https://a.org/");
        let b = ui.model.marks.add(0, "", "https://b.org/");
        tap(&mut ui, Act::Open(b));
        assert_eq!(ui.model.tab().url(), "https://b.org/");
        tap(&mut ui, Act::Folder(f));
        tap(&mut ui, Act::Folder(deep));
        tap(&mut ui, Act::Open(a));
        assert_eq!((ui.model.tab().url(), ui.over), ("https://a.org/", Over::None));
        // More than fit: the rest are in the panel.
        for i in 0..60 {
            ui.model.marks.add(0, "A longer name", &format!("https://x{i}.org/"));
        }
        ui.redraw();
        tap(&mut ui, Act::Marks(0));
        assert_eq!(ui.panel, Panel::Marks(0));
    }

    #[test]
    fn the_panel_finds_edits_deletes_and_undoes() {
        let mut ui = start();
        let a = ui.model.marks.add(0, "Alpha", "https://a.org/");
        ui.model.marks.add(0, "Beta", "https://b.org/");
        ui.key(Key::CtrlShift('O'));
        tap(&mut ui, Act::Write(Writing::Search));
        typed(&mut ui, "alp");
        shown(&mut ui);
        let rows = |ui: &Ui| ui.hits.iter().filter(|h| matches!(h.1, Act::Row(_))).count();
        assert_eq!(rows(&ui), 1);
        tap(&mut ui, Act::Edit(a));
        tap(&mut ui, Act::Write(Writing::Url(a)));
        typed(&mut ui, "c.org/new");
        tap(&mut ui, Act::Write(Writing::Name(a)));
        typed(&mut ui, "Gamma");
        tap(&mut ui, Act::Marks(0));
        let m = ui.model.marks.get(a).unwrap();
        assert_eq!((m.url.as_str(), m.name.as_str()), ("https://c.org/new", "Gamma"));
        // Not an address: it stays.
        tap(&mut ui, Act::Write(Writing::Search));
        ui.key(Key::Escape);
        tap(&mut ui, Act::Edit(a));
        tap(&mut ui, Act::Write(Writing::Url(a)));
        typed(&mut ui, "two words");
        ui.key(Key::Enter);
        assert_eq!(ui.model.marks.get(a).unwrap().url, "https://c.org/new");
        tap(&mut ui, Act::Remove(a));
        assert_eq!(names(&ui, 0), ["Beta"]);
        tap(&mut ui, Act::Undo);
        assert_eq!(names(&ui, 0), ["Gamma", "Beta"]);
        tap(&mut ui, Act::Write(Writing::Folder));
        typed(&mut ui, "Box");
        ui.key(Key::Enter);
        assert_eq!(names(&ui, 0), ["Box", "Gamma", "Beta"]);
    }

    #[test]
    fn a_held_bookmark_moves_with_the_finger_and_into_folders() {
        let mut ui = start();
        let f = ui.model.marks.add(0, "Box", "");
        let ids: Vec<u32> = ["A", "B", "C"].iter().map(|n| ui.model.marks.add(0, n, &format!("https://{n}.org/"))).collect();
        ui.show_marks(0);
        let from = at(&mut ui, Act::Row(ids[0]));
        let to = at(&mut ui, Act::Row(ids[2]));
        ui.down(from.0, from.1, 0);
        ui.tick(600);
        for i in 1..=10 {
            ui.moved(from.0, from.1 + (to.1 - from.1) * i / 10, 600 + i as u64 * 16);
            shown(&mut ui);
        }
        ui.up(900);
        assert_eq!(names(&ui, 0), ["Box", "B", "C", "A"]);
        let from = at(&mut ui, Act::Row(ids[1]));
        let to = at(&mut ui, Act::Row(f));
        ui.down(from.0, from.1, 1000);
        ui.tick(1600);
        ui.moved(to.0, to.1, 1620);
        ui.up(1700);
        assert_eq!((names(&ui, 0), names(&ui, f)), (["Box", "C", "A"].map(String::from).to_vec(), ["B".to_string()].to_vec()));
        // Quickly moved instead, it scrolls.
        assert!(ui.shelf.lift.is_none() && ui.model.tabs.len() == 1);
    }

    #[test]
    fn files_go_out_and_come_in() {
        let mut ui = start();
        ui.model.marks.add(0, "A", "https://a.org/");
        ui.show_marks(0);
        tap(&mut ui, Act::MarkTools);
        assert_eq!(ui.take_ask(), Some(Ask::List));
        ui.set_files("b.html\nbookmarks.html\n");
        tap(&mut ui, Act::SaveHtml);
        let Some(Ask::Write(html)) = ui.take_ask() else { panic!() };
        tap(&mut ui, Act::File(1));
        assert_eq!(ui.take_ask(), Some(Ask::Read("bookmarks.html".into())));
        ui.bring_in(Some(&html));
        assert_eq!(ui.shelf.said, "Brought in 1 bookmark, in the folder Imported.");
        ui.bring_in(Some("nothing"));
        ui.bring_in(None);
        ui.saved_as(None);
        shown(&mut ui);
        // Its file: the newer whole one counts.
        let (k, one) = ui.take_marks().unwrap();
        ui.model.marks.add(0, "B", "https://b.org/");
        ui.shelf.save = true;
        let (l, two) = ui.take_marks().unwrap();
        assert_ne!(k, l);
        let mut new = start();
        new.load_marks([&one, &two]);
        assert_eq!(new.model.marks, ui.model.marks);
        new.load_marks([&two[..two.len() - 9], &one]);
        assert_eq!(new.model.marks.count(), 2);
        assert_eq!(new.take_marks(), None);
        let mut first = start();
        first.load_marks(["", ""]);
        assert!(first.take_marks().is_some(), "what the old file had is written down");
    }
}
