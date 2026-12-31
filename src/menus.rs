//! The menu of what is under a finger held still (or the right button): a link, a picture,
//! chosen text, a field, or the page. The engine says what is there (apps/engine/menu.c).

use crate::bookmarks::Over;
use crate::canvas::{Canvas, Icon, Rect, mix, rect};
use crate::model::search;
use crate::web::is_web;
use crate::ui::{Act, Colors, Key, Ui};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// Chosen text on one line, without what stands for pictures and boxes in it.
fn plain(t: &str) -> String {
    t.split(|c: char| c.is_whitespace() || c == '\u{FFFC}').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// What can be picked there.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    OpenLink,
    OpenPrivate,
    CopyLink,
    SaveLink,
    OpenPicture,
    SavePicture,
    CopyPicture,
    Cut,
    Copy,
    Paste,
    All,
    Search,
}

/// What the finger is on. An address is empty when there is none, "+" when it is too long
/// to be said (the engine still knows it).
#[derive(Default)]
pub(crate) struct Spot {
    key: u32,
    at: (i32, i32),
    /// Bits: a field, cut, copy, choose all.
    can: u8,
    link: String,
    picture: String,
    words: String,
}

type Row = (Icon, String, Act, bool);

impl Ui {
    /// "menu K X Y CAN LINK PICTURE WORDS".
    pub(crate) fn menu_wanted(&mut self, key: u32, rest: &str) {
        let w: Vec<&str> = rest.splitn(6, ' ').collect();
        let [x, y, can, link, picture, words] = w[..] else { return };
        let (Ok(x), Ok(y), Ok(can)) = (x.parse::<i32>(), y.parse::<i32>(), can.parse()) else { return };
        // (By now it may be out of sight, or in full screen.)
        let Some((_, r)) = self.web.places.iter().flatten().find(|p| p.0 == key).copied() else { return };
        if self.full() {
            return;
        }
        let url = |t: &str| if t == "-" { String::new() } else { t.to_string() };
        self.spot = Spot { key, at: (r.x + x, r.y + y), can, link: url(link), picture: url(picture), words: plain(words) };
        self.stop_typing();
        self.over = Over::Spot;
        (self.over_scroll, self.over_h) = (0, 0);
        self.dirty = true;
    }

    /// The right button on a page. False: nothing there takes it.
    pub fn page_right(&mut self, x: i32, y: i32) -> bool {
        let Some((k, r)) = self.place_at(x, y).filter(|_| self.find(x, y).is_none()) else { return false };
        self.stop_typing();
        self.web_focus(k);
        self.web.out.push(format!("mouse {k} 4 {} {}", x - r.x, y - r.y));
        true
    }

    /// Another page came in tab `key`: the menu was about the one before.
    pub(crate) fn spot_gone(&mut self, key: u32) {
        if self.over == Over::Spot && self.spot.key == key {
            self.over = Over::None;
            self.dirty = true;
        }
    }

    fn spot_rows(&self) -> Vec<Vec<Row>> {
        let (s, mut all) = (&self.spot, Vec::new());
        let row = |i, t: &str, p| (i, t.to_string(), Act::Picked(p), true);
        let private = self.web.secret(s.key);
        if !s.link.is_empty() {
            let mut g = Vec::new();
            if is_web(&s.link) {
                g.push(row(Icon::Plus, "Open in new tab", Pick::OpenLink));
                if !private {
                    g.push(row(Icon::Mask, "Open in private tab", Pick::OpenPrivate));
                }
                g.push(row(Icon::ToTray, "Save what it leads to", Pick::SaveLink));
            }
            g.push(row(Icon::Copy, "Copy address", Pick::CopyLink));
            all.push(g);
        }
        if !s.picture.is_empty() {
            let mut g = Vec::new();
            if is_web(&s.picture) {
                g.push(row(Icon::Picture, "Open picture in new tab", Pick::OpenPicture));
            }
            g.push(row(Icon::ToTray, "Save picture", Pick::SavePicture));
            if s.picture != "+" {
                g.push(row(Icon::Copy, "Copy picture's address", Pick::CopyPicture));
            }
            all.push(g);
        }
        let mut g = Vec::new();
        if s.can & 2 != 0 {
            g.push(row(Icon::Cut, "Cut", Pick::Cut));
        }
        if s.can & 4 != 0 && !s.words.is_empty() {
            g.push(row(Icon::Copy, "Copy", Pick::Copy));
        }
        if s.can & 1 != 0 {
            g.push(row(Icon::Page, "Paste", Pick::Paste));
            g.push((Icon::Check, "Choose all".to_string(), Act::Picked(Pick::All), s.can & 8 != 0));
        }
        if !s.words.is_empty() && s.link.is_empty() {
            let short: String = s.words.chars().take(18).collect();
            let more = if short.len() < s.words.len() { "…" } else { "" };
            g.push(row(Icon::Find, &format!("Search for “{}{more}”", short.trim_end()), Pick::Search));
        }
        if !g.is_empty() {
            all.push(g);
        }
        if all.is_empty() {
            let url = self.model.tab().url();
            let step = |i, t: &str, a, on| (i, t.to_string(), a, on);
            all.push(alloc::vec![step(Icon::Back, "Back", Act::Back, self.can_go(true)), step(Icon::Forward, "Forward", Act::Forward, self.can_go(false)), step(Icon::Reload, "Reload", Act::Reload, true)]);
            all.push(alloc::vec![
                step(Icon::Star, if self.model.marks.at(url).is_some() { "Edit bookmark" } else { "Bookmark this page" }, Act::Mark, true),
                step(Icon::Find, "Find in page", Act::Find(true), true),
                step(Icon::Reader, if self.is_reading() { "Leave reading view" } else { "Reading view" }, Act::Reader, true),
            ]);
        }
        all
    }

    /// Where the menu goes: at the finger, all of it inside `room`.
    pub(crate) fn spot_place(&self, room: Rect, w: i32, h: i32) -> (i32, i32) {
        let ((x, y), g) = (self.spot.at, self.s(10));
        let below = y + g + h <= room.bottom();
        let y = if below || y - g - h < room.y { y + g } else { y - g - h };
        (x.min(room.right() - w - g).max(room.x), y.min(room.bottom() - h).max(room.y))
    }

    pub(crate) fn spot_list(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let (rh, mut y) = (self.s(56), a.y);
        let url = if self.spot.link.is_empty() { &self.spot.picture } else { &self.spot.link };
        if url.len() > 1 {
            // Where it leads, before going there.
            c.line(rect(a.x + self.s(12), y, a.w - self.s(24), self.s(40)), url, self.s(18), false, k.dim);
            y += self.s(42);
        }
        for (n, group) in self.spot_rows().into_iter().enumerate() {
            if n > 0 {
                c.fill(rect(a.x - self.s(12), y + self.s(6), a.w + self.s(24), 1), k.rule);
                y += self.s(13);
            }
            for (i, name, act, live) in group {
                let r = rect(a.x, y, a.w, rh);
                if live && self.pressed(act) {
                    c.round(r, self.s(13), k.on);
                }
                let faint = mix(k.panel, k.dim, 140);
                c.icon(rect(r.x + self.s(4), y, self.s(44), rh), i, self.s(26), if live { k.dim } else { faint });
                c.line(rect(r.x + self.s(58), y, r.w - self.s(64), rh), &name, self.s(22), false, if live { k.text } else { faint });
                if live {
                    self.hit(c, r, act);
                }
                y += rh;
            }
        }
        y
    }

    pub(crate) fn picked(&mut self, p: Pick) {
        let s = core::mem::take(&mut self.spot);
        let mut say = |what: &str| self.web.out.push(format!("pick {} {what}", s.key));
        match p {
            Pick::OpenLink => return self.open_beside(s.key, &s.link, false),
            Pick::OpenPrivate => return self.open_beside(s.key, &s.link, true),
            Pick::OpenPicture => return self.open_beside(s.key, &s.picture, false),
            Pick::Search => {
                let url = search(&s.words, self.model.engine);
                self.model.open_from(s.key, &url);
                return self.changed();
            }
            Pick::Paste => self.paste = true,
            Pick::CopyLink => say("copylink"),
            Pick::SaveLink => say("savelink"),
            Pick::SavePicture => say("savepicture"),
            Pick::CopyPicture => say("copypicture"),
            Pick::Cut => say("cut"),
            Pick::Copy => say("copy"),
            Pick::All => say("all"),
        }
    }

    /// In a tab behind this one, as in other browsers: it is read later. A private one comes
    /// to the front: that it is private should be seen.
    fn open_beside(&mut self, key: u32, url: &str, private: bool) {
        let front = self.model.current();
        if private {
            self.model.open_private(url);
        } else {
            self.model.open_from(key, url);
            self.model.front[self.model.space as usize] = front;
        }
        self.changed();
    }

    /// Text the person pasted: into the page's field with all its lines, or the first one into
    /// the browser's own box.
    pub fn pasted(&mut self, t: &str) {
        let Some(k) = self.typing_in() else {
            for c in t.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(2000) {
                self.key(Key::Char(c));
            }
            return;
        };
        let line = t.replace("\r\n", "\n").replace('\n', "\u{2028}");
        self.web.out.push(format!("paste {k} {line}"));
        if let Some(p) = self.web.pages.get_mut(&k) {
            p.typed = true;
        }
    }

    /// Paste was picked: the desktop is asked, whose clipboard it is.
    pub fn take_paste(&mut self) -> bool {
        core::mem::take(&mut self.paste)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::tests::{draw, start};

    #[test]
    fn a_links_menu_opens_tabs_and_asks_the_engine() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        draw(&mut ui, &mut px);
        let k = ui.model.tab().key;
        for m in ["menu", "menu 1", "menu 1 2 3", "menu 1 x y 0 - - "] {
            ui.engine_says(m);
        }
        assert!(ui.over == Over::None);
        ui.engine_says(&format!("menu {k} 20 30 4 https://b.org/x https://b.org/p.png "));
        draw(&mut ui, &mut px);
        ui.act(Act::Picked(Pick::OpenLink));
        assert!(ui.over == Over::None && ui.model.tab().key == k, "behind this one");
        assert_eq!(ui.model.tabs.last().unwrap().url(), "https://b.org/x");
        for (p, m) in [(Pick::SaveLink, "savelink"), (Pick::CopyPicture, "copypicture")] {
            ui.engine_says(&format!("menu {k} 20 30 4 https://b.org/x https://b.org/p.png "));
            ui.act(Act::Picked(p));
            assert_eq!(ui.take_messages().last().unwrap(), &format!("pick {k} {m}"));
        }
        ui.engine_says(&format!("menu {k} 20 30 4 - - red \u{FFFC} green & more"));
        let rows = ui.spot_rows();
        assert_eq!(rows.concat().iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), ["Copy", "Search for “red green & more”"]);
        ui.act(Act::Picked(Pick::Search));
        assert!(ui.model.tab().url().ends_with("red+green+%26+more") && ui.model.tab().key != k);
        // It goes with the page it is about, and when the person types on.
        for (gone, m) in [(true, format!("url {k} https://a.org/2")), (false, String::from("url 99 https://a.org/3"))] {
            ui.engine_says(&format!("menu {k} 20 30 0 - - "));
            ui.engine_says(&m);
            assert_eq!(ui.over == Over::None, gone, "{m}");
        }
        ui.key(Key::Char('a'));
        assert!(ui.over == Over::None);
        ui.engine_says("copied 0 one\u{2028}two");
        assert_eq!(ui.take_copied().unwrap(), "one\ntwo");
    }

    #[test]
    fn the_menu_stays_in_the_window_and_pastes_all_lines() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        draw(&mut ui, &mut px);
        let k = ui.model.tab().key;
        let r = ui.web.places[0].unwrap().1;
        for (x, y) in [(0, 0), (r.w - 1, r.h - 1), (r.w / 2, r.h / 2)] {
            ui.engine_says(&format!("menu {k} {x} {y} 9 - - "));
            draw(&mut ui, &mut px);
            draw(&mut ui, &mut px);
            let b = ui.hits.iter().rev().find(|h| h.1 == Act::Nothing).unwrap().0;
            assert!(b.x >= 0 && b.y >= r.y && b.right() <= ui.w && b.bottom() <= ui.h, "{b:?}");
        }
        ui.act(Act::Picked(Pick::Paste));
        assert!(ui.take_paste() && !ui.take_paste());
        ui.web.focus = Some(k);
        ui.take_messages();
        ui.pasted("a b\r\nc");
        assert_eq!(ui.take_messages(), [format!("paste {k} a b\u{2028}c")]);
        assert_eq!(ui.keep(), 1);
        ui.act(Act::Address);
        ui.pasted("one\ntwo");
        assert_eq!(ui.typing.as_ref().unwrap().to_string(), "one");
    }
}
