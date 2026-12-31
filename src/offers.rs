//! Word suggestions over the on-screen keys, and corrections (apps/words), in the text fields
//! of web pages. (For a real keyboard the desktop shows them: src/wordbar.rs.) Which fields those are the engine says: never one for a password, a name, an
//! address or a code.
//!
//! What stands in a page isn't known here, only what was typed on these keys since the field
//! got the caret. After a tap in the page or an arrow key that is nothing, until the next word.
//! Nothing typed in a page is written down.

use crate::canvas::{Canvas, Rect, rect};
use crate::ui::{Act, Colors, Key, Ui};
use crate::field::spot_line;
use alloc::format;
use alloc::string::String;
use words::learned::Learned;
use words::{CORRECT, Edit, Helper, LOOK, OFFERS};

impl Ui {
    /// The keys on the screen may help now: `set_words` should be up to date, and
    /// `lend_words` called once.
    pub fn may_help(&mut self) -> bool {
        !self.keyboard && self.prose_page().is_some()
    }

    pub fn has_words(&self) -> bool {
        self.words.dict.is_some()
    }

    pub fn lend_words(&mut self, list: &'static [u8]) {
        self.words = Helper::new(list);
        self.redraw();
    }

    /// What the person wants (Settings > Keyboard), and the words the desktop learned.
    pub fn set_words(&mut self, wants: u8, learned: &str) {
        self.wants = wants;
        self.words.learned = Learned::from_text(learned);
        self.redraw();
    }

    /// The keys may help here: what stands before the caret, if that is known.
    fn before(&mut self) -> Option<String> {
        let p = self.prose_page()?;
        let (said, kind) = (p.said.clone(), p.prose);
        self.words.wants = if kind == 2 { self.wants } else { self.wants & !CORRECT };
        said
    }

    /// How tall the row of suggestions is.
    pub(crate) fn offers_h(&mut self) -> i32 {
        let prose = self.may_help();
        self.words.wants = self.wants;
        if prose && self.words.on() { self.s(56) } else { 0 }
    }

    /// `c` goes into the page (None: Backspace), and into what we know of it.
    fn say(&mut self, c: Option<char>) {
        self.page_key(c.map_or(Key::Backspace, Key::Char));
        let Some(p) = self.prose_page() else { return };
        match (c, &mut p.said) {
            (Some(c), Some(t)) => {
                t.push(c);
                if t.len() > 4 * LOOK {
                    // (A cut word looks like a whole one: cut at a space.)
                    let from = t.char_indices().rev().nth(LOOK).map_or(0, |c| c.0);
                    let from = t[from..].find(' ').map_or(t.len(), |i| from + i);
                    t.drain(..from);
                }
            }
            // A new word begins, wherever this is. (It isn't a sentence's start.)
            (Some(' '), said) => *said = Some(String::from(". ")),
            (None, said) => {
                // Before the first letter we know there may be more, or nothing.
                if said.as_mut().is_some_and(|t| t.pop().is_none() || t == ".") {
                    *said = None;
                }
            }
            _ => {}
        }
        self.redraw();
    }

    /// A real keyboard's key. True: it went to a text field we know the words of.
    pub(crate) fn real_key(&mut self, key: Key) -> bool {
        if self.prose_page().is_none() || !matches!(key, Key::Char(' '..) | Key::Backspace | Key::Enter) {
            return false;
        }
        self.words.moved();
        match key {
            Key::Char(c) => self.say(Some(c)),
            Key::Backspace => self.say(None),
            _ => {
                self.page_key(key);
                self.said_enter();
            }
        }
        true
    }

    /// Where a real keyboard's letters go, for the desktop's suggestions (LzWords 4).
    pub fn spot(&mut self) -> String {
        let (keyboard, tall) = (self.keyboard, self.s(90));
        let Some(page) = self.typed_page() else { return String::new() };
        let Some(p) = self.prose_page().filter(|_| keyboard) else { return String::new() };
        let Some(said) = p.said.as_ref() else { return String::new() };
        let f = p.place;
        // One line: over it, as what a site offers comes below. Else beneath the field.
        let (at, over) = if f.w > 0 {
            let (top, end) = ((page.y + f.y).clamp(page.y, page.bottom()), (page.y + f.y + f.h).clamp(page.y, page.bottom()));
            ((page.x + f.x.clamp(0, page.w), top, end - top), f.h <= tall)
        } else {
            ((page.x + page.w / 3, page.bottom(), 0), true)
        };
        spot_line(at, over, true, said, None)
    }

    fn put(&mut self, e: &Edit) {
        (0..e.back).for_each(|_| self.say(None));
        e.text.chars().for_each(|c| self.say(Some(c)));
        // (What a page is told stays in the page.)
        self.words.lessons();
    }

    /// A key on the screen. True: it is done with.
    pub(crate) fn help(&mut self, c: Option<char>) -> bool {
        if self.prose_page().is_none() {
            return false;
        }
        let before = self.before();
        let e = before.and_then(|b| match c {
            Some(c) => self.words.typed(&b, None, c),
            None => self.words.back(&b),
        });
        match e {
            Some(e) => self.put(&e),
            None => {
                self.say(c);
                self.words.lessons();
            }
        }
        true
    }

    /// Enter goes to the page as it is: what was typed is sent, or a new line begins.
    pub(crate) fn said_enter(&mut self) {
        self.words.moved();
        if let Some(p) = self.prose_page() {
            p.said = Some(String::new());
            self.redraw();
        }
    }

    pub(crate) fn pick_offer(&mut self, k: usize) {
        if let Some(b) = self.before()
            && let Some(e) = self.words.pick(&b, k)
        {
            self.put(&e);
        }
    }

    pub(crate) fn draw_offers(&mut self, c: &mut Canvas, r: Rect, k: &Colors) {
        c.fill(r, k.strip);
        self.hits.push((r, Act::Nothing));
        let Some(b) = self.before() else { return };
        let offers = self.words.look(&b, None).to_vec();
        let fixed = offers.iter().any(|o| o.fix);
        let w = r.w / OFFERS as i32;
        for (n, o) in offers.iter().enumerate() {
            let b = rect(r.x + n as i32 * w, r.y, w, r.h);
            let act = Act::Offer(n);
            if n > 0 {
                c.fill(rect(b.x, b.y + self.s(16), self.s(2).max(1), b.h - self.s(24)), k.rule);
            }
            let down = self.pressed(act);
            if down || o.fix {
                c.round(rect(b.x + self.s(8), b.y + self.s(6), b.w - self.s(16), b.h - self.s(8)), self.s(10), if down { k.accent } else { k.on });
            }
            let t = if o.keep && fixed { format!("\u{201c}{}\u{201d}", o.text) } else { o.text.clone() };
            c.centred(b.inset(self.s(14)), &t, self.s(23), o.fix, if down { 0xFFFFFF } else { k.text });
            self.hits.push((b, act));
        }
    }
}
