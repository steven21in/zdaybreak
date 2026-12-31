//! What was blocked on a page: the list in the panel, and the small pop-up that shows it
//! for a few seconds, without a sound and without taking the keys.

use crate::canvas::{Canvas, Icon, Rect, rect};
use crate::panels::Side;
use crate::ui::{Act, Colors, Panel, Set, Ui};
use crate::web::Page;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

const SHOWN_MS: u64 = 5000;

pub(crate) struct Popup {
    /// The tab it is about, and when it goes away (None: it only just came).
    key: u32,
    until: Option<u64>,
}

/// A kind of request (guard.c, kind_of) in words: one, and several.
fn words(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "script" => ("script", "scripts"),
        "image" => ("picture", "pictures"),
        "sub_frame" => ("embedded page", "embedded pages"),
        "stylesheet" => ("style sheet", "style sheets"),
        "font" => ("font", "fonts"),
        "media" => ("video or sound", "videos or sounds"),
        "xhr" => ("data request", "data requests"),
        "ping" | "csp_report" => ("report", "reports"),
        _ => ("other request", "other requests"),
    }
}

/// One line for each server, the most blocked first: name, how many, of which kinds.
fn servers(p: &Page) -> Vec<(&str, u32, String)> {
    let mut v: Vec<(&str, u32, String)> = Vec::new();
    for (host, kind, n) in &p.stopped {
        let (one, more) = words(kind);
        let what = format!("{n} {}", if *n == 1 { one } else { more });
        match v.iter_mut().find(|s| s.0 == host) {
            Some(s) => {
                s.1 += n;
                s.2 = format!("{}, {what}", s.2);
            }
            None => v.push((host, *n, what)),
        }
    }
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    v
}

/// "ads.g.site.net" -> "site.net", "x.site.co.uk" -> "site.co.uk": enough to know whose it is.
fn owner(host: &str) -> &str {
    let mut dots = host.rmatch_indices('.').map(|d| d.0);
    let (Some(end), Some(mid)) = (dots.next(), dots.next()) else { return host };
    let at = if end - mid > 4 { Some(mid) } else { dots.next() };
    if host.ends_with(|c: char| c.is_ascii_digit()) { host } else { at.map_or(host, |i| &host[i + 1..]) }
}

impl Ui {
    /// Something was blocked on tab `key`: tell, once for each page, if that is wanted.
    pub(crate) fn popup_for(&mut self, key: u32) {
        let wanted = self.model.tell && self.model.tab().key == key && !self.full() && !matches!(self.panel, Panel::Site | Panel::Blocked);
        let Some(p) = self.web.pages.get_mut(&key) else { return };
        if p.blocked == 0 {
            self.popup.take_if(|o| o.key == key);
        } else if wanted && !p.told {
            p.told = true;
            self.popup = Some(Popup { key, until: None });
        }
    }

    pub(crate) fn popup_tick(&mut self, now: u64) {
        let gone = self.popup.take_if(|p| now >= *p.until.get_or_insert(now + SHOWN_MS));
        self.dirty |= gone.is_some();
    }

    /// Where it goes: the lower right corner of the page it is about, while that is in front.
    pub(crate) fn popup_place(&self) -> Option<Rect> {
        let key = self.popup.as_ref()?.key;
        if key != self.model.tab().key || !self.model.tell || matches!(self.panel, Panel::Site | Panel::Blocked) || self.full() || self.front_page().is_none_or(|p| p.blocked == 0) {
            return None;
        }
        let page = self.web.places.iter().flatten().find(|p| p.0 == key)?.1;
        let (m, w, h) = (self.s(20), self.s(440), self.s(84));
        (page.w >= w + 2 * m && page.h >= h + 2 * m).then(|| rect(page.right() - m - w, page.bottom() - m - h, w, h))
    }

    /// (Not see-through: it is drawn again over itself as the page under it changes.)
    pub(crate) fn draw_popup(&self, c: &mut Canvas, r: Rect, k: &Colors) {
        let Some(p) = self.front_page() else { return };
        c.round(r, self.s(18), k.rule);
        c.round(r.inset(self.s(1).max(1)), self.s(17), if self.pressed(Act::Blocked(true)) { k.on } else { k.panel });
        c.icon(rect(r.x + self.s(14), r.y, self.s(44), r.h), Icon::Shield, self.s(32), k.accent);
        let t = rect(r.x + self.s(68), r.y, r.w - self.s(68) - self.s(44), 0);
        c.line(rect(t.x, r.y + self.s(12), t.w, self.s(32)), &format!("{} blocked on this page", p.blocked), self.s(21), true, k.text);
        let mut all: Vec<&str> = Vec::new();
        for s in servers(p) {
            let o = owner(s.0);
            if !all.contains(&o) {
                all.push(o);
            }
        }
        // As many names as there is room for.
        let mut names = String::new();
        for (i, s) in all.iter().enumerate() {
            let next = if i == 0 { s.to_string() } else { format!("{names}, {s}") };
            let rest = all.len() - i - 1;
            let full = if rest > 0 { format!("{next} and {rest} more") } else { next.clone() };
            if i > 0 && c.fonts.width(&full, self.s(18), false) > t.w {
                names = format!("{names} and {} more", all.len() - i);
                break;
            }
            names = next;
        }
        c.line(rect(t.x, r.y + self.s(44), t.w, self.s(28)), &names, self.s(18), false, k.dim);
        c.icon(rect(r.right() - self.s(42), r.y, self.s(32), r.h), Icon::Chevron, self.s(24), k.dim);
    }

    pub(crate) fn blocked_panel(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let url = self.model.tab().url().to_string();
        let mut y = self.head(c, a, "Blocked here", crate::model::host(&url), Some(Act::Blocked(false)), k);
        let tell = self.model.tell;
        y = self.rows(c, a, y, &[("Pop up what is blocked", Side::Switch(tell), Act::Set(Set::Tell))], k);
        let page = self.front_page();
        let total = page.map_or(0, |p| p.blocked);
        let list: Vec<(String, u32, String)> = page.map(servers).unwrap_or_default().into_iter().map(|(h, n, t)| (h.to_string(), n, t)).collect();
        let note = match total {
            0 if self.model.site(&url).level == 0 => String::from("Blocking is off for this site."),
            0 => String::from("Nothing was blocked on this page so far."),
            _ => format!("Where the {total} ads and trackers came from"),
        };
        for l in c.fonts.wrap(&note, self.s(19), false, a.w - self.s(12)) {
            c.text(a.x + self.s(4), y, &l, self.s(19), false, k.dim);
            y += self.s(27);
        }
        y += self.s(8);
        if list.is_empty() {
            return y;
        }
        let rh = self.s(78);
        c.round(rect(a.x, y, a.w, rh * list.len() as i32), self.s(17), k.card);
        for (i, (host, n, what)) in list.iter().enumerate() {
            let r = rect(a.x + self.s(18), y + i as i32 * rh, a.w - self.s(36), rh);
            if i > 0 {
                c.fill(rect(r.x, r.y, a.right() - r.x, 1), k.rule);
            }
            let n = n.to_string();
            let w = r.w - c.fonts.width(&n, self.s(22), true) - self.s(14);
            c.line(rect(r.x, r.y + self.s(10), w, self.s(32)), host, self.s(21), false, k.text);
            c.line(rect(r.x, r.y + self.s(41), w, self.s(28)), what, self.s(18), false, k.dim);
            c.right_text(r, &n, self.s(22), true, k.dim);
        }
        y += rh * list.len() as i32 + self.s(12);
        // (guard.c lists so many and no more.)
        let rest = total.saturating_sub(list.iter().map(|s| s.1).sum());
        if rest > 0 {
            c.text(a.x + self.s(4), y, &format!("and {rest} more"), self.s(19), false, k.dim);
            y += self.s(27);
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::Picture;

    fn draw(ui: &mut Ui) -> (Vec<u32>, Option<Rect>) {
        let mut px = alloc::vec![0; (ui.w * ui.h) as usize];
        let r = ui.draw(&mut px);
        ui.follow();
        (px, r)
    }

    fn start() -> (Ui, u32) {
        let mut ui = Ui::new("");
        ui.resize(1536, 890, 60, 230, 1000);
        let px: &'static [u32] = alloc::vec![0x123456u32; 1800 * 1200].leak();
        ui.web.pictures = [Some(Picture { px: px.as_ptr(), stride: 1800, lines: 1200 }); 2];
        ui.engine_says("ready");
        ui.model.go("https://news.example/");
        let k = ui.model.tab().key;
        draw(&mut ui);
        for m in [format!("url {k} https://news.example/"), format!("blocked {k} 0"), format!("paint 0 {k} 0 0 1536 754")] {
            ui.engine_says(&m);
        }
        (ui, k)
    }

    fn block(ui: &mut Ui, k: u32) {
        for m in ["stopped K 1 image ads.example", "stopped K 2 script ads.example", "stopped K 9 ping t.example", "blocked K 12"] {
            ui.engine_says(&m.replace('K', &k.to_string()));
        }
    }

    #[test]
    fn the_popup_comes_once_a_page_and_goes_by_itself() {
        let (mut ui, k) = start();
        ui.tick(0);
        assert!(ui.popup_place().is_none());
        block(&mut ui, k);
        let r = ui.popup_place().unwrap();
        ui.tick(1000);
        // A video under it: only that part is new, and the pop-up stays whole.
        let (whole, _) = draw(&mut ui);
        let mut px = whole.clone();
        ui.engine_says(&format!("paint 0 {k} 1300 600 100 100"));
        let part = ui.draw(&mut px).unwrap();
        assert!(part.w < 700 && part.and(r) == r);
        let middle = |p: &[u32]| p[((r.y + r.h / 2) * ui.w + r.right() - 60) as usize];
        assert_eq!(middle(&px), middle(&whole));
        ui.tick(5999);
        assert!(ui.popup_place().is_some());
        ui.tick(6000);
        assert!(ui.popup_place().is_none() && ui.dirty());
        ui.engine_says(&format!("blocked {k} 13"));
        assert!(ui.popup_place().is_none(), "told already");
        ui.engine_says(&format!("blocked {k} 0"));
        block(&mut ui, k);
        assert!(ui.popup_place().is_some(), "a new page");
        assert_eq!(ui.web.blocked, 25);
    }

    #[test]
    fn names_are_shortened_to_their_owner() {
        for (h, want) in [("ads.g.doubleclick.net", "doubleclick.net"), ("t.example", "t.example"), ("x.site.co.uk", "site.co.uk"), ("site.co.uk", "site.co.uk"), ("10.0.2.2", "10.0.2.2"), ("localhost", "localhost")] {
            assert_eq!(owner(h), want);
        }
    }

    #[test]
    fn a_tap_on_it_opens_the_list_and_the_switch_turns_it_off() {
        let (mut ui, k) = start();
        block(&mut ui, k);
        draw(&mut ui);
        let r = ui.popup_place().unwrap();
        ui.down(r.x + 50, r.y + 30, 0);
        ui.up(50);
        assert!(ui.panel == Panel::Blocked && ui.popup_place().is_none());
        let p = ui.front_page().unwrap();
        assert_eq!(servers(p), [("t.example", 9, String::from("9 reports")), ("ads.example", 3, String::from("1 picture, 2 scripts"))]);
        draw(&mut ui);
        ui.act(Act::Set(Set::Tell));
        assert!(ui.take_save().unwrap().contains("tell=0"));
        ui.act(Act::Blocked(false));
        assert_eq!(ui.panel, Panel::Site);
        ui.act(Act::Shield);
        ui.engine_says(&format!("blocked {k} 0"));
        block(&mut ui, k);
        assert!(ui.popup_place().is_none(), "turned off");
        assert_eq!(ui.front_page().unwrap().blocked, 12);
    }
}
