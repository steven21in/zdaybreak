//! History: the pages that were visited, kept for 90 days in two files of their own that are
//! written in turn. Never those of private tabs, nor of sites with "Clear on close".

use crate::canvas::{Canvas, Icon, Rect, mix, rect};
use crate::clock::{self, DAY};
use crate::marks::under;
use crate::model::{self, Model};
use crate::panels::Side;
use crate::ui::{Act, Colors, Panel, Ui, Writing};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Visit {
    /// Names it until the browser closes.
    id: u32,
    when: u64,
    pub url: String,
    title: String,
}

#[derive(Default)]
pub(crate) struct Past {
    /// The oldest first.
    list: Vec<Visit>,
    last: u32,
    turn: u32,
    /// How many files are to be written: both when something was deleted.
    save: u8,
    /// Not before this time (milliseconds).
    due: u64,
    pub search: String,
    said: String,
}

const HEAD: &str = "LZHISTORY1 ";
const MOST: usize = 5000;
const DAYS: u64 = 90;
const SAVE_MS: u64 = 20_000;

impl Past {
    fn load(text: &str) -> Option<(Vec<Visit>, u32)> {
        let (head, rest) = text.split_once('\n')?;
        let turn = head.strip_prefix(HEAD)?.parse().ok()?;
        let list = rest.strip_suffix("END\n")?.lines().filter_map(|l| {
            let (first, title) = l.split_once('\t')?;
            let (when, url) = first.split_once(' ')?;
            Some(Visit { id: 0, when: when.parse().ok()?, url: url.to_string(), title: title.to_string() })
        });
        Some((list.collect(), turn))
    }

    /// Bring in the two files.
    fn fill(&mut self, files: [&str; 2]) {
        if let Some((mut list, turn)) = files.into_iter().filter_map(Self::load).max_by_key(|f| f.1) {
            for v in &mut list {
                self.last += 1;
                v.id = self.last;
            }
            (self.list, self.turn) = (list, turn);
        }
    }

    fn to_text(&self) -> String {
        let mut o = format!("{HEAD}{}\n", self.turn);
        for v in &self.list {
            o.push_str(&format!("{} {}\t{}\n", v.when, v.url, v.title));
        }
        o.push_str("END\n");
        o
    }

    /// `url` was opened. One line for each address and day: the last time.
    /// `itself`: the page changed its address without a tap (then it is still that page).
    fn add(&mut self, url: &str, now: u64, itself: bool) {
        let same = |v: &Visit| model::host(&v.url) == model::host(url) && now < v.when + 10;
        if itself && self.list.last().is_some_and(same) {
            self.list.pop();
        }
        self.list.retain(|v| v.url != url || v.when / DAY != now / DAY);
        self.last += 1;
        self.list.push(Visit { id: self.last, when: now, url: url.to_string(), title: String::new() });
        let old = now.saturating_sub(DAYS * DAY);
        self.list.retain(|v| v.when >= old);
        let over = self.list.len().saturating_sub(MOST);
        self.list.drain(..over);
        self.save = self.save.max(1);
    }

    fn name(&mut self, url: &str, title: &str) {
        if let Some(v) = self.list.iter_mut().rev().take(20).find(|v| v.url == url) {
            v.title = title.chars().filter(|c| !c.is_control()).take(200).collect();
            self.save = self.save.max(1);
        }
    }

    /// The newest first, those with all of the words.
    fn find(&self, words: &str) -> Vec<&Visit> {
        let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
        let hit = |v: &&Visit| {
            let t = format!("{} {}", v.title, v.url).to_lowercase();
            words.iter().all(|w| t.contains(w.as_str()))
        };
        self.list.iter().rev().filter(hit).collect()
    }
}

/// May this visit be written down?
fn wanted(m: &Model, key: u32, url: &str) -> bool {
    let web = url.starts_with("https://") || url.starts_with("http://");
    web && url.len() < 2000 && !url.contains(char::is_whitespace) && !m.site(url).forget && m.tabs.iter().any(|t| t.key == key && !t.private)
}

impl Ui {
    /// History from its two files (each is written in turn, so one is always whole).
    pub fn load_past(&mut self, files: [&str; 2]) {
        self.past.fill(files);
    }

    /// What to write down, and into which of the two files: not at once, but when the window
    /// closes (`now` None) or something was deleted.
    pub fn take_past(&mut self, now: Option<u64>) -> Option<(usize, String)> {
        let p = &mut self.past;
        if p.save == 0 || p.save == 1 && now.is_some_and(|n| n < p.due) {
            return None;
        }
        p.save -= 1;
        p.due = if p.save > 0 { 0 } else { now.unwrap_or(0) + SAVE_MS };
        p.turn += 1;
        Some((p.turn as usize % 2, p.to_text()))
    }

    /// Tab `key` is at `url` now.
    pub(crate) fn visited(&mut self, key: u32, url: &str, itself: bool) {
        let Some(t) = self.model.tabs.iter_mut().find(|t| t.key == key) else { return };
        // (Loaded again, or woken up.)
        if t.noted == url {
            return;
        }
        t.noted = url.to_string();
        if wanted(&self.model, key, url) {
            self.past.add(url, self.now, itself);
        }
    }

    pub(crate) fn visit_named(&mut self, key: u32, url: &str, title: &str) {
        if wanted(&self.model, key, url) {
            self.past.name(url, title);
        }
    }

    /// It didn't open: not a visit.
    pub(crate) fn not_visited(&mut self, key: u32, url: &str) {
        if self.past.list.last().is_some_and(|v| v.url == url && self.model.tabs.iter().any(|t| t.key == key && !t.private)) {
            self.past.list.pop();
        }
        if let Some(t) = self.model.tabs.iter_mut().find(|t| t.key == key) {
            t.noted.clear();
        }
    }

    pub(crate) fn open_visit(&mut self, id: u32, new_tab: bool) {
        let Some(url) = self.past.list.iter().find(|v| v.id == id).map(|v| v.url.clone()) else { return };
        if new_tab {
            self.model.open(&url);
        } else {
            self.visit(url);
        }
        self.changed();
    }

    pub(crate) fn drop_visit(&mut self, id: u32) {
        self.past.list.retain(|v| v.id != id);
        self.past.save = 2;
    }

    /// Clear the last hour (0), today (1) or everything (2).
    pub(crate) fn clear_past(&mut self, how: u8) {
        let from = match how {
            0 => self.now.saturating_sub(3600),
            1 => self.now / DAY * DAY,
            _ => 0,
        };
        let before = self.past.list.len();
        self.past.list.retain(|v| v.when < from);
        let n = before - self.past.list.len();
        self.past.save = 2;
        self.model.closed.clear();
        self.past.said = format!("{} page{} removed from history.", n, if n == 1 { "" } else { "s" });
    }

    pub(crate) fn show_past(&mut self) {
        self.past.said.clear();
        self.show_panel(Panel::History);
    }

    pub(crate) fn past_panel(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let words = self.typing.as_ref().filter(|_| self.writing == Writing::SearchPast).map_or(self.past.search.clone(), |t| t.to_string());
        let searching = !words.trim().is_empty();
        // (Taken out while it is drawn.)
        let past = core::mem::take(&mut self.past);
        let list = past.find(&words);
        let n = list.len();
        let sub = format!("{n} page{}{}", if n == 1 { "" } else { "s" }, if searching { " found" } else { " in the last 90 days" });
        let mut y = self.head(c, a, "History", &sub, None, k);
        y = self.text_box(c, a, y - self.s(6), Writing::SearchPast, &words, "Search history", k);
        if !past.list.is_empty() {
            y = self.rows(c, a, y, &[("Clear history", Side::More(""), Act::ClearPage)], k);
        }
        let rh = self.s(74);
        for day in list.chunk_by(|a, b| a.when / DAY == b.when / DAY) {
            y = self.label(c, a, y, &clock::day_of(day[0].when, self.now), k);
            self.long_card(c, rect(a.x, y, a.w, rh * day.len() as i32), rh, k);
            for (i, v) in day.iter().enumerate() {
                let r = rect(a.x, y + i as i32 * rh, a.w, rh);
                if r.and(c.clip).h > 0 {
                    self.visit_row(c, r, v, i > 0, k);
                }
            }
            y += rh * day.len() as i32 + self.s(18);
        }
        let note = match (n == 0, searching) {
            (true, true) => "No page you visited has these words.",
            (true, false) => "Pages you visit show up here. Those of private tabs never do.",
            _ => "Hold a page to open it in a new tab.",
        };
        y = self.say_small(c, a, y, note, k.dim);
        self.past = past;
        y
    }

    fn visit_row(&mut self, c: &mut Canvas, r: Rect, v: &Visit, line: bool, k: &Colors) {
        let act = Act::Visit(v.id);
        if self.pressed(act) {
            c.round(r, self.s(17), mix(k.card, k.dim, 50));
        } else if line {
            c.fill(rect(r.x + self.s(18), r.y, r.w - self.s(18), 1), k.rule);
        }
        let title = if v.title.is_empty() { model::title_of(&v.url) } else { v.title.clone() };
        self.site_icon(c, rect(r.x + self.s(10), r.y, self.s(44), r.h), &v.url, &title);
        let d = self.s(56);
        let t = rect(r.x + self.s(62), r.y, r.w - self.s(68) - d, 0);
        c.line(rect(t.x, r.y + self.s(10), t.w, self.s(32)), &title, self.s(22), false, k.text);
        c.line(rect(t.x, r.y + self.s(40), t.w, self.s(24)), &format!("{} · {}", clock::time(v.when), under(&v.url)), self.s(17), false, k.dim);
        self.hit(c, r, act);
        self.small_button(c, rect(r.right() - d, r.y, d, r.h), Icon::Close, Act::DropVisit(v.id), k);
    }

    pub(crate) fn clear_panel(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let mut y = self.head(c, a, "Clear history", "What was visited in", Some(Act::History), k);
        let h = self.s(56);
        for (i, t) in ["The last hour", "Today", "All 90 days"].into_iter().enumerate() {
            self.wide_button(c, rect(a.x, y, a.w, h), t, Act::Clear(i as u8), 0, k);
            y += h + self.s(12);
        }
        y += self.s(6);
        if !self.past.said.is_empty() {
            let said = self.past.said.clone();
            y = self.say_small(c, a, y, &said, k.accent) + self.s(10);
        }
        self.say_small(c, a, y, "Bookmarks, downloads and what sites keep themselves, such as staying signed in, are not touched. For one site, \"Clear on close\" in its panel removes that too.", k.dim)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 155_591 * DAY + 14 * 3600;

    fn at(url: &str) -> (Ui, u32) {
        let mut ui = Ui::new("");
        ui.now = NOW;
        ui.model.go(url);
        let k = ui.model.tab().key;
        (ui, k)
    }

    fn urls(ui: &Ui) -> Vec<&str> {
        ui.past.list.iter().map(|v| v.url.as_str()).collect()
    }

    #[test]
    fn visits_are_kept_once_a_day_with_their_titles() {
        let (mut ui, k) = at("https://a.org/");
        for u in ["https://a.org/", "https://a.org/", "https://b.org/x"] {
            ui.now += 60;
            ui.visited(k, u, false);
        }
        ui.visit_named(k, "https://b.org/x", "The\tB\npage");
        ui.now += 60;
        ui.visited(k, "https://a.org/", false);
        assert_eq!(urls(&ui), ["https://b.org/x", "https://a.org/"]);
        assert_eq!(ui.past.find("PAGE b.org").len(), 1);
        assert_eq!(ui.past.find("page a.org").len(), 0);
        // The next day it is another visit, and after 90 days gone.
        ui.now += DAY;
        ui.visited(k, "https://b.org/x", false);
        assert_eq!(urls(&ui).len(), 3);
        ui.now += 90 * DAY;
        ui.visited(k, "https://c.org/", false);
        assert_eq!(urls(&ui), ["https://b.org/x", "https://c.org/"]);
    }

    #[test]
    fn a_page_that_moves_by_itself_is_one_visit() {
        let (mut ui, k) = at("https://map.org/");
        ui.visited(k, "https://map.org/", false);
        for i in 0..5 {
            ui.now += 1;
            ui.visited(k, &format!("https://map.org/@{i}"), true);
        }
        assert_eq!(urls(&ui), ["https://map.org/@4"]);
        ui.now += 60;
        ui.visited(k, "https://map.org/town", true);
        assert_eq!(urls(&ui).len(), 2);
    }

    #[test]
    fn private_tabs_and_forgotten_sites_leave_nothing() {
        let (mut ui, k) = at("https://a.org/");
        ui.model.change_site("https://a.org/", |s| s.forget = true);
        ui.visited(k, "https://a.org/", false);
        ui.model.open_private("https://secret.org/");
        let p = ui.model.tab().key;
        ui.visited(p, "https://secret.org/", false);
        ui.visit_named(p, "https://secret.org/", "Secret");
        assert!(ui.past.list.is_empty() && ui.take_past(None).is_none());
        ui.visited(k, "file:///C:/x", false);
        assert!(ui.past.list.is_empty());
    }

    #[test]
    fn the_newer_whole_file_counts_and_what_is_deleted_leaves_both() {
        let (mut ui, k) = at("https://a.org/");
        ui.visited(k, "https://a.org/", false);
        let one = ui.take_past(Some(SAVE_MS)).unwrap();
        ui.visited(k, "https://b.org/", false);
        assert!(ui.take_past(Some(SAVE_MS + 5)).is_none(), "not at once");
        let two = ui.take_past(None).unwrap();
        assert_ne!(one.0, two.0);
        let mut new = Ui::new("");
        new.load_past([&one.1, &two.1]);
        assert_eq!(urls(&new).len(), 2);
        let mut cut = Ui::new("");
        cut.load_past([&one.1, &two.1[..two.1.len() - 3]]);
        assert_eq!(urls(&cut), ["https://a.org/"]);
        new.now = NOW;
        new.drop_visit(2);
        let both = [new.take_past(Some(0)).unwrap(), new.take_past(Some(0)).unwrap()];
        assert!(both[0].0 != both[1].0 && both.iter().all(|f| !f.1.contains("b.org")));
        new.act(Act::Clear(0));
        assert!(new.past.list.is_empty() && new.past.save == 2);
    }

    #[test]
    fn a_page_that_failed_is_no_visit() {
        let (mut ui, k) = at("https://a.org/");
        ui.visited(k, "https://a.org/", false);
        ui.not_visited(k, "https://a.org/");
        assert!(ui.past.list.is_empty());
        ui.visited(k, "https://a.org/", false);
        assert_eq!(ui.past.list.len(), 1);
    }
}
