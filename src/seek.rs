//! Find in page: the box over the page's top right corner. The engine looks (Chromium shows
//! the places itself) and says how many there are and which one is in front.

use crate::canvas::{Canvas, Icon, Rect, rect};
use crate::ui::{Act, Colors, Ui, Writing};
use crate::web::is_web;
use alloc::format;
use alloc::string::{String, ToString};

#[derive(Default)]
pub(crate) struct Seek {
    /// The tab it is about.
    key: u32,
    pub text: String,
    /// What the engine was asked for last, and what it said.
    sent: String,
    pub count: i32,
    /// From 1 (0: none).
    pub at: i32,
}

impl Ui {
    /// Is it looking in tab `key` with these words?
    pub(crate) fn seek_words(&self) -> Option<String> {
        let s = self.seek.as_ref()?;
        Some(self.typing.as_ref().filter(|_| self.writing == Writing::Find).map_or(s.text.clone(), |t| t.to_string()))
    }

    pub(crate) fn seek_open(&mut self) {
        let t = self.model.tab();
        if t.url().is_empty() {
            return;
        }
        if self.seek.is_none() {
            self.seek = Some(Seek { key: t.key, ..Seek::default() });
        }
        self.write(Writing::Find);
    }

    pub(crate) fn seek_close(&mut self) {
        let Some(s) = self.seek.take() else { return };
        if self.writing == Writing::Find {
            self.typing = None;
        }
        if !s.sent.is_empty() && self.web.pages.contains_key(&s.key) {
            self.web.out.push(format!("unfind {}", s.key));
        }
        self.redraw();
    }

    /// The next place, or the one before.
    pub(crate) fn seek_step(&mut self, on: bool) {
        let Some(words) = self.seek_words().filter(|w| !w.is_empty()) else { return };
        let Some(s) = self.seek.as_mut() else { return };
        if is_web(self.model.tab().url()) {
            if s.sent == words {
                self.web.out.push(format!("find {} 1 {} {words}", s.key, on as u8));
            }
        } else if s.count > 0 {
            s.at = (s.at - 1 + if on { 1 } else { s.count - 1 }) % s.count + 1;
            self.seek_show = true;
        }
        self.dirty = true;
    }

    /// Tell the engine what is typed now; and it is over with another tab in front.
    pub(crate) fn seek_follow(&mut self) {
        let Some(key) = self.seek.as_ref().map(|s| s.key) else { return };
        if key != self.model.tab().key || self.model.tab().url().is_empty() {
            return self.seek_close();
        }
        let words = self.seek_words().unwrap_or_default();
        let live = self.web.pages.get(&key).is_some_and(|p| p.is_here());
        let Some(s) = self.seek.as_mut() else { return };
        if !live {
            // (A page that comes is asked anew.)
            if is_web(self.model.tab().url()) {
                (s.count, s.at) = (0, 0);
                s.sent.clear();
            }
        } else if s.sent != words {
            self.web.say_last(&format!("find {key} 0 1 "), words.clone());
            if words.is_empty() {
                self.web.out.pop();
                self.web.out.push(format!("unfind {key}"));
                (s.count, s.at) = (0, 0);
                self.dirty = true;
            }
            s.sent = words;
        }
    }

    /// "found K COUNT AT"
    pub(crate) fn seek_found(&mut self, key: u32, count: i32, at: i32) {
        if let Some(s) = self.seek.as_mut().filter(|s| s.key == key && !s.sent.is_empty()) {
            // (While it still counts it doesn't say which: -1.)
            s.count = count;
            s.at = if at < 0 { s.at.min(count) } else { at };
            self.redraw();
        }
    }

    pub(crate) fn seek_place(&self) -> Option<Rect> {
        self.seek.as_ref().filter(|_| !self.full())?;
        let page = self.page_at?;
        let m = self.s(14);
        let w = self.s(560).min(page.w - 2 * m);
        (w > self.s(260)).then(|| rect(page.right() - m - w, page.y + m, w, self.s(70)))
    }

    /// (Not see-through: it is drawn again over itself as the page under it changes.)
    pub(crate) fn draw_seek(&self, c: &mut Canvas, r: Rect, k: &Colors) {
        let Some(s) = &self.seek else { return };
        c.round(r, self.s(18), k.rule);
        c.round(r.inset(self.s(1).max(1)), self.s(17), k.panel);
        c.icon(rect(r.x + self.s(10), r.y, self.s(44), r.h), Icon::Find, self.s(28), k.dim);
        let b = self.seek_buttons(r);
        for (r, i, a) in b {
            if self.pressed(a) {
                c.round(r.inset(self.s(8)), self.s(12), k.on);
            }
            c.icon(r, i, self.s(27), if s.count > 0 || a == Act::Find(false) { k.text } else { k.dim });
        }
        let words = self.seek_words().unwrap_or_default();
        let n = if words.is_empty() { String::new() } else if s.count == 0 { "None".to_string() } else { format!("{} of {}", s.at.max(1), s.count) };
        let nw = c.fonts.width(&n, self.s(19), false) + self.s(12);
        c.right_text(rect(b[0].0.x - nw, r.y, nw - self.s(6), r.h), &n, self.s(19), false, k.dim);
        let t = rect(r.x + self.s(58), r.y, b[0].0.x - nw - r.x - self.s(62), r.h);
        if self.typing.is_some() && self.writing == Writing::Find {
            self.draw_typed(c, t, self.s(23), "Find in page", k);
        } else if words.is_empty() {
            c.line(t, "Find in page", self.s(23), false, k.dim);
        } else {
            c.line(t, &words, self.s(23), false, k.text);
        }
    }

    fn seek_buttons(&self, r: Rect) -> [(Rect, Icon, Act); 3] {
        let d = self.s(62);
        let at = |i: i32| rect(r.right() - self.s(4) - i * d, r.y, d, r.h);
        [(at(3), Icon::Up, Act::FindNext(false)), (at(2), Icon::Hide, Act::FindNext(true)), (at(1), Icon::Close, Act::Find(false))]
    }

    pub(crate) fn seek_hits(&mut self, c: &Canvas, r: Rect) {
        self.hit(c, r, Act::Write(Writing::Find));
        for (r, _, a) in self.seek_buttons(r) {
            self.hit(c, r, a);
        }
    }
}

/// Where `words` stand in `text`, big and small letters alike: byte ranges.
pub(crate) fn places(text: &str, words: &str) -> alloc::vec::Vec<(usize, usize)> {
    let (low, words) = (text.to_lowercase(), words.to_lowercase());
    if words.is_empty() || low.len() != text.len() {
        return alloc::vec::Vec::new();
    }
    low.match_indices(&words).map(|(i, w)| (i, i + w.len())).filter(|&(a, b)| text.is_char_boundary(a) && text.is_char_boundary(b)).collect()
}

#[cfg(test)]
mod tests {
    use crate::canvas::rect;
    use crate::model::SAMPLE;
    use crate::ui::{Act, Key, Ui};
    use crate::web::{Engine, Picture};
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;

    fn draw(ui: &mut Ui) -> Vec<String> {
        let mut px = alloc::vec![0; (ui.w * ui.h) as usize];
        while ui.dirty() {
            ui.draw(&mut px);
        }
        ui.follow();
        ui.take_messages()
    }

    #[test]
    fn it_looks_as_you_type_and_goes_on() {
        let mut ui = Ui::new("");
        ui.keyboard = true;
        ui.resize(1536, 890, 60, 230, 1000);
        let px: &'static [u32] = alloc::vec![0x123456u32; 1800 * 1200].leak();
        ui.web.pictures = [Some(Picture { px: px.as_ptr(), stride: 1800, lines: 1200 }); 2];
        ui.engine_says("ready");
        assert_eq!(ui.web.engine, Engine::Ready);
        ui.model.go("https://a.org/");
        let k = ui.model.tab().key;
        draw(&mut ui);
        ui.engine_says(&format!("paint 0 {k} 0 0 500 500"));
        ui.engine_says(&format!("state {k} 0 0 0"));
        draw(&mut ui);
        ui.key(Key::Ctrl('F'));
        "ab".chars().for_each(|c| ui.key(Key::Char(c)));
        assert_eq!(draw(&mut ui), [format!("find {k} 0 1 ab")]);
        ui.engine_says(&format!("found {k} 7 1"));
        ui.key(Key::Enter);
        ui.act(Act::FindNext(false));
        assert_eq!(draw(&mut ui), [format!("find {k} 1 1 ab"), format!("find {k} 1 0 ab")]);
        // New parts of the page go under the box.
        let r = ui.seek_place().unwrap();
        let mut all = alloc::vec![0; (ui.w * ui.h) as usize];
        ui.redraw();
        ui.draw(&mut all);
        let mid = ((r.y + 8) * ui.w + r.x + r.w / 2) as usize;
        let was = all[mid];
        ui.engine_says(&format!("paint 0 {k} 0 0 1536 700"));
        assert!(ui.draw(&mut all).is_some_and(|n| n.with(rect(r.x, r.y, 1, 1)) == n));
        assert_eq!(all[mid], was);
        // The page's keys work beside it, Escape ends it.
        ui.key(Key::Backspace);
        ui.key(Key::Backspace);
        assert_eq!(draw(&mut ui), [format!("unfind {k}")]);
        ui.key(Key::Escape);
        assert!(ui.seek.is_none());
        ui.key(Key::Ctrl('F'));
        ui.act(Act::NewTab);
        draw(&mut ui);
        assert!(ui.seek.is_none(), "it was about the other tab");
    }

    #[test]
    fn it_works_in_the_page_kept_inside() {
        let mut ui = Ui::new("");
        ui.keyboard = true;
        ui.resize(1536, 890, 60, 230, 1000);
        ui.model.go(SAMPLE);
        ui.key(Key::Ctrl('F'));
        "RIDGE".chars().for_each(|c| ui.key(Key::Char(c)));
        draw(&mut ui);
        let n = |ui: &Ui| ui.seek.as_ref().map(|s| (s.at, s.count)).unwrap();
        assert_eq!(n(&ui), (1, 3));
        ui.key(Key::Enter);
        ui.key(Key::Enter);
        draw(&mut ui);
        assert_eq!(n(&ui), (3, 3));
        assert!(ui.model.tab().scroll > 0);
        ui.key(Key::Enter);
        assert_eq!(n(&ui), (1, 3));
    }
}
