//! What the page area shows: the start page, the page kept inside the app to try the
//! browser on, or a page from the web (web.rs).

use crate::canvas::{Canvas, Icon, Rect, mix, rect};
use crate::model::{SAMPLE, WALLS, WORKSPACES};
use crate::ui::{Act, Area, Ui};
use alloc::format;
use alloc::string::{String, ToString};

impl Ui {
    /// The page (two in split view) in `r`; its background fills `back`, which shows
    /// through the glass bars and panels.
    pub(crate) fn draw_pages(&mut self, c: &mut Canvas, r: Rect, back: Rect) {
        let i = self.model.current();
        self.areas.push((r, Area::Page));
        self.web.places = [None; 2];
        let next = {
            let v = self.model.shown();
            let at = v.iter().position(|&k| k == i).unwrap_or(0);
            v.get((at + 1) % v.len().max(1)).copied().unwrap_or(i)
        };
        if !self.split || next == i {
            return self.draw_page(c, r, back, i, true);
        }
        let g = self.s(6);
        let w = (r.w - g) / 2;
        self.draw_page(c, rect(r.x, r.y, w, r.h), back, i, true);
        let right = rect(r.x + w + g, r.y, r.right() - r.x - w - g, r.h);
        let was = c.clip;
        c.clip = right.and(was);
        self.draw_page(c, right, right, next, false);
        c.clip = was;
        let line = self.colors().accent;
        c.fill(rect(r.x + w, r.y, g, r.h), line);
        if self.web.places[1].is_none() {
            self.hit(c, right, Act::Tab(next));
        }
    }

    /// The start page of a private tab: what that means. Returns its height.
    fn draw_private(&mut self, c: &mut Canvas, r: Rect, back: Rect, front: bool, scroll: i32) -> i32 {
        c.slope(back, 0x1A1130, 0x4A2F78);
        let was = c.clip;
        c.clip = r.and(was);
        let w = (r.w - self.s(60)).min(self.s(900)).max(self.s(100));
        let x = r.x + (r.w - w) / 2;
        let y0 = r.y + self.s(50) - scroll;
        let d = self.s(110);
        c.round_a(rect(x + (w - d) / 2, y0, d, d), d / 2, 0xFFFFFF, 36);
        c.icon(rect(x + (w - d) / 2, y0, d, d), Icon::Mask, self.s(66), 0xE9E0FF);
        let mut y = y0 + d + self.s(16);
        c.centred(rect(x, y, w, self.s(60)), "Private tab", self.s(46), true, 0xF4F0FC);
        y += self.s(84);
        self.search_field(c, rect(x, y, w, self.s(74)), front);
        y += self.s(108);
        for (i, t) in [
            (Icon::Clock, "Pages you open here don't go into history, and searches aren't remembered."),
            (Icon::Lock, "Sign-ins, cookies and site settings are gone when you close the last private tab."),
            (Icon::ToTray, "Files you save and bookmarks you add stay."),
            (Icon::Globe, "Sites, your network and your internet provider can still see your visits."),
        ] {
            c.icon(rect(x, y - self.s(6), self.s(44), self.s(40)), i, self.s(28), 0xC9B8F2);
            for l in c.fonts.wrap(t, self.s(23), false, w - self.s(60)) {
                c.text(x + self.s(58), y, &l, self.s(23), false, 0xE4DCF5);
                y += self.s(33);
            }
            y += self.s(16);
        }
        c.clip = was;
        y - y0 + self.s(90)
    }

    fn search_field(&mut self, c: &mut Canvas, f: Rect, front: bool) {
        c.round_a(f, self.s(24), 0xFFFFFF, 40);
        c.icon(rect(f.x + self.s(16), f.y, self.s(40), f.h), Icon::Find, self.s(30), 0xE8EAF2);
        c.line(rect(f.x + self.s(66), f.y, f.w - self.s(80), f.h), "Search the web", self.s(25), false, 0xDFE2EE);
        if front {
            self.hit(c, f, Act::Address);
        }
    }

    pub(crate) fn draw_page(&mut self, c: &mut Canvas, r: Rect, back: Rect, i: usize, front: bool) {
        let url = self.model.tabs[i].url().to_string();
        let limit = match url.as_str() {
            "" if self.model.tabs[i].private => self.draw_private(c, r, back, front, self.model.tabs[i].scroll),
            "" => self.draw_start(c, r, back, front, self.model.tabs[i].scroll),
            SAMPLE => self.draw_sample(c, r, back, i),
            _ => {
                self.draw_web(c, r, back, i, !front as usize);
                0
            }
        };
        if front {
            self.page_at = Some(r);
            self.limit[0] = (limit - r.h).max(0);
            if self.model.tabs[i].scroll > self.limit[0] {
                self.model.tabs[i].scroll = self.limit[0];
            }
        }
    }

    /// The start page. Returns its height.
    fn draw_start(&mut self, c: &mut Canvas, r: Rect, back: Rect, front: bool, scroll: i32) -> i32 {
        let (_, from, to) = WALLS[self.model.wall as usize];
        c.slope(back, from, to);
        let was = c.clip;
        c.clip = r.and(was);
        let w = (r.w - self.s(60)).min(self.s(1240)).max(self.s(100));
        let x = r.x + (r.w - w) / 2;
        let y0 = r.y + self.s(50) - scroll;
        let mut y = y0;
        let hello = match self.hour {
            5..=11 => "Good morning",
            12..=16 => "Good afternoon",
            _ => "Good evening",
        };
        c.centred(rect(x, y, w, self.s(70)), hello, self.s(58), true, 0xF2F3F8);
        let date = self.date.clone();
        c.centred(rect(x, y + self.s(76), w, self.s(32)), &date, self.s(24), false, 0xD4D6E6);
        y += self.s(136);
        self.search_field(c, rect(x, y, w, self.s(74)), front);
        y += self.s(112);
        if self.model.tiles && !self.model.marks.is_empty() {
            let cell = self.s(190);
            let cols = (w / cell).clamp(1, 6);
            let marks = self.model.marks.inside(0);
            let n = marks.len() as i32;
            let cw = w / cols.min(n.max(4)).max(1);
            let cols = w / cw.max(1);
            for (i, m) in marks.iter().enumerate() {
                let i = i as i32;
                let act = if m.is_folder() { Act::Marks(m.id) } else { Act::Open(m.id) };
                let (cx, cy) = (x + i % cols * cw, y + i / cols * self.s(158));
                let d = self.s(100);
                if rect(cx, cy, cw, self.s(142)).and(c.clip).h == 0 {
                    continue;
                }
                let b = rect(cx + (cw - d) / 2, cy, d, d);
                let name = m.title();
                let col = if m.is_folder() { 0x55607A } else { Ui::site_color(&m.url) };
                c.round(b, self.s(27), if self.pressed(act) { mix(col, 0, 70) } else { col });
                let mut buf = [0; 4];
                let l = name.chars().next().unwrap_or('?').to_uppercase().next().unwrap_or('?').encode_utf8(&mut buf);
                if m.is_folder() {
                    c.icon(b, Icon::Folder, self.s(54), 0xFFFFFF);
                } else {
                    c.centred(b, l, self.s(42), true, 0xFFFFFF);
                }
                c.centred(rect(cx, cy + d + self.s(8), cw - self.s(10), self.s(30)), &name, self.s(21), false, 0xEDEEF5);
                if front {
                    self.hit(c, rect(cx, cy, cw, self.s(142)), act);
                }
            }
            y += (n + cols - 1) / cols * self.s(158) + self.s(14);
        }
        if self.model.cards {
            let g = self.s(20);
            let cw = (w - 2 * g) / 3;
            let tabs = self.model.shown().len();
            let count = format!("{tabs} tab{} open", if tabs == 1 { "" } else { "s" });
            let marks = format!("{}", self.model.marks.count());
            let stopped = format!("{}", self.web.blocked);
            for (i, (small, big, under)) in [
                ("Workspace", WORKSPACES[self.model.space as usize], count.as_str()),
                ("Bookmarks", marks.as_str(), "add with the star"),
                ("Ads and trackers", stopped.as_str(), "blocked since the start"),
            ]
            .into_iter()
            .enumerate()
            {
                let b = rect(x + i as i32 * (cw + g), y, cw, self.s(160));
                c.round_a(b, self.s(22), 0x0D1226, 150);
                if i == 1 && front {
                    self.hit(c, b, Act::Marks(0));
                }
                let t = rect(b.x + self.s(22), b.y, b.w - self.s(34), 0);
                c.line(rect(t.x, b.y + self.s(20), t.w, self.s(26)), small, self.s(20), false, 0xBCC1D4);
                c.line(rect(t.x, b.y + self.s(54), t.w, self.s(46)), big, self.s(37), true, 0xF2F3F8);
                c.line(rect(t.x, b.y + self.s(112), t.w, self.s(26)), under, self.s(20), false, 0xBCC1D4);
            }
            y += self.s(160);
        }
        c.clip = was;
        y - y0 + self.s(90)
    }

    fn page_colors(&self, url: &str) -> (u32, u32, u32) {
        if self.model.site(url).dark { (0x14171E, 0xE6E8EE, 0xA9AFBD) } else { (0xFBFBFD, 0x1C1F26, 0x444A57) }
    }

    fn draw_sample(&mut self, c: &mut Canvas, r: Rect, back: Rect, i: usize) -> i32 {
        let (bg, ink, soft) = self.page_colors(SAMPLE);
        c.fill(back, bg);
        let was = c.clip;
        c.clip = r.and(was);
        let zoom = self.model.site(SAMPLE).zoom as i32;
        let z = |v: i32| self.s(v) * zoom / 100;
        let w = if self.reader { (r.w - self.s(60)).min(z(720)) } else { r.w - self.s(110) }.max(self.s(80));
        let x = r.x + (r.w - w) / 2;
        let y0 = r.y + self.s(44) - self.model.tabs[i].scroll;
        let mut y = y0;
        // What is looked for there, and how many times it came so far.
        let words = if i == self.model.current() { self.seek_words().unwrap_or_default() } else { String::new() };
        let (mut found, mut goal) = (0, None);
        let at = self.seek.as_ref().map_or(0, |s| s.at.max(1));
        let accent = self.colors().accent;
        let mut mark = |c: &mut Canvas, x: i32, y: i32, l: &str, size: i32, bold: bool| {
            for (a, b) in crate::seek::places(l, &words) {
                found += 1;
                let (p, q) = (c.fonts.width(&l[..a], size, bold), c.fonts.width(&l[..b], size, bold));
                let on = found == at;
                c.wash(rect(x + p, y, q - p, size * 6 / 5), if on { accent } else { 0xFFC83D }, if on { 150 } else { 120 });
                goal = goal.or(on.then_some(y));
            }
        };
        for l in c.fonts.wrap("A weekend on the ridge trail", z(50), true, w) {
            mark(c, x, y, &l, z(50), true);
            c.text(x, y, &l, z(50), true, ink);
            y += z(60);
        }
        y += z(20);
        if !self.reader {
            // A drawing: sky, sun and two hills.
            let b = rect(x, y, w, self.s(270));
            let clip = c.clip;
            c.clip = b.and(clip);
            c.slope(b, 0xF3B98A, 0xF7DCB4);
            let d = self.s(94);
            c.round(rect(b.x + b.w * 74 / 100 - d / 2, b.y + self.s(46), d, d), d / 2, 0xFFF3C9);
            for px in 0..b.w {
                let far = b.h * 25 / 100 + px * b.h * 55 / 100 / b.w.max(1);
                let near = b.h - px * b.h * 72 / 100 / b.w.max(1);
                c.fill(rect(b.x + px, b.y + far, 1, b.h), 0x5F8F8C);
                c.fill(rect(b.x + px, b.y + near, 1, b.h), 0x355A63);
            }
            c.clip = clip;
            c.trim(b, self.s(20), bg);
            y += b.h + z(30);
        }
        for p in [
            "This page is kept inside the browser, so you can try tabs, text size, dark pages, reader view and scrolling before pages come from the web.",
            "The path climbs gently through the pines for the first hour, then opens onto the ridge. Carry water, because the stream near the hut is often dry by late summer.",
            "Most walkers stop at the second marker, where the whole valley comes into view. The flat stones there make a good place to eat before the last climb.",
            "From the marker it is another two hours to the hut. The final stretch is steep but short, and there is a rope to hold where the rock is loose.",
            "Start back before noon on the second day. Clouds build quickly over the ridge in the afternoon, and the way down is slower than it looks on the map.",
        ] {
            for l in c.fonts.wrap(p, z(25), false, w) {
                mark(c, x, y, &l, z(25), false);
                c.text(x, y, &l, z(25), false, soft);
                y += z(39);
            }
            y += z(22);
        }
        if let Some(s) = self.seek.as_mut().filter(|_| i == self.model.current()) {
            if (s.count, s.at) != (found, s.at.clamp((found > 0) as i32, found)) {
                (s.count, s.at) = (found, s.at.clamp((found > 0) as i32, found));
                self.draw_again = true;
            }
            if let Some(to) = goal.filter(|_| core::mem::take(&mut self.seek_show)).filter(|to| !(r.y + self.s(100)..r.bottom() - self.s(60)).contains(to)) {
                let t = self.model.tab_mut();
                t.scroll = (t.scroll + to - r.y - r.h / 3).max(0);
                self.draw_again = true;
            }
        }
        c.clip = was;
        y - y0 + self.s(80)
    }
}
