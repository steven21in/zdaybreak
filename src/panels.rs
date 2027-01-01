//! The panel on the right: Customise (how the browser looks and works) and This site
//! (the rules for the site in front).

use crate::canvas::{Canvas, Icon, Rect, mix, rect};
use crate::model::{self, ACCENTS, ENGINES, Layout, WALLS};
use crate::ui::{Act, Area, Colors, Panel, Set, Ui};
use alloc::format;
use alloc::string::ToString;

/// What a row shows on its right.
pub(crate) enum Side<'a> {
    Switch(bool),
    Text(&'a str),
    /// Text and an arrow: opens a page.
    More(&'a str),
}

impl Ui {
    pub(crate) fn draw_panel(&mut self, c: &mut Canvas, r: Rect, k: &Colors) {
        self.hits.push((r, Act::Nothing));
        self.areas.push((r, Area::Panel));
        let was = c.clip;
        c.clip = r.and(was);
        let m = self.s(24);
        let top = r.y + self.s(22) - self.panel_scroll;
        let a = rect(r.x + m, top, r.w - 2 * m, 0);
        let end = match self.panel {
            Panel::Site => self.site_panel(c, a, k),
            Panel::Blocked => self.blocked_panel(c, a, k),
            Panel::Marks(p) => self.marks_panel(c, a, p, k),
            Panel::EditMark(id) => self.edit_panel(c, a, id, k),
            Panel::MarkTools => self.tools_panel(c, a, k),
            Panel::History => self.past_panel(c, a, k),
            Panel::ClearHistory => self.clear_panel(c, a, k),
            Panel::Downloads => self.loads_panel(c, a, k),
            Panel::Keys => self.keys_panel(c, a, k),
            Panel::NewMaster => self.master_panel(c, a, k),
            Panel::Customise(1) => self.buttons_page(c, a, k),
            Panel::Customise(2) => self.start_page(c, a, k),
            Panel::Customise(3) => self.keys_page(c, a, k),
            _ => self.customise(c, a, k),
        };
        let limit = (end + self.s(20) - top + self.s(22) - r.h).max(0);
        if limit != self.limit[1] {
            self.limit[1] = limit;
            self.panel_scroll = self.panel_scroll.min(limit);
        }
        c.clip = was;
    }

    pub(crate) fn head(&mut self, c: &mut Canvas, a: Rect, title: &str, sub: &str, back: Option<Act>, k: &Colors) -> i32 {
        let mut x = a.x;
        if let Some(act) = back {
            let b = rect(a.x - self.s(12), a.y - self.s(8), self.s(52), self.s(52));
            c.icon(b, Icon::Back, self.s(30), k.accent);
            self.hit(c, b, act);
            x += self.s(44);
        }
        c.line(rect(x, a.y, a.right() - x, self.s(36)), title, self.s(29), true, k.text);
        c.line(rect(a.x, a.y + self.s(42), a.w, self.s(28)), sub, self.s(20), false, k.dim);
        a.y + self.s(86)
    }

    pub(crate) fn label(&mut self, c: &mut Canvas, a: Rect, y: i32, t: &str, k: &Colors) -> i32 {
        c.text(a.x + self.s(4), y, t, self.s(19), false, k.dim);
        y + self.s(32)
    }

    /// A card of rows. Returns the y below it.
    pub(crate) fn rows(&mut self, c: &mut Canvas, a: Rect, y: i32, rows: &[(&str, Side, Act)], k: &Colors) -> i32 {
        let rh = self.s(64);
        c.round(rect(a.x, y, a.w, rh * rows.len() as i32), self.s(17), k.card);
        for (i, (name, side, act)) in rows.iter().enumerate() {
            let row = rect(a.x, y + i as i32 * rh, a.w, rh);
            if *act != Act::Nothing && self.pressed(*act) {
                c.round(row, self.s(17), mix(k.card, k.dim, 50));
            }
            if i > 0 {
                c.fill(rect(row.x + self.s(18), row.y, row.w - self.s(18), 1), k.rule);
            }
            let inner = rect(row.x + self.s(18), row.y, row.w - self.s(36), rh);
            let used = match side {
                Side::Switch(on) => {
                    let s = rect(inner.right() - self.s(66), row.y + (rh - self.s(40)) / 2, self.s(66), self.s(40));
                    self.switch(c, s, *on, k);
                    s.w
                }
                Side::Text(t) => {
                    c.right_text(inner, t, self.s(21), false, k.dim);
                    c.fonts.width(t, self.s(21), false)
                }
                Side::More(t) => {
                    let arrow = rect(inner.right() - self.s(24), inner.y, self.s(30), rh);
                    c.icon(arrow, Icon::Chevron, self.s(26), k.dim);
                    c.right_text(rect(inner.x, inner.y, inner.w - self.s(28), rh), t, self.s(21), false, k.dim);
                    c.fonts.width(t, self.s(21), false) + self.s(28)
                }
            };
            c.line(rect(inner.x, row.y, inner.w - used - self.s(10), rh), name, self.s(22), false, k.text);
            self.hit(c, row, *act);
        }
        y + rh * rows.len() as i32 + self.s(18)
    }

    fn switch(&mut self, c: &mut Canvas, s: Rect, on: bool, k: &Colors) {
        c.round(s, s.h / 2, if on { k.accent } else { mix(k.card, k.dim, 120) });
        let d = s.h - self.s(6);
        let x = if on { s.right() - self.s(3) - d } else { s.x + self.s(3) };
        c.round(rect(x, s.y + self.s(3), d, d), d / 2, 0xFFFFFF);
    }

    /// Choices side by side.
    fn choices(&mut self, c: &mut Canvas, a: Rect, y: i32, names: &[&str], on: usize, act: impl Fn(u8) -> Act, k: &Colors) -> i32 {
        let h = self.s(54);
        c.round(rect(a.x, y, a.w, h), self.s(14), k.field);
        let w = a.w / names.len() as i32;
        for (i, n) in names.iter().enumerate() {
            let b = rect(a.x + i as i32 * w, y, w, h);
            if i == on {
                let sel = if self.is_dark() { 0x596072 } else { 0xFFFFFF };
                c.round(b.inset(self.s(4)), self.s(11), sel);
            }
            c.centred(b, n, self.s(21), i == on, k.text);
            self.hit(c, b, act(i as u8));
        }
        y + h + self.s(18)
    }

    fn customise(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let mut y = self.head(c, a, "Customise", "Changes show straight away", None, k);
        let g = self.s(12);
        let w = (a.w - 2 * g) / 3;
        for (i, (name, l)) in [("Tabs on top", Layout::Top), ("Tabs at side", Layout::Side), ("Bar at bottom", Layout::Bottom)].into_iter().enumerate() {
            let b = rect(a.x + i as i32 * (w + g), y, w, self.s(84));
            let on = self.model.layout == l;
            let t = self.s(3);
            c.ring(b, self.s(13), t, if on { k.accent } else { k.field }, k.field);
            let f = b.inset(t + self.s(4));
            let part = match l {
                Layout::Top => rect(f.x, f.y, f.w, self.s(15)),
                Layout::Side => rect(f.x, f.y, self.s(30), f.h),
                Layout::Bottom => rect(f.x, f.bottom() - self.s(15), f.w, self.s(15)),
            };
            c.round(part, self.s(6), if on { k.accent } else { k.dim });
            c.centred(rect(b.x, b.bottom() + self.s(4), b.w, self.s(30)), name, self.s(18), on, if on { k.text } else { k.dim });
            self.hit(c, rect(b.x, b.y, b.w, self.s(118)), Act::Set(Set::Layout(l)));
        }
        y += self.s(130);
        y = self.label(c, a, y, "Accent colour", k);
        let d = self.s(44);
        for (i, col) in ACCENTS.iter().enumerate() {
            let step = (a.w - d) / (ACCENTS.len() as i32 - 1);
            let b = rect(a.x + i as i32 * step, y, d, d);
            if self.model.accent as usize == i {
                c.round(b.inset(-self.s(5)), d, k.text);
                c.round(b.inset(-self.s(2)), d, k.panel);
            }
            c.round(b, d / 2, *col);
            self.hit(c, b.inset(-self.s(8)), Act::Set(Set::Accent(i as u8)));
        }
        y += d + self.s(18);
        y = self.label(c, a, y, "Look", k);
        y = self.choices(c, a, y, &["Light", "Dark", "Auto"], self.model.look as usize, |n| Act::Set(Set::Look(n)), k);
        let shown = format!("{} shown", self.model.buttons.count_ones());
        let engine = ENGINES[self.model.engine as usize].0;
        let (size, glass) = (if self.model.compact { "Compact" } else { "Touch" }, self.model.glass);
        y = self.rows(c, a, y, &[
            ("Size", Side::Text(size), Act::Set(Set::Compact)),
            ("Frosted glass", Side::Switch(glass), Act::Set(Set::Glass)),
            ("Search with", Side::Text(engine), Act::Set(Set::Engine)),
            ("Toolbar buttons", Side::More(&shown), Act::Page(1)),
            ("Start page", Side::More(WALLS[self.model.wall as usize].0), Act::Page(2)),
            ("Swipes and keys", Side::More(""), Act::Page(3)),
        ], k);
        self.skip_row(c, a, y, k)
    }

    /// The switch for YouTube's ads, and what to know before it is turned on.
    fn skip_row(&mut self, c: &mut Canvas, a: Rect, y: i32, k: &Colors) -> i32 {
        let on = self.model.skip_ads;
        let mut y = self.rows(c, a, y, &[("Skip YouTube's video ads", Side::Switch(on), Act::Set(Set::SkipAds))], k) - self.s(8);
        for l in c.fonts.wrap("Off unless you turn it on: YouTube's terms may not allow it.", self.s(19), false, a.w - self.s(12)) {
            c.text(a.x + self.s(4), y, &l, self.s(19), false, k.dim);
            y += self.s(27);
        }
        y + self.s(10)
    }

    fn buttons_page(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let y = self.head(c, a, "Toolbar buttons", "Choose what the toolbar shows", Some(Act::Page(0)), k);
        let on = |b: u8| Side::Switch(self.model.buttons >> b & 1 != 0);
        let rows = [
            ("Site protection", on(3), Act::Set(Set::Button(3))),
            ("Bookmark", on(0), Act::Set(Set::Button(0))),
            ("Bookmarks bar", Side::Switch(self.model.bar), Act::Set(Set::Bar)),
            ("Split view", on(1), Act::Set(Set::Button(1))),
            ("Reader", on(2), Act::Set(Set::Button(2))),
        ];
        self.rows(c, a, y, &rows, k)
    }

    fn start_page(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let mut y = self.head(c, a, "Start page", "What a new tab shows", Some(Act::Page(0)), k);
        y = self.label(c, a, y, "Wallpaper", k);
        let g = self.s(12);
        let w = (a.w - g) / 2;
        for (i, (name, from, to)) in WALLS.iter().enumerate() {
            let i = i as i32;
            let b = rect(a.x + i % 2 * (w + g), y + i / 2 * self.s(122), w, self.s(84));
            let on = self.model.wall as i32 == i;
            let t = self.s(3);
            c.round(b, self.s(13), if on { k.accent } else { k.rule });
            c.slope(b.inset(t + 1), *from, *to);
            c.centred(rect(b.x, b.bottom() + self.s(2), b.w, self.s(30)), name, self.s(18), on, if on { k.text } else { k.dim });
            self.hit(c, rect(b.x, b.y, b.w, self.s(118)), Act::Set(Set::Wall(i as u8)));
        }
        y += self.s(252);
        let (tiles, cards) = (self.model.tiles, self.model.cards);
        self.rows(c, a, y, &[("Bookmark tiles", Side::Switch(tiles), Act::Set(Set::Tiles)), ("Cards", Side::Switch(cards), Act::Set(Set::Cards))], k)
    }

    fn keys_page(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let mut y = self.head(c, a, "Swipes and keys", "For touch and for a keyboard", Some(Act::Page(0)), k);
        let swipe = self.model.swipe;
        y = self.rows(c, a, y, &[("Swipe to go back", Side::Switch(swipe), Act::Set(Set::Swipe)), ("Hold a tab", Side::Text("Pin it"), Act::Nothing), ("Hold a bookmark", Side::Text("Edit or move"), Act::Nothing)], k);
        y = self.label(c, a, y, "With a keyboard", k);
        let row = |n, t| (n, Side::Text(t), Act::Nothing);
        self.rows(c, a, y, &[row("New tab", "Ctrl T"), row("Close tab", "Ctrl W"), row("Address bar", "Ctrl L"), row("Bookmark", "Ctrl D"), row("All bookmarks", "Ctrl Shift O"), row("Bookmarks bar", "Ctrl Shift B"), row("History", "Ctrl H"), row("Downloads", "Ctrl J"), row("Find in page", "Ctrl F"), row("New private tab", "Ctrl Shift N"), row("Reopen closed tab", "Ctrl Shift T"), row("Side tabs", "Ctrl B")], k)
    }

    fn site_panel(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let url = self.model.tab().url().to_string();
        let s = self.model.site(&url);
        let sub = format!("{} · {}", model::host(&url), if url.starts_with("https://") { "Secure address" } else { "Not secure" });
        let mut y = self.head(c, a, "This site", &sub, None, k);
        y = self.label(c, a, y, "Block ads and trackers", k);
        y = self.choices(c, a, y, &["Off", "Standard", "Strict"], s.level as usize, |n| Act::Set(Set::Level(n)), k);
        let n = self.front_page().map_or(0, |p| p.blocked);
        let note = match s.level {
            0 => "Ads and trackers may load here.",
            1 => "",
            _ => "Strict also turns off JavaScript's fast mode, a common way in for attacks. Heavy pages get slower.",
        };
        for l in c.fonts.wrap(note, self.s(19), false, a.w - self.s(12)).into_iter().filter(|l| !l.is_empty()) {
            c.text(a.x + self.s(4), y, &l, self.s(19), false, k.dim);
            y += self.s(27);
        }
        y += if note.is_empty() { 0 } else { self.s(8) };
        if s.level > 0 {
            let (count, tell) = (format!("{n} blocked on this page"), self.model.tell);
            y = self.rows(c, a, y, &[(&count, Side::More(""), Act::Blocked(true)), ("Pop up what is blocked", Side::Switch(tell), Act::Set(Set::Tell))], k);
            if model::is_youtube(&url) {
                y = self.skip_row(c, a, y, k);
            }
        }
        y = self.rows(c, a, y, &[("Scripts", Side::Switch(s.scripts), Act::Set(Set::Scripts)), ("Secure pages only", Side::Switch(s.secure), Act::Set(Set::Secure))], k);
        // Text size with its own minus and plus.
        let zoom = format!("{}%", s.zoom);
        let at = y + self.s(64);
        y = self.rows(c, a, y, &[("Dark page", Side::Switch(s.dark), Act::Set(Set::Dark)), ("Text size", Side::Text(""), Act::Nothing)], k);
        let b = self.s(52);
        let row = rect(a.x, at, a.w - self.s(12), self.s(64));
        for (x, t, by) in [(row.right() - 2 * b - self.s(76), "−", -10), (row.right() - b, "+", 10)] {
            let r = rect(x, row.y + (row.h - self.s(44)) / 2, b, self.s(44));
            c.round(r, self.s(12), k.field);
            if by > 0 {
                c.icon(r, Icon::Plus, self.s(24), k.text);
            } else {
                c.round(rect(r.x + r.w / 2 - self.s(8), r.y + r.h / 2 - 1, self.s(16), self.s(2).max(2)), 1, k.text);
            }
            let _ = t;
            self.hit(c, rect(x, row.y, b, row.h), Act::Set(Set::Zoom(by)));
        }
        c.centred(rect(row.right() - b - self.s(76), row.y, self.s(76), row.h), &zoom, self.s(21), false, k.dim);
        let cam = ["Ask", "Allow", "Never"][s.camera as usize];
        y = self.rows(c, a, y, &[("Camera, microphone", Side::Text(cam), Act::Set(Set::Camera)), ("Clear on close", Side::Switch(s.forget), Act::Set(Set::Forget))], k);
        y
    }
}
