//! Saved passwords: the offer to save one, the list under a page's field that fills them in,
//! the box that unlocks them, and the panel with all of them. The kernel keeps them
//! (src/vault.rs, which says what `call` does); here is only what is on screen.

use crate::bookmarks::Over;
use crate::canvas::{Canvas, Icon, Rect, mix, rect};
use crate::panels::Side;
use crate::ui::{Act, Colors, Panel, Set, Ui, Writing};
use crate::web::Note;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// LzVault(op, buffer, how much of it says something).
pub type Call = fn(u64, &mut [u8], usize) -> u64;

const EXISTS: u64 = 1;
const OPEN: u64 = 2;
const SURE: u64 = 4;
const HAS_PIN: u64 = 8;
const HAS_FACE: u64 = 16;
const WORKING: u64 = 32;
const CAN: u64 = 64;
const LOOKING: u64 = 128;

/// How long the bar asks if a password should be saved.
const ASK_MS: u64 = 120_000;
/// A shown password hides again.
const SHOW_MS: u64 = 30_000;
/// Between the separate parts of a message to the engine.
const PART: char = '\u{2028}';

/// Overwrite a text that nobody needs any more.
pub(crate) fn erase(t: &mut String) {
    for b in core::mem::take(t).into_bytes().iter_mut() {
        // SAFETY: a plain write to memory borrowed for it, which the compiler can't leave out.
        unsafe { core::ptr::write_volatile(b, 0) };
    }
}

/// What someone signed in with, until it is saved or not.
pub(crate) struct Login {
    site: String,
    user: String,
    password: String,
    /// The one saved for this name is another.
    again: bool,
}

impl Drop for Login {
    fn drop(&mut self) {
        erase(&mut self.password);
    }
}

/// A saved one, without its password.
#[derive(Clone, PartialEq, Debug)]
struct Saved {
    id: u32,
    site: String,
    user: String,
}

/// The field with the caret in a page.
#[derive(Clone, PartialEq, Debug)]
struct At {
    page: u32,
    kind: u8,
    /// In the page.
    place: Rect,
    site: String,
}

/// What the passwords are unlocked for.
enum Then {
    /// The panel.
    See,
    /// Fill one in; None: show which there are.
    Fill(At, Option<Saved>),
    Save(Login),
}

#[derive(Default)]
pub(crate) struct Keys {
    call: Option<Call>,
    state: u64,
    asked: u64,
    then: Option<Then>,
    at: Option<At>,
    /// Those for that field, and all of them for the panel.
    here: Vec<Saved>,
    all: Vec<Saved>,
    /// The boxes of the unlock box and of a new master password.
    master: String,
    again: String,
    pin: String,
    old: String,
    said: &'static str,
    /// The master password instead of the PIN.
    long_way: bool,
    /// "Forgot it?"
    forgot: bool,
    pub search: String,
    /// The row that is open, its password while it shows, and if it is to be removed.
    row: u32,
    shown: Option<(String, Option<u64>)>,
    drop: bool,
    note: &'static str,
    /// The master password was given to be changed since its page was opened.
    changing: bool,
}

impl Keys {
    fn ask(&self, op: u64, text: &str) -> u64 {
        // (Never empty: the kernel doesn't take the address of nothing.)
        let mut b = text.as_bytes().to_vec();
        b.push(0);
        let r = self.call.map_or(0, |c| c(op, &mut b, text.len()));
        // SAFETY: as in `erase`.
        b.iter_mut().for_each(|v| unsafe { core::ptr::write_volatile(v, 0) });
        r
    }

    fn answer(&self, op: u64, text: &str) -> String {
        let mut b = alloc::vec![0; 256 << 10];
        b[..text.len()].copy_from_slice(text.as_bytes());
        let n = self.call.map_or(0, |c| c(op, &mut b, text.len())) as usize;
        let t = String::from_utf8_lossy(&b[..n.min(b.len())]).into_owned();
        // SAFETY: as in `erase`.
        b[..n.max(text.len()).min(256 << 10)].iter_mut().for_each(|v| unsafe { core::ptr::write_volatile(v, 0) });
        t
    }

    fn look(&mut self) -> u64 {
        self.state = self.ask(0, "");
        self.state
    }

    fn list(&self, op: u64, site: &str) -> Vec<Saved> {
        let line = |l: &str| {
            let (first, rest) = l.split_once('\t')?;
            let (id, site) = first.split_once(' ')?;
            Some(Saved { id: id.parse().ok()?, site: site.to_string(), user: rest.rsplit_once('\t')?.0.to_string() })
        };
        self.answer(op, site).lines().filter_map(line).collect()
    }

    /// What was typed is gone.
    fn wipe(&mut self) {
        for t in [&mut self.master, &mut self.again, &mut self.pin, &mut self.old] {
            erase(t);
        }
    }

    fn hide(&mut self) {
        if let Some((mut t, _)) = self.shown.take() {
            erase(&mut t);
        }
    }
}

/// "https://mail.example" -> "mail.example", as it is shown.
fn short(site: &str) -> &str {
    let h = site.split_once("://").map_or(site, |s| s.1);
    h.strip_prefix("www.").unwrap_or(h)
}

fn named(user: &str) -> &str {
    if user.is_empty() { "No name" } else { user }
}

impl Writing {
    /// Shown as dots, never copied.
    pub(crate) fn is_secret(self) -> bool {
        matches!(self, Writing::Master | Writing::Again | Writing::Pin | Writing::Old)
    }
}

impl Ui {
    /// The kernel's side.
    pub fn set_vault(&mut self, call: Call) {
        self.keys.call = Some(call);
        self.lock_with_window();
    }

    fn lock_with_window(&self) {
        self.keys.ask(13, if self.model.lock_keys { "1" } else { "0" });
    }

    /// One of the secret boxes lost the caret. (Tapped by mistake and left empty: it stays.)
    pub(crate) fn keys_typed(&mut self, t: &str) {
        let to = match self.writing {
            Writing::Master => &mut self.keys.master,
            Writing::Again => &mut self.keys.again,
            Writing::Pin => &mut self.keys.pin,
            _ => &mut self.keys.old,
        };
        if !t.is_empty() {
            erase(to);
            *to = t.to_string();
        }
    }

    /// Time passes: what the kernel was asked to do is done, or a shown password hides again.
    /// True: something is awaited.
    pub(crate) fn keys_tick(&mut self, now: u64) -> bool {
        if self.over != Over::Unlock && self.keys.then.is_some() {
            // Put away: as if it was never asked.
            self.keys.then = None;
            self.keys.ask(4, "");
            self.keys.wipe();
        }
        if self.keys.shown.as_mut().is_some_and(|s| now >= *s.1.get_or_insert(now + SHOW_MS)) {
            self.keys.hide();
            self.dirty = true;
        }
        // (A shown password goes at once when the screen is locked.)
        let waits = self.keys.then.is_some() || self.keys.state & WORKING != 0 || self.keys.shown.is_some();
        if !(waits || self.panel == Panel::Keys || self.keys.at.is_some()) || now < self.keys.asked + if waits { 60 } else { 900 } {
            return waits;
        }
        self.keys.asked = now;
        let was = self.keys.state;
        let s = self.keys.look();
        if s == was {
            return waits;
        }
        self.dirty = true;
        if s & SURE == 0 {
            self.keys.hide();
            self.keys.all.clear();
        } else if self.panel == Panel::Keys && self.keys.all.is_empty() {
            self.keys_list();
        }
        if s & WORKING == 0 {
            if s & SURE != 0 {
                self.unlocked();
            } else if was & !s & (WORKING | LOOKING) != 0 || s >> 8 != was >> 8 {
                self.not_unlocked(s >> 8);
            }
        }
        waits
    }

    // ---- Unlocking -----------------------------------------------------------------------------

    fn unlock(&mut self, then: Then) {
        let s = self.keys.look();
        if s & CAN == 0 {
            return;
        }
        // (Saving one only needs them open: nothing is shown.)
        if s & SURE != 0 || s & OPEN != 0 && matches!(then, Then::Save(_)) {
            self.keys.then = Some(then);
            return self.unlocked();
        }
        self.stop_typing();
        self.keys.wipe();
        (self.keys.said, self.keys.long_way, self.keys.forgot) = ("", false, false);
        self.keys.then = Some(then);
        self.over = Over::Unlock;
        (self.over_scroll, self.over_h) = (0, 0);
        self.dirty = true;
        let face = s & OPEN != 0 && s & HAS_FACE != 0;
        if face && s & LOOKING == 0 {
            self.keys.ask(3, "");
            self.keys.look();
        }
        // (With Face ID the keys on the screen only come when they are wanted.)
        if !face || self.keyboard {
            self.write(self.first_box());
        }
    }

    /// What is typed first: the PIN once they are open, if there is one.
    fn first_box(&self) -> Writing {
        if self.keys.state & OPEN != 0 && self.keys.state & HAS_PIN != 0 && !self.keys.long_way { Writing::Pin } else { Writing::Master }
    }

    /// The box's main button, or Enter.
    pub(crate) fn unlock_go(&mut self) {
        let w = self.writing;
        let typing = self.typing.is_some();
        self.stop_typing();
        if self.panel == Panel::NewMaster && self.over != Over::Unlock {
            return self.change_master(typing.then_some(w));
        }
        if self.over != Over::Unlock || self.keys.forgot || self.keys.state & WORKING != 0 {
            return;
        }
        // (Enter came twice, as from a key let go late: an empty box waits for its text.)
        let empty = match w {
            Writing::Master => self.keys.master.is_empty(),
            Writing::Again => self.keys.again.is_empty(),
            Writing::Pin => self.keys.pin.is_empty(),
            _ => false,
        };
        if typing && empty {
            return self.write(w);
        }
        self.keys.said = "";
        let new = self.keys.state & EXISTS == 0;
        if new {
            if typing && w == Writing::Master && !self.keys.master.is_empty() && self.keys.again.is_empty() {
                return self.write(Writing::Again);
            }
            if let Some(why) = self.wrong_new() {
                self.keys.said = why;
                return self.write(Writing::Master);
            }
        }
        if self.first_box() == Writing::Pin {
            if self.keys.pin.is_empty() {
                return self.write(Writing::Pin);
            }
            let ok = self.keys.ask(5, &self.keys.pin) == 1;
            self.keys.wipe();
            let s = self.keys.look();
            return if ok { self.unlocked() } else { self.not_unlocked(s >> 8) };
        }
        if self.keys.master.is_empty() {
            return self.write(Writing::Master);
        }
        self.keys.ask(4, "");
        self.keys.ask(if new { 1 } else { 2 }, &self.keys.master);
        self.keys.wipe();
        // (Even if it is done already: then the next look sees a change.)
        self.keys.state |= WORKING;
        self.keys.asked = 0;
    }

    fn wrong_new(&mut self) -> Option<&'static str> {
        let k = &mut self.keys;
        let why = if k.master.chars().count() < 8 {
            "Use at least 8 letters, numbers or signs."
        } else if k.master != k.again {
            "The two weren't the same. Type it twice again."
        } else {
            return None;
        };
        erase(&mut k.master);
        erase(&mut k.again);
        Some(why)
    }

    fn not_unlocked(&mut self, why: u64) {
        self.dirty = true;
        self.keys.said = match why {
            2 => "That isn't the master password.",
            3 => "Wrong PIN.",
            4 => "Face ID didn't recognise you.",
            5 => "Face ID didn't see you.",
            6 => "Too many wrong PINs. Type the master password.",
            7 => "That didn't work. Try again.",
            8 => "Use at least 8 letters, numbers or signs.",
            _ => return,
        };
        if self.typing.is_none() && self.over == Over::Unlock {
            self.write(self.first_box());
        }
    }

    fn unlocked(&mut self) {
        let Some(then) = self.keys.then.take() else { return };
        self.keys.ask(4, "");
        self.keys.wipe();
        self.stop_typing();
        if self.over == Over::Unlock {
            self.over = Over::None;
        }
        self.dirty = true;
        if self.panel == Panel::Keys && self.keys.state & SURE != 0 {
            self.keys_list();
        }
        match then {
            Then::See => {}
            Then::Save(l) => self.save_login(l),
            Then::Fill(at, one) => {
                let here = self.keys.list(7, &at.site);
                match one.or_else(|| here.first().filter(|_| here.len() == 1).cloned()) {
                    Some(s) => self.fill(&at, &s),
                    None if here.is_empty() => self.tell_once("No password is saved for this site."),
                    None => {
                        self.keys.here = here;
                        self.keys.at = Some(at);
                    }
                }
            }
        }
    }

    pub(crate) fn unlock_other(&mut self, face: bool) {
        self.keys.said = "";
        if face {
            self.stop_typing();
            self.keys.ask(3, "");
            self.keys.look();
        } else {
            self.keys.long_way = true;
            self.write(Writing::Master);
        }
    }

    pub(crate) fn forgot(&mut self) {
        self.stop_typing();
        self.keys.forgot = true;
        (self.over_scroll, self.over_h) = (0, 0);
    }

    /// All of them go, and the master password: the only way on for who forgot it.
    pub(crate) fn start_again(&mut self) {
        self.keys.ask(15, "");
        self.keys.hide();
        self.keys.all.clear();
        self.keys.here.clear();
        self.keys.look();
        self.over = Over::None;
        self.keys.then = None;
    }

    pub(crate) fn unlock_box(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let s = self.keys.state;
        let red = if self.is_dark() { 0xFF7B72 } else { 0xC62828 };
        let (g, h, half) = (self.s(12), self.s(56), (a.w - self.s(12)) / 2);
        let mut y = a.y;
        let title = if self.keys.forgot {
            "Start again?"
        } else if s & EXISTS == 0 {
            "Choose a master password"
        } else {
            match &self.keys.then {
                Some(Then::Fill(_, Some(_))) => "Is it you?",
                Some(Then::Save(_)) => "Unlock to save it",
                _ => "Unlock your passwords",
            }
        };
        c.icon(rect(a.x, y, self.s(40), self.s(40)), Icon::Key, self.s(32), k.accent);
        c.line(rect(a.x + self.s(52), y, a.w - self.s(52), self.s(40)), title, self.s(27), true, k.text);
        y += self.s(54);
        if self.keys.forgot {
            y = self.say_small(c, a, y, "Without the master password nobody can open your saved passwords, not even you. You can remove them all and choose a new one.", k.dim) + g;
            self.wide_button(c, rect(a.x, y, half, h), "Remove them all", Act::StartAgain, 0, k);
            self.wide_button(c, rect(a.x + half + g, y, half, h), "Keep them", Act::CloseOver, 2, k);
            return y + h;
        }
        let working = s & WORKING != 0;
        let pin = self.first_box() == Writing::Pin;
        let text = if s & EXISTS == 0 {
            "It encrypts the passwords Daybreak saves. You type it once after each start of the Surface; after that Face ID or your PIN is enough. Nobody can bring it back if you forget it."
        } else if s & OPEN == 0 {
            "The master password, once after each start of the Surface."
        } else {
            ""
        };
        y = self.say_small(c, a, y, text, k.dim) + if text.is_empty() { 0 } else { g };
        if working {
            let what = if s & EXISTS == 0 { "Making it safe..." } else { "Checking..." };
            c.line(rect(a.x + self.s(4), y, a.w, h), what, self.s(22), false, k.accent);
            return y + h;
        }
        if s & LOOKING != 0 {
            c.icon(rect(a.x, y, self.s(40), self.s(40)), Icon::Eye, self.s(30), k.accent);
            c.line(rect(a.x + self.s(52), y, a.w - self.s(52), self.s(40)), "Looking for you...", self.s(22), false, k.accent);
            y += self.s(54);
        }
        let dots = |t: &str| "•".repeat(t.chars().count());
        let (master, again, digits) = (dots(&self.keys.master), dots(&self.keys.again), dots(&self.keys.pin));
        y = if pin { self.text_box(c, a, y, Writing::Pin, &digits, "Your PIN", k) } else { self.text_box(c, a, y, Writing::Master, &master, "Master password", k) };
        if s & EXISTS == 0 {
            y = self.text_box(c, a, y, Writing::Again, &again, "The same again", k);
        }
        if !self.keys.said.is_empty() {
            y = self.say_small(c, a, y - self.s(6), self.keys.said, red) + self.s(8);
        }
        self.wide_button(c, rect(a.x, y, half, h), "Cancel", Act::CloseOver, 1, k);
        self.wide_button(c, rect(a.x + half + g, y, half, h), if s & EXISTS == 0 { "Save it" } else { "Unlock" }, Act::UnlockGo, 2, k);
        y += h;
        // The other ways.
        let mut others: Vec<(&str, Act)> = Vec::new();
        if s & OPEN != 0 && s & HAS_FACE != 0 && s & LOOKING == 0 {
            others.push(("Try Face ID again", Act::UnlockOther(true)));
        }
        if pin {
            others.push(("Master password", Act::UnlockOther(false)));
        } else if s & EXISTS != 0 {
            others.push(("Forgot it?", Act::Forgot));
        }
        let w = a.w / others.len().max(1) as i32;
        for (i, (t, act)) in others.iter().enumerate() {
            let r = rect(a.x + i as i32 * w, y + self.s(6), w, self.s(48));
            c.centred(r, t, self.s(20), false, k.accent);
            self.hit(c, r, *act);
        }
        y + if others.is_empty() { 0 } else { self.s(54) }
    }

    // ---- In pages --------------------------------------------------------------------------------

    /// "login K KIND X Y W H SITE": the field with the caret.
    pub(crate) fn login_field(&mut self, page: u32, text: &str) {
        let w: Vec<&str> = text.splitn(6, ' ').collect();
        let [kind, x, y, wide, high, site] = w[..] else { return };
        let n = |t: &str| t.parse::<i32>().unwrap_or(0);
        let kind = n(kind).clamp(0, 3) as u8;
        if kind == 0 || kind == 3 {
            if self.keys.at.take_if(|a| a.page == page).is_some() {
                self.keys.here.clear();
                self.dirty = true;
            }
            return;
        }
        let at = At { page, kind, place: rect(n(x), n(y), n(wide), n(high)), site: site.to_string() };
        let new = self.keys.at.as_ref().is_none_or(|o| (o.page, o.kind, &o.site) != (page, kind, &at.site));
        if new {
            let s = self.keys.look();
            self.keys.here = if s & (CAN | OPEN) == CAN | OPEN { self.keys.list(7, site) } else { Vec::new() };
        }
        self.dirty |= new || self.keys.at.as_ref() != Some(&at);
        self.keys.at = Some(at);
    }

    /// The person types it: no list.
    pub(crate) fn login_typed(&mut self) {
        if let Some(a) = self.keys.at.as_mut().filter(|a| a.kind != 9) {
            // (Until another field has the caret.)
            a.kind = 9;
            self.dirty = true;
        }
    }

    /// The rows of the list: the saved ones, or that they are locked.
    fn login_rows(&self) -> usize {
        let s = self.keys.state;
        if s & (CAN | EXISTS) != CAN | EXISTS {
            return 0;
        }
        if s & OPEN == 0 { 1 } else { self.keys.here.len().min(5) }
    }

    pub(crate) fn login_place(&self) -> Option<Rect> {
        let a = self.keys.at.as_ref().filter(|a| a.kind != 9 && a.place.w > 0)?;
        let rows = self.login_rows() as i32;
        if rows == 0 || self.full() || self.over != Over::None || self.typing.is_some() {
            return None;
        }
        let page = self.web.places.iter().flatten().find(|p| p.0 == a.page)?.1;
        let f = rect(page.x + a.place.x, page.y + a.place.y, a.place.w, a.place.h);
        if f.and(page).h <= 0 {
            return None;
        }
        let sure = self.keys.state & SURE != 0;
        let h = rows * self.s(58) + if sure { self.s(8) } else { self.s(54) };
        let w = f.w.clamp(self.s(360), self.s(520)).min(page.w);
        let g = self.s(6);
        let y = if f.bottom() + g + h <= page.bottom() || f.y - g - h < page.y { f.bottom() + g } else { f.y - g - h };
        Some(rect(f.x.min(page.right() - w).max(page.x), y, w, h)).filter(|r| r.y + self.s(58) <= page.bottom())
    }

    fn login_parts(&self, r: Rect) -> impl Iterator<Item = (usize, Rect)> + use<> {
        let (rh, top) = (self.s(58), r.y + self.s(4));
        (0..self.login_rows()).map(move |i| (i, rect(r.x, top + i as i32 * rh, r.w, rh)))
    }

    /// (Not see-through: it is drawn again over itself as the page under it changes.)
    pub(crate) fn draw_logins(&self, c: &mut Canvas, r: Rect, k: &Colors) {
        c.round(r, self.s(18), k.rule);
        c.round(r.inset(self.s(1).max(1)), self.s(17), k.panel);
        let locked = self.keys.state & OPEN == 0;
        for (i, b) in self.login_parts(r) {
            let act = if locked { Act::FillIn(0) } else { Act::FillIn(self.keys.here[i].id) };
            if self.pressed(act) {
                c.round(b.inset(self.s(4)), self.s(13), k.on);
            }
            c.icon(rect(b.x + self.s(8), b.y, self.s(44), b.h), Icon::Key, self.s(26), k.dim);
            let name = if locked { "Use a saved password" } else { named(&self.keys.here[i].user) };
            c.line(rect(b.x + self.s(58), b.y, b.w - self.s(116), b.h), name, self.s(22), false, k.text);
            if !locked {
                c.right_text(rect(b.x, b.y, b.w - self.s(16), b.h), "Fill", self.s(19), false, k.dim);
            }
        }
        let s = self.keys.state;
        if s & SURE == 0 {
            let y = r.bottom() - self.s(48);
            c.fill(rect(r.x, y - self.s(2), r.w, 1), k.rule);
            let what = match (locked, s & HAS_FACE != 0, s & HAS_PIN != 0) {
                (true, ..) | (_, false, false) => "Master password first",
                (_, true, true) => "Face ID or your PIN first",
                (_, true, _) => "Face ID first",
                _ => "Your PIN first",
            };
            c.icon(rect(r.x + self.s(8), y, self.s(44), self.s(42)), Icon::Lock, self.s(22), k.dim);
            c.line(rect(r.x + self.s(58), y, r.w - self.s(70), self.s(42)), what, self.s(18), false, k.dim);
        }
    }

    pub(crate) fn login_hits(&mut self, c: &Canvas, r: Rect) {
        self.hit(c, r, Act::Nothing);
        let locked = self.keys.state & OPEN == 0;
        for (i, b) in self.login_parts(r) {
            let id = if locked { 0 } else { self.keys.here[i].id };
            self.hit(c, b, Act::FillIn(id));
        }
    }

    /// The person picked one of the list (0: it is locked).
    pub(crate) fn fill_in(&mut self, id: u32) {
        let Some(at) = self.keys.at.clone() else { return };
        let one = self.keys.here.iter().find(|s| s.id == id).cloned();
        self.unlock(Then::Fill(at, one));
    }

    fn fill(&mut self, at: &At, s: &Saved) {
        let mut p = self.keys.answer(8, &s.id.to_string());
        if !p.is_empty() {
            self.web.out.push(format!("fill {} {} {}{PART}{p}", at.page, at.site, s.user));
            erase(&mut p);
            if let Some(p) = self.web.pages.get_mut(&at.page) {
                p.typed = true;
            }
        }
        self.login_typed();
    }

    /// "signed K SITE NAME(PART)PASSWORD": someone signed in, and it worked.
    pub(crate) fn signed_in(&mut self, page: u32, text: &str) {
        let Some((site, rest)) = text.split_once(' ') else { return };
        let Some((user, password)) = rest.split_once(PART) else { return };
        let mut l = Login { site: site.to_string(), user: user.trim().to_string(), password: password.to_string(), again: false };
        let s = self.keys.look();
        let no = !self.model.offer_keys || s & CAN == 0 || self.model.never_keys.contains(&l.site) || self.web.secret(page) || self.model.site(site).forget;
        if no || l.password.is_empty() || l.user.contains('\t') {
            return;
        }
        let known = format!("{}\t{}\t{}", l.site, l.user, l.password);
        let now = self.keys.ask(16, &known);
        erase(&mut { known });
        if now == 1 {
            return;
        }
        l.again = now == 2;
        self.web.notes.retain(|n| !matches!(n, Note::Keep { .. }));
        self.web.notes.push(Note::Keep { login: l, until: None });
        self.dirty = true;
    }

    /// Answers the bar: 0 not now, 1 never for this site, 2 save it.
    pub(crate) fn keep_login(&mut self, how: u8) {
        let Some(i) = self.web.notes.iter().position(|n| matches!(n, Note::Keep { .. })) else { return };
        let Note::Keep { login, .. } = self.web.notes.remove(i) else { return };
        match how {
            1 => {
                self.model.never_keys.push(login.site.clone());
                self.changed();
            }
            2 => self.unlock(Then::Save(login)),
            _ => {}
        }
    }

    fn save_login(&mut self, l: Login) {
        let mut t = format!("{}\t{}\t{}\t{}", l.site, l.user, self.now, l.password);
        let ok = self.keys.ask(10, &t) == 1;
        erase(&mut t);
        self.tell_once(if ok { "The password is saved." } else { "The password couldn't be saved." });
        if self.panel == Panel::Keys {
            self.keys_list();
        }
    }

    fn tell_once(&mut self, text: &'static str) {
        self.web.notes.retain(|n| !matches!(n, Note::Say { .. }));
        self.web.notes.push(Note::Say { text, until: None });
        self.dirty = true;
    }

    pub(crate) fn draw_keep(&mut self, c: &mut Canvas, r: Rect, k: &Colors) {
        let Some(Note::Keep { login, .. }) = self.web.notes.iter().find(|n| matches!(n, Note::Keep { .. })) else { return };
        let what = if login.again { "Save the new password" } else { "Save the password" };
        let text = if login.user.is_empty() { format!("{what} for {}?", short(&login.site)) } else { format!("{what} for {}?", login.user) };
        let (bw, bh, g) = (self.s(150), self.s(54), self.s(12));
        let mut end = r.right() - g;
        for (name, how, kind) in [("Save", 2, 2), ("Not now", 0, 1), ("Never here", 1, 1)] {
            end -= bw;
            self.wide_button(c, rect(end, r.y + (r.h - bh) / 2, bw, bh), name, Act::KeepLogin(how), kind, k);
            end -= g;
        }
        c.icon(rect(r.x + self.s(12), r.y, self.s(44), r.h), Icon::Key, self.s(30), k.accent);
        let t = rect(r.x + self.s(66), r.y, end - r.x - self.s(72), 0);
        c.line(rect(t.x, r.y + self.s(11), t.w, self.s(32)), &text, self.s(22), true, k.text);
        c.line(rect(t.x, r.y + self.s(43), t.w, self.s(26)), "Kept encrypted on this Surface only.", self.s(18), false, k.dim);
    }

    // ---- The panel --------------------------------------------------------------------------------

    pub(crate) fn show_keys(&mut self) {
        self.show_panel(Panel::Keys);
        (self.keys.row, self.keys.note, self.keys.drop) = (0, "", false);
        self.keys.look();
        self.keys.all.clear();
        if self.keys.state & SURE != 0 {
            self.keys_list();
        } else if self.keys.state & EXISTS != 0 {
            self.unlock(Then::See);
        }
    }

    pub(crate) fn see_keys(&mut self) {
        self.unlock(Then::See);
    }

    fn keys_list(&mut self) {
        self.keys.look();
        self.keys.all = self.keys.list(6, "");
        self.keys.all.sort_by_key(|s| (short(&s.site).to_lowercase(), s.user.to_lowercase()));
        self.dirty = true;
    }

    pub(crate) fn key_row(&mut self, id: u32) {
        self.keys.row = if self.keys.row == id { 0 } else { id };
        (self.keys.drop, self.keys.note) = (false, "");
        self.keys.hide();
    }

    fn row_key(&self) -> Option<Saved> {
        self.keys.all.iter().find(|s| s.id == self.keys.row).cloned()
    }

    pub(crate) fn show_key(&mut self) {
        if self.keys.shown.is_some() {
            return self.keys.hide();
        }
        let p = self.keys.answer(8, &self.keys.row.to_string());
        self.keys.shown = (!p.is_empty()).then_some((p, None));
    }

    pub(crate) fn copy_key(&mut self, name: bool) {
        let Some(s) = self.row_key() else { return };
        self.keys.note = if name {
            self.copied = Some(s.user);
            "The name is copied."
        } else if self.keys.ask(9, &s.id.to_string()) == 1 {
            "The password is copied, for one minute."
        } else {
            "It couldn't be copied."
        };
    }

    pub(crate) fn drop_key(&mut self) {
        if !core::mem::replace(&mut self.keys.drop, true) {
            return;
        }
        self.keys.ask(11, &self.keys.row.to_string());
        self.key_row(0);
        self.keys_list();
    }

    pub(crate) fn go_to_key(&mut self) {
        if let Some(s) = self.row_key() {
            self.visit(format!("{}/", s.site));
            self.changed();
        }
    }

    pub(crate) fn lock_keys(&mut self) {
        self.keys.ask(12, "");
        self.keys.hide();
        self.keys.all.clear();
        self.keys.here.clear();
        self.keys.look();
    }

    pub(crate) fn set_keys(&mut self, s: Set) {
        match s {
            Set::OfferKeys => self.model.offer_keys ^= true,
            Set::LockKeys => {
                self.model.lock_keys ^= true;
                self.lock_with_window();
            }
            _ => self.model.never_keys.clear(),
        }
    }

    pub(crate) fn new_master(&mut self) {
        self.keys.wipe();
        (self.keys.said, self.keys.changing) = ("", false);
        self.show_panel(Panel::NewMaster);
        self.write(Writing::Old);
    }

    fn change_master(&mut self, w: Option<Writing>) {
        if self.keys.state & WORKING != 0 {
            return;
        }
        match w {
            Some(Writing::Old) if self.keys.old.is_empty() => return self.write(Writing::Old),
            Some(Writing::Master) if self.keys.master.is_empty() => return self.write(Writing::Master),
            Some(Writing::Again) if self.keys.again.is_empty() => return self.write(Writing::Again),
            Some(Writing::Old) => return self.write(Writing::Master),
            Some(Writing::Master) if self.keys.again.is_empty() => return self.write(Writing::Again),
            _ => {}
        }
        if let Some(why) = self.wrong_new() {
            self.keys.said = why;
            return self.write(Writing::Master);
        }
        let mut both = format!("{}\n{}", self.keys.old, self.keys.master);
        self.keys.said = "";
        let on = self.keys.ask(14, &both) == 1;
        erase(&mut both);
        self.keys.wipe();
        self.keys.changing = on;
        if on {
            self.keys.state |= WORKING;
            self.keys.asked = 0;
            self.keys.note = "";
        } else {
            self.show_keys();
        }
    }

    pub(crate) fn master_panel(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let mut y = self.head(c, a, "Master password", "Another one from now on", Some(Act::Keys), k);
        let s = self.keys.state;
        if s & WORKING != 0 {
            return self.say_small(c, a, y, "Changing it...", k.accent);
        }
        let dots = |t: &str| "•".repeat(t.chars().count());
        let (old, new, again) = (dots(&self.keys.old), dots(&self.keys.master), dots(&self.keys.again));
        y = self.text_box(c, a, y, Writing::Old, &old, "The one it has now", k);
        y = self.text_box(c, a, y, Writing::Master, &new, "The new one", k);
        y = self.text_box(c, a, y, Writing::Again, &again, "The new one again", k);
        let red = if self.is_dark() { 0xFF7B72 } else { 0xC62828 };
        let (said, ink) = match (self.keys.said, s >> 8) {
            ("", _) if !self.keys.changing => ("", red),
            ("", 1) => ("The master password is changed.", k.accent),
            ("", 2) => ("The first one isn't the master password.", red),
            ("", 7) => ("That didn't work. Try again.", red),
            (t, _) => (t, red),
        };
        y = self.say_small(c, a, y, said, ink) + if said.is_empty() { 0 } else { self.s(10) };
        self.wide_button(c, rect(a.x, y, a.w, self.s(56)), "Change it", Act::UnlockGo, 2, k);
        y + self.s(74)
    }

    pub(crate) fn keys_panel(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let s = self.keys.state;
        let sure = s & SURE != 0;
        let n = self.keys.all.len();
        let sub = match (s & EXISTS != 0, sure) {
            (false, _) => "None yet".to_string(),
            (_, false) => "Locked".to_string(),
            _ => format!("{n} saved on this Surface"),
        };
        let mut y = self.head(c, a, "Passwords", &sub, None, k);
        if s & CAN == 0 {
            return self.say_small(c, a, y, "Passwords can't be saved here: a guest is signed in, or this computer can't make safe keys.", k.dim);
        }
        let h = self.s(56);
        if s & EXISTS == 0 {
            y = self.say_small(c, a, y, "Daybreak can save the passwords you sign in with and fill them in next time. They are encrypted with a master password that only you know.", k.dim) + self.s(12);
            self.wide_button(c, rect(a.x, y, a.w, h), "Choose a master password", Act::SeeKeys, 2, k);
            y += h + self.s(18);
        } else if !sure {
            self.wide_button(c, rect(a.x, y, a.w, h), "Unlock", Act::SeeKeys, 2, k);
            y += h + self.s(18);
        } else {
            y = self.keys_rows(c, a, y, k);
        }
        let (offer, lock, never) = (self.model.offer_keys, self.model.lock_keys, self.model.never_keys.len());
        let never = format!("{never}, clear");
        let mut rows = alloc::vec![("Offer to save", Side::Switch(offer), Act::Set(Set::OfferKeys)), ("Lock when Daybreak closes", Side::Switch(lock), Act::Set(Set::LockKeys))];
        if !self.model.never_keys.is_empty() {
            rows.push(("Sites never to save", Side::Text(&never), Act::Set(Set::NeverKeys)));
        }
        if sure {
            rows.push(("Change master password", Side::More(""), Act::NewMaster));
        }
        if s & OPEN != 0 {
            rows.push(("Lock now", Side::Text(""), Act::LockKeys));
        }
        y = self.rows(c, a, y, &rows, k);
        self.say_small(c, a, y, if lock { "Once Daybreak was closed, they need the master password again." } else { "They need the master password once after each start of the Surface, then Face ID or your PIN." }, k.dim)
    }

    fn keys_rows(&mut self, c: &mut Canvas, a: Rect, mut y: i32, k: &Colors) -> i32 {
        let words = self.typing.as_ref().filter(|_| self.writing == Writing::SearchKeys).map_or(self.keys.search.clone(), |t| t.to_string());
        if self.keys.all.is_empty() {
            return self.say_small(c, a, y, "Sign in on a page, and Daybreak offers to save the password.", k.dim) + self.s(18);
        }
        y = self.text_box(c, a, y - self.s(6), Writing::SearchKeys, &words, "Search passwords", k);
        let find = words.to_lowercase();
        let list: Vec<Saved> = self.keys.all.iter().filter(|s| find.split_whitespace().all(|w| format!("{} {}", s.site, s.user).to_lowercase().contains(w))).cloned().collect();
        if list.is_empty() {
            return self.say_small(c, a, y, "None has these words.", k.dim) + self.s(18);
        }
        let rh = self.s(74);
        for s in list {
            let open = s.id == self.keys.row;
            let r = rect(a.x, y, a.w, if open { rh + self.s(if self.keys.note.is_empty() { 182 } else { 214 }) } else { rh });
            y = r.bottom() + self.s(8);
            if r.and(c.clip).h <= 0 {
                continue;
            }
            let act = Act::KeyRow(s.id);
            c.round(r, self.s(17), if self.pressed(act) { mix(k.card, k.dim, 50) } else { k.card });
            let top = rect(r.x, r.y, r.w, rh);
            self.site_icon(c, rect(r.x + self.s(10), r.y, self.s(44), rh), &format!("{}/", s.site), short(&s.site));
            let t = rect(r.x + self.s(62), r.y, r.w - self.s(110), 0);
            c.line(rect(t.x, r.y + self.s(10), t.w, self.s(32)), short(&s.site), self.s(22), open, k.text);
            c.line(rect(t.x, r.y + self.s(40), t.w, self.s(24)), named(&s.user), self.s(18), false, k.dim);
            c.icon(rect(r.right() - self.s(48), r.y, self.s(44), rh), if open { Icon::Up } else { Icon::Hide }, self.s(22), k.dim);
            self.hit(c, top, act);
            if !open {
                continue;
            }
            let (d, lh) = (self.s(56), self.s(56));
            let mut ly = r.y + rh;
            let secret = self.keys.shown.as_ref().map_or("••••••••••••".to_string(), |p| p.0.clone());
            for (text, name) in [(named(&s.user), true), (&secret, false)] {
                c.fill(rect(r.x + self.s(18), ly, r.w - self.s(36), 1), k.rule);
                let copy = rect(r.right() - d - self.s(4), ly, d, lh);
                self.small_button(c, copy, Icon::Copy, Act::CopyKey(name), k);
                let mut end = copy.x;
                if !name {
                    end -= d;
                    self.small_button(c, rect(end, ly, d, lh), Icon::Eye, Act::ShowKey, k);
                }
                c.line(rect(r.x + self.s(18), ly, end - r.x - self.s(22), lh), text, self.s(21), false, k.text);
                ly += lh;
            }
            if !self.keys.note.is_empty() {
                c.line(rect(r.x + self.s(18), ly, r.w - self.s(36), self.s(32)), self.keys.note, self.s(18), false, k.accent);
                ly += self.s(32);
            }
            let half = (r.w - self.s(48)) / 2;
            self.wide_button(c, rect(r.x + self.s(18), ly + self.s(4), half, self.s(52)), "Open the site", Act::GoToKey, 1, k);
            self.wide_button(c, rect(r.right() - self.s(18) - half, ly + self.s(4), half, self.s(52)), if self.keys.drop { "Tap to remove" } else { "Remove" }, Act::DropKey, 0, k);
        }
        y + self.s(10)
    }

    /// The box of the unlock questions: in the middle.
    pub(crate) fn unlock_at(&self, room: Rect, w: i32, h: i32) -> Rect {
        rect(room.x + (room.w - w) / 2, room.y + ((room.h - h) / 3).max(0), w, h)
    }

    pub(crate) fn keep_until(until: &mut Option<u64>, now: u64) -> bool {
        now < *until.get_or_insert(now + ASK_MS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Key;
    use std::sync::Mutex;

    /// A keeper as src/vault.rs is one, without its secrets and its waiting. One test at a time.
    #[derive(Default)]
    struct Fake {
        master: String,
        list: Vec<(u32, String, String, String)>,
        open: bool,
        sure: bool,
        said: u64,
        face: bool,
        looking: bool,
        copied: String,
        with_window: String,
    }
    static FAKE: Mutex<Option<Fake>> = Mutex::new(None);
    static ONE: Mutex<()> = Mutex::new(());

    fn fake(op: u64, b: &mut [u8], len: usize) -> u64 {
        let mut f = FAKE.lock().unwrap();
        let f = f.as_mut().unwrap();
        let t = String::from_utf8(b[..len].to_vec()).unwrap();
        let mut give = |t: &str| {
            b[..t.len()].copy_from_slice(t.as_bytes());
            t.len() as u64
        };
        let id = t.parse::<u32>().unwrap_or(0);
        match op {
            0 => {
                let mut s = CAN | HAS_PIN | f.said << 8;
                for (on, bit) in [(!f.master.is_empty(), EXISTS), (f.open, OPEN), (f.sure, SURE), (f.face, HAS_FACE), (f.looking, LOOKING)] {
                    s |= if on { bit } else { 0 };
                }
                return s;
            }
            1 => (f.master, f.open, f.sure, f.said) = (t, true, true, 1),
            2 => {
                let ok = f.master == t;
                (f.open, f.sure, f.said) = (ok, ok, if ok { 1 } else { 2 });
            }
            3 => f.looking = true,
            4 => f.looking = false,
            5 => {
                f.sure = t == "1234";
                f.said = if f.sure { 1 } else { 3 };
                return f.sure as u64;
            }
            6 | 7 if f.open && (op == 7 || f.sure) => {
                let all: Vec<String> = f.list.iter().filter(|l| op == 6 || l.1 == t).map(|l| format!("{} {}\t{}\t9\n", l.0, l.1, l.2)).collect();
                return give(&all.concat());
            }
            8 if f.sure => return f.list.iter().find(|l| l.0 == id).map_or(0, |l| give(&l.3)),
            9 if f.sure => f.copied = f.list.iter().find(|l| l.0 == id).unwrap().3.clone(),
            10 if f.open => {
                let w: Vec<&str> = t.splitn(4, '\t').collect();
                f.list.retain(|l| (&l.1[..], &l.2[..]) != (w[0], w[1]));
                f.list.push((f.list.len() as u32 + 1, w[0].into(), w[1].into(), w[3].into()));
            }
            11 if f.sure => f.list.retain(|l| l.0 != id),
            12 => (f.open, f.sure) = (false, false),
            13 => f.with_window = t,
            15 => *f = Fake::default(),
            16 if f.open => {
                let w: Vec<&str> = t.splitn(3, '\t').collect();
                return f.list.iter().find(|l| (&l.1[..], &l.2[..]) == (w[0], w[1])).map_or(0, |l| if l.3 == w[2] { 1 } else { 2 });
            }
            _ => return 0,
        }
        1
    }

    fn start(f: Fake) -> (Ui, u32, std::sync::MutexGuard<'static, ()>) {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        *FAKE.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
        let mut ui = Ui::new("");
        ui.resize(1536, 890, 60, 230, 1000);
        ui.keyboard = true;
        ui.set_vault(fake);
        ui.engine_says("ready");
        ui.model.go("https://mail.example/");
        draw(&mut ui);
        ui.follow();
        ui.take_messages();
        let k = ui.model.tab().key;
        (ui, k, one)
    }

    fn known() -> Fake {
        let one = |id, user: &str, p: &str| (id, "https://mail.example".to_string(), user.to_string(), p.to_string());
        Fake { master: "long enough".into(), list: alloc::vec![one(1, "ada", "first secret"), one(2, "bo", "second")], ..Default::default() }
    }

    fn draw(ui: &mut Ui) {
        ui.redraw();
        ui.draw(&mut alloc::vec![0; 1536 * 890]);
    }

    fn typed(ui: &mut Ui, t: &str) {
        t.chars().for_each(|c| ui.key(Key::Char(c)));
        ui.key(Key::Enter);
    }

    fn with<R>(f: impl FnOnce(&mut Fake) -> R) -> R {
        f(FAKE.lock().unwrap().as_mut().unwrap())
    }

    #[test]
    fn the_first_password_makes_the_vault_and_is_asked_once() {
        let (mut ui, k, _one) = start(Fake::default());
        let m = format!("signed {k} https://mail.example ada{PART}first secret");
        ui.engine_says(&m);
        draw(&mut ui);
        assert!(matches!(ui.web.notes[..], [Note::Keep { .. }]));
        ui.act(Act::KeepLogin(2));
        assert!(ui.over == Over::Unlock && ui.writing == Writing::Master);
        draw(&mut ui);
        typed(&mut ui, "short");
        assert_eq!(ui.writing, Writing::Again);
        typed(&mut ui, "short");
        assert!(ui.keys.said.contains("at least 8") && ui.keys.master.is_empty());
        typed(&mut ui, "long enough");
        typed(&mut ui, "long enouhg");
        assert!(ui.keys.said.contains("weren't the same"));
        assert!(with(|f| f.master.is_empty()));
        typed(&mut ui, "long enough");
        typed(&mut ui, "long enough");
        ui.tick(1000);
        assert!(ui.over == Over::None && ui.typing.is_none() && ui.keys.master.is_empty());
        assert_eq!(with(|f| (f.master.clone(), f.list.clone())), ("long enough".into(), alloc::vec![(1, "https://mail.example".into(), "ada".into(), "first secret".into())]));
        // The same again asks nothing, another password does and is saved at once.
        ui.web.notes.clear();
        ui.engine_says(&m);
        assert!(ui.web.notes.is_empty());
        ui.engine_says(&m.replace("first", "other"));
        assert!(matches!(&ui.web.notes[..], [Note::Keep { login, .. }] if login.again));
        with(|f| f.sure = false);
        ui.act(Act::KeepLogin(2));
        assert!(ui.over == Over::None && with(|f| f.list[0].3 == "other secret"));
    }

    #[test]
    fn never_here_private_and_off_ask_nothing() {
        let (mut ui, k, _one) = start(known());
        let m = format!("signed {k} https://mail.example ada{PART}x");
        ui.engine_says(&m);
        ui.act(Act::KeepLogin(1));
        ui.engine_says(&m);
        assert!(ui.web.notes.is_empty() && ui.over == Over::None);
        assert!(ui.model.save().contains("never-keys=https://mail.example\n"));
        ui.act(Act::Set(Set::NeverKeys));
        ui.act(Act::Set(Set::OfferKeys));
        ui.engine_says(&m);
        assert!(ui.web.notes.is_empty());
        ui.act(Act::Set(Set::OfferKeys));
        ui.act(Act::NewPrivate);
        ui.model.go("https://mail.example/");
        draw(&mut ui);
        ui.follow();
        let p = ui.model.tab().key;
        ui.engine_says(&format!("signed {p} https://mail.example ada{PART}x"));
        assert!(ui.web.notes.is_empty());
        ui.act(Act::Set(Set::LockKeys));
        assert_eq!(with(|f| f.with_window.clone()), "1");
    }

    #[test]
    fn filled_in_only_after_it_is_you() {
        let (mut ui, k, _one) = start(known());
        ui.engine_says(&format!("login {k} 1 100 200 400 50 https://mail.example"));
        assert_eq!((ui.login_rows(), ui.keys.here.len()), (1, 0), "locked: only that there may be some");
        draw(&mut ui);
        assert!(ui.login_place().is_some());
        ui.act(Act::FillIn(0));
        assert_eq!(ui.writing, Writing::Master);
        typed(&mut ui, "wrong one");
        ui.tick(1000);
        assert_eq!(ui.keys.said, "That isn't the master password.");
        typed(&mut ui, "long enough");
        ui.tick(2000);
        // Two for this site: which one?
        assert!(ui.over == Over::None && ui.login_rows() == 2);
        assert!(!ui.take_messages().iter().any(|m| m.starts_with("fill")));
        ui.act(Act::FillIn(2));
        assert!(ui.take_messages().contains(&format!("fill {k} https://mail.example bo{PART}second")));
        assert!(ui.login_place().is_none());
        // Later: the PIN. (Face ID looks at the same time.)
        with(|f| (f.sure, f.face) = (false, true));
        ui.engine_says(&format!("login {k} 0 0 0 0 0 -"));
        ui.engine_says(&format!("login {k} 2 100 200 400 50 https://mail.example"));
        ui.act(Act::FillIn(1));
        assert!(ui.writing == Writing::Pin && with(|f| f.looking));
        typed(&mut ui, "9999");
        assert_eq!(ui.keys.said, "Wrong PIN.");
        assert!(ui.take_messages().iter().all(|m| !m.starts_with("fill")));
        with(|f| (f.sure, f.said) = (true, 1)); // (the face)
        ui.tick(3000);
        assert!(ui.take_messages().contains(&format!("fill {k} https://mail.example ada{PART}first secret")));
        assert!(!with(|f| f.looking));
    }

    #[test]
    fn enter_twice_changes_nothing() {
        // A first master password: the second box waits for its text.
        let (mut ui, _, one) = start(Fake::default());
        ui.act(Act::Keys);
        ui.act(Act::SeeKeys);
        typed(&mut ui, "long enough");
        ui.key(Key::Enter);
        assert!(ui.writing == Writing::Again && ui.keys.said.is_empty() && !ui.keys.master.is_empty());
        typed(&mut ui, "long enough");
        // While it works: the box stays, and nothing goes to the page.
        ui.take_messages();
        ui.key(Key::Enter);
        ui.key(Key::Char('x'));
        assert!(ui.over == Over::Unlock && ui.typing.is_none() && ui.take_messages().is_empty());
        ui.tick(1000);
        assert!(ui.over == Over::None && with(|f| f.open));
        // Another one.
        ui.act(Act::NewMaster);
        for w in [Writing::Old, Writing::Master, Writing::Again] {
            assert_eq!(ui.writing, w);
            ui.key(Key::Enter);
            assert_eq!(ui.writing, w);
            typed(&mut ui, "long enough");
        }
        drop(one);
        // Opening them.
        let (mut ui, _, _one) = start(known());
        ui.act(Act::Keys);
        typed(&mut ui, "long enough");
        ui.key(Key::Enter);
        assert!(ui.over == Over::Unlock);
        ui.key(Key::Escape);
        assert!(ui.over == Over::None);
        // What was wrong stays said.
        with(|f| (f.open, f.sure) = (false, false));
        ui.act(Act::SeeKeys);
        typed(&mut ui, "wrong one");
        ui.tick(5000);
        ui.key(Key::Enter);
        assert_eq!(ui.keys.said, "That isn't the master password.");
    }

    #[test]
    fn put_away_and_typing_it_oneself() {
        let (mut ui, k, _one) = start(known());
        with(|f| (f.open, f.face) = (true, true));
        ui.engine_says(&format!("login {k} 2 100 200 400 50 https://mail.example"));
        ui.act(Act::FillIn(1));
        ui.key(Key::Char('1'));
        ui.act(Act::CloseOver);
        ui.tick(1000);
        assert!(ui.keys.then.is_none() && ui.keys.pin.is_empty() && !with(|f| f.looking));
        with(|f| f.sure = true);
        ui.tick(2000);
        assert!(!ui.take_messages().iter().any(|m| m.starts_with("fill")));
        assert!(ui.login_place().is_some());
        ui.engine_says(&format!("field {k} 1"));
        ui.key(Key::Char('x'));
        assert!(ui.login_place().is_none());
        // A field for a new password gets no list.
        ui.engine_says(&format!("login {k} 3 100 200 400 50 https://mail.example"));
        assert!(ui.keys.at.is_none());
    }

    #[test]
    fn the_panel() {
        let (mut ui, _, _one) = start(known());
        ui.act(Act::Keys);
        assert!(ui.over == Over::Unlock);
        typed(&mut ui, "long enough");
        ui.tick(1000);
        assert_eq!(ui.keys.all.len(), 2);
        ui.act(Act::KeyRow(1));
        draw(&mut ui);
        ui.act(Act::ShowKey);
        draw(&mut ui);
        assert_eq!(ui.keys.shown.as_ref().unwrap().0, "first secret");
        ui.tick(2000);
        ui.tick(2000 + SHOW_MS);
        assert!(ui.keys.shown.is_none());
        ui.act(Act::CopyKey(false));
        assert!(ui.take_copied().is_none() && with(|f| f.copied == "first secret"));
        // What is typed as a password can't be copied.
        ui.act(Act::NewMaster);
        "long enough".chars().for_each(|c| ui.key(Key::Char(c)));
        ui.key(Key::Edit(0x14, 1));
        ui.key(Key::Edit(0x18, 1));
        assert!(ui.take_copied().is_none());
        draw(&mut ui);
        ui.act(Act::Keys);
        ui.act(Act::KeyRow(1));
        ui.act(Act::DropKey);
        assert_eq!(with(|f| f.list.len()), 2, "once isn't enough");
        ui.act(Act::DropKey);
        assert_eq!(with(|f| f.list.len()), 1);
        // Not sure any more: nothing is left on screen.
        with(|f| f.sure = false);
        ui.tick(90_000);
        assert!(ui.keys.all.is_empty());
        ui.act(Act::SeeKeys);
        ui.act(Act::UnlockOther(false));
        ui.act(Act::Forgot);
        draw(&mut ui);
        ui.act(Act::StartAgain);
        assert!(with(|f| f.master.is_empty()) && ui.over == Over::None);
    }
}
