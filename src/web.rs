//! Web pages: what the browser tells the engine program (apps/engine/engine.c, where the
//! messages are listed) and what it hears back.
//!
//! The browser says what it wants rather than step by step: after each picture `follow`
//! compares the pages on screen with what the engine was told, and sends the
//! difference. A tab costs memory only from when it was first in front.

use crate::canvas::{Canvas, Icon, Rect, rect};
use crate::model::{SAMPLE, Site, host};
use crate::ui::{Act, Colors, Key, Ui};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    /// Not started yet, or just asked for.
    Starting,
    Ready,
    /// Its files aren't on this computer.
    Missing,
    /// It ended by itself.
    Stopped,
}

/// A picture the engine draws a page in (its memory is shared with the engine).
#[derive(Clone, Copy)]
pub struct Picture {
    pub px: *const u32,
    pub stride: i32,
    pub lines: i32,
}

/// An open page in the engine.
#[derive(Default)]
pub(crate) struct Page {
    /// The address the engine is at, or was sent to.
    url: String,
    pub title: String,
    pub loading: bool,
    pub back: bool,
    pub forward: bool,
    /// Why it didn't load (Chromium's number).
    pub error: Option<i32>,
    pub crashed: bool,
    /// Ads and trackers blocked on it.
    pub blocked: u32,
    /// What they were: server, kind of request, how many.
    pub(crate) stopped: Vec<(String, String, u32)>,
    /// The pop-up about them was shown.
    pub(crate) told: bool,
    /// An address it was to go to that isn't encrypted: the person decides.
    insecure: Option<String>,
    pinned: bool,
    zoom: u16,
    /// A text field has the caret.
    field: bool,
    /// It was typed in since it came: what it holds may be nowhere else.
    pub(crate) typed: bool,
    /// Words may be suggested there (1), and slips corrected (2).
    pub(crate) prose: u8,
    /// Where that field is in the page (no width: not known).
    pub(crate) place: Rect,
    /// What stands before the caret in it, as far as it was typed since.
    /// None: the caret is somewhere we don't know.
    pub(crate) said: Option<String>,
    /// Its article shows alone.
    pub(crate) reading: bool,
    /// Of a private tab.
    secret: bool,
    /// Its tab was closed; it only waits for a file that is being saved.
    last: bool,
    /// Its video wants the whole screen.
    full: bool,
    /// Its picture holds something of this page.
    painted: bool,
    /// What the engine was told: picture, width, height, DPI.
    shown: Option<(usize, i32, i32, i32)>,
}

impl Page {
    /// Did the page arrive? (Until then nothing may be said about how safe it is.)
    pub fn is_here(&self) -> bool {
        self.painted && !self.loading && !self.crashed && self.error.is_none() && self.insecure.is_none()
    }
}

/// A question from a page, or a file being saved, in the bar under the page.
pub(crate) enum Note {
    Ask { n: u32, key: u32, kind: u8, text: String },
    /// (In `Ui::loads`.)
    /// `until`: when it goes by itself, once the file is there.
    Saving { id: u32, until: Option<u64> },
    /// A password to save (keys.rs).
    Keep { login: crate::keys::Login, until: Option<u64> },
    /// Something to know, for a while.
    Say { text: &'static str, until: Option<u64> },
}

pub struct Web {
    pub engine: Engine,
    pub pictures: [Option<Picture>; 2],
    pub(crate) pages: BTreeMap<u32, Page>,
    pub(crate) out: Vec<String>,
    /// The web pages drawn last: tab key and place, by picture.
    pub(crate) places: [Option<(u32, Rect)>; 2],
    /// New parts of the pictures (picture, part), not drawn yet.
    pub(crate) fresh: Vec<(usize, Rect)>,
    pub(crate) notes: Vec<Note>,
    /// The page that keys go to, and the one fingers are on.
    pub(crate) focus: Option<u32>,
    pub(crate) on: Option<(u32, Rect)>,
    /// Those fingers, and where each is.
    pub(crate) fingers: Vec<(u8, i32, i32)>,
    /// The press is the mouse's; and the page the mouse is over.
    mouse: bool,
    over: Option<u32>,
    /// Files saved (and their number in the list): to be moved to Downloads.
    pub(crate) keep: Vec<(u32, String)>,
    start: bool,
    /// Ads and trackers blocked since the browser was opened.
    pub(crate) blocked: u32,
    /// The rules the engine was told, by site (their zoom left out).
    /// True: only for the private tabs' store.
    told: BTreeMap<String, (Site, bool)>,
    /// The engine was told to skip YouTube's ads (it doesn't until then).
    skips: bool,
    /// The engine has a store for private tabs.
    private: bool,
    /// Pages the engine closed to save memory: title, and how far they were scrolled.
    naps: BTreeMap<u32, (String, i32)>,
    /// The page in front is to load again, by its new rules.
    again: bool,
}

impl Default for Web {
    fn default() -> Self {
        Web { engine: Engine::Starting, pictures: [None; 2], pages: BTreeMap::new(), out: Vec::new(), places: [None; 2], fresh: Vec::new(), notes: Vec::new(), focus: None, on: None, fingers: Vec::new(), mouse: false, over: None, keep: Vec::new(), start: true, blocked: 0, told: BTreeMap::new(), skips: false, private: false, naps: BTreeMap::new(), again: false }
    }
}

pub fn is_web(url: &str) -> bool {
    !url.is_empty() && url != SAMPLE
}

/// How long the bar says that a file was saved.
const NOTE_MS: u64 = 10_000;
const CTRL: u32 = 4;
const SHIFT: u32 = 2;

impl Web {
    /// Is this page a private tab's?
    pub(crate) fn secret(&self, key: u32) -> bool {
        self.pages.get(&key).is_some_and(|p| p.secret)
    }

    /// An open page, a private tab's or not.
    pub(crate) fn any_page(&self, secret: bool) -> Option<u32> {
        self.pages.iter().find(|(_, p)| p.secret == secret && !p.last && !p.crashed).map(|p| *p.0)
    }

    /// Of several such messages in a row only the last counts (`start`: what they begin with).
    pub(crate) fn say_last(&mut self, start: &str, rest: String) {
        if self.out.last().is_some_and(|m| m.starts_with(start)) {
            self.out.pop();
        }
        self.out.push(format!("{start}{rest}"));
    }
}

impl Ui {
    /// Should the engine be started (again)? Asked once.
    pub fn take_start(&mut self) -> bool {
        core::mem::take(&mut self.web.start)
    }

    /// Ask for it to be started.
    pub fn start_engine(&mut self) {
        self.web.start = true;
    }

    /// The engine isn't there (any more).
    pub fn engine_gone(&mut self, how: Engine) {
        self.web.engine = how;
        self.web.pages.clear();
        self.web.out.clear();
        self.web.notes.clear();
        self.web.fresh.clear();
        self.web.told.clear();
        self.web.skips = false;
        self.web.private = false;
        self.loads.stop_all();
        (self.web.focus, self.web.on) = (None, None);
        self.web.fingers.clear();
        self.redraw();
    }

    /// Messages for the engine.
    pub fn take_messages(&mut self) -> Vec<String> {
        if self.web.engine == Engine::Ready { core::mem::take(&mut self.web.out) } else { Vec::new() }
    }

    /// Files the engine has saved, to be moved to Downloads.
    pub fn take_saved(&mut self) -> Vec<(u32, String)> {
        core::mem::take(&mut self.web.keep)
    }

    fn page_of(&self, i: usize) -> Option<&Page> {
        self.web.pages.get(&self.model.tabs[i].key).filter(|_| is_web(self.model.tabs[i].url()))
    }

    /// The page of the tab in front, when it is one from the web.
    pub(crate) fn front_page(&self) -> Option<&Page> {
        self.page_of(self.model.current())
    }

    pub(crate) fn title(&self, i: usize) -> String {
        let nap = || self.web.naps.get(&self.model.tabs[i].key).map(|n| n.0.clone());
        self.page_of(i).map(|p| p.title.clone()).or_else(nap).filter(|t| !t.is_empty()).unwrap_or_else(|| self.model.tabs[i].title())
    }

    /// Are the keys meant for a page?
    pub(crate) fn typing_in(&self) -> Option<u32> {
        let k = self.web.focus.filter(|k| self.web.places.iter().flatten().any(|p| p.0 == *k))?;
        self.typing.is_none().then_some(k)
    }

    /// The keys go to a text field of the page.
    pub(crate) fn page_field(&self) -> bool {
        self.typing_in().and_then(|k| self.web.pages.get(&k)).is_some_and(|p| p.field)
    }

    /// Where the page with the keys is in the window.
    pub(crate) fn typed_page(&self) -> Option<Rect> {
        let k = self.typing_in()?;
        self.web.places.iter().flatten().find(|p| p.0 == k).map(|p| p.1)
    }

    pub(crate) fn page_wants_keys(&self) -> bool {
        self.typing_in().and_then(|k| self.web.pages.get(&k)).is_some_and(|p| p.field)
    }

    /// The tab in front is a video that wants the whole screen. (A question to the person
    /// is asked in the window.)
    pub fn full(&self) -> bool {
        self.web.engine == Engine::Ready && !self.web.notes.iter().any(|n| matches!(n, Note::Ask { .. })) && self.web.pages.get(&self.model.tab().key).is_some_and(|p| p.full && p.painted && !p.crashed)
    }

    /// Give the screen back: the page is told to.
    pub fn leave_full(&mut self) {
        let k = self.model.tab().key;
        if let Some(p) = self.web.pages.get_mut(&k).filter(|p| p.full) {
            p.full = false;
            self.web.out.push(format!("unfull {k}"));
            self.redraw();
        }
    }

    /// Escape in the window: a page that still thinks it has the whole screen is told again.
    pub(crate) fn end_page_full(&mut self) {
        if let Some(k) = self.typing_in() {
            self.web.out.push(format!("unfull {k}"));
        }
    }

    /// The page that keys go to, when the keys on the screen may help with its words.
    pub(crate) fn prose_page(&mut self) -> Option<&mut Page> {
        let k = self.typing_in()?;
        self.web.pages.get_mut(&k).filter(|p| p.field && p.prose > 0)
    }

    /// The caret of the page with the keys may be anywhere now.
    pub(crate) fn caret_lost(&mut self) {
        if let Some(p) = self.web.focus.and_then(|k| self.web.pages.get_mut(&k)) {
            self.dirty |= p.said.take().is_some() && p.prose > 0;
        }
        self.words.moved();
    }

    pub(crate) fn hide_page_keys(&mut self) {
        self.web.pages.values_mut().for_each(|p| p.field = false);
    }

    // ---- To the engine -------------------------------------------------------------------

    /// The rules of the page in front changed what it may load: load it again by them.
    /// `fresh`: in a new process (Chromium decides on fast JavaScript as a process starts,
    /// once for all the pages a tab goes through).
    pub(crate) fn rules_changed(&mut self, fresh: bool) {
        if fresh {
            self.renew();
        } else {
            self.web.again = true;
        }
    }

    /// Open the page in front from the start, in a new page process.
    fn renew(&mut self) {
        let t = self.model.tab_mut();
        if self.web.pages.remove(&t.key).is_some() {
            self.web.out.push(format!("close {}", t.key));
            t.key = crate::model::new_key();
        }
    }

    /// Open YouTube's pages from the start, so that none goes on by the other rule for its ads.
    pub(crate) fn renew_youtube(&mut self) {
        for t in self.model.tabs.iter_mut().filter(|t| crate::model::is_youtube(t.url())) {
            if self.web.pages.remove(&t.key).is_some() {
                self.web.out.push(format!("close {}", t.key));
                t.key = crate::model::new_key();
            }
        }
    }

    /// Open the address that isn't encrypted after all, now and later.
    pub(crate) fn open_insecure(&mut self) {
        let k = self.model.tab().key;
        let Some(p) = self.web.pages.get_mut(&k) else { return };
        let Some(url) = p.insecure.take() else { return };
        // (`follow` sends it there: the engine isn't at it.)
        p.url.clear();
        self.model.change_site(&url, |s| s.secure = false);
        if self.model.tab().url() != url {
            self.model.go(&url);
        }
    }

    /// Stay on the page that wanted to go there.
    pub(crate) fn drop_insecure(&mut self) {
        let k = self.model.tab().key;
        if let Some(p) = self.web.pages.get_mut(&k) {
            p.insecure = None;
        }
    }

    /// Tell the engine the rules of the sites in `more` and of every site whose rules it
    /// was told differently.
    fn follow_rules(&mut self, more: &[String]) {
        let open: Vec<&str> = self.model.tabs.iter().filter(|t| !t.private).map(|t| host(t.url())).collect();
        let Web { told, out, .. } = &mut self.web;
        let mut names: Vec<String> = self.model.sites.keys().chain(told.keys()).chain(more).cloned().collect();
        names.sort();
        names.dedup();
        for h in names.into_iter().filter(|h| !h.is_empty() && !h.contains(' ')) {
            let s = Site { zoom: 100, ..self.model.sites.get(&h).copied().unwrap_or_default() };
            // What only private tabs know stays out of the store that is kept.
            let hidden = self.model.before.contains_key(&h) || !self.model.sites.contains_key(&h) && !open.contains(&h.as_str()) && told.get(&h).is_none_or(|t| t.1);
            if told.get(&h).is_none_or(|t| t.0 != s || t.1 && !hidden) {
                let on = |b: bool| b as u8;
                out.push(format!("site {h} {} {} {} {} {} {} {}", s.level, on(s.scripts), on(s.secure), on(s.dark), s.camera, on(s.forget), on(hidden)));
                told.insert(h, (s, hidden));
            }
        }
    }

    /// Bring the engine in step with what is on screen now.
    pub fn follow(&mut self) {
        self.zoom_ends();
        self.seek_follow();
        if self.web.engine != Engine::Ready {
            return;
        }
        // Closed tabs, and tabs gone back to a page that isn't the web's for good.
        let open: Vec<u32> = self.model.tabs.iter().filter(|t| t.trail.iter().any(|u| is_web(u))).map(|t| t.key).collect();
        let hosts: Vec<String> = self.web.places.iter().flatten().filter_map(|v| self.model.tabs.iter().find(|t| t.key == v.0)).map(|t| host(t.url()).to_string()).collect();
        self.follow_rules(&hosts);
        if self.web.skips != self.model.skip_ads {
            self.web.skips = self.model.skip_ads;
            self.web.out.push(format!("skipads {}", self.model.skip_ads as u8));
        }
        let front = self.model.tab().key;
        let saving: Vec<u32> = self.loads.running().map(|l| l.key).collect();
        let private = self.model.tabs.iter().any(|t| t.private);
        let Web { pages, out, places, focus, naps, again, private: store, told, .. } = &mut self.web;
        if core::mem::take(again) && pages.contains_key(&front) {
            out.push(format!("reload {front}"));
        }
        naps.retain(|k, _| open.contains(k));
        pages.retain(|k, p| {
            // (A page that is saving a file goes when that is done: with it the engine would
            // lose sight of the file. Until then it shows and plays nothing.)
            let keep = open.contains(k) || saving.contains(k) && !p.crashed;
            if keep && !open.contains(k) && !core::mem::replace(&mut p.last, true) {
                p.typed = false;
                out.push(format!("go {k} about:blank"));
            }
            if !keep {
                out.push(format!("close {k}"));
            }
            keep
        });
        // The last private tab is gone, and with it all its pages left behind.
        if *store && !private && !pages.values().any(|p| p.secret) {
            *store = false;
            told.retain(|_, t| !t.1);
            out.push("bare".to_string());
            self.loads.forget_secret();
        }
        for (k, p) in pages.iter_mut() {
            if p.shown.is_some() && !places.iter().flatten().any(|v| v.0 == *k) {
                p.shown = None;
                p.painted = false;
                out.push(format!("hide {k}"));
            }
        }
        let dpi = self.scale * 144 / 1000;
        for (slot, v) in places.iter().enumerate() {
            let Some((k, r)) = *v else { continue };
            let Some(t) = self.model.tabs.iter().find(|t| t.key == k) else { continue };
            let url = t.url();
            let zoom = self.model.sites.get(host(url)).map_or(100, |s| s.zoom);
            let p = pages.entry(k).or_insert_with(|| {
                *store |= t.private;
                out.push(format!("{} {k} {url}", if t.private { "private" } else { "new" }));
                let mut title = String::new();
                if let Some((name, y)) = naps.remove(&k) {
                    title = name;
                    out.push(format!("scroll {k} {y}"));
                }
                Page { url: url.to_string(), title, loading: true, zoom: 100, secret: t.private, ..Page::default() }
            });
            if p.url != url {
                p.url = url.to_string();
                (p.error, p.insecure, p.loading) = (None, None, true);
                p.title.clear();
                out.push(format!("go {k} {url}"));
            }
            let now = (slot, r.w, r.h, dpi);
            if p.shown != Some(now) {
                if p.shown.is_none_or(|s| s.0 != slot) {
                    p.painted = false;
                }
                p.shown = Some(now);
                out.push(format!("show {k} {slot} {} {} {dpi}", r.w, r.h));
            }
            if p.pinned != t.pinned {
                p.pinned = t.pinned;
                out.push(format!("pin {k} {}", t.pinned as u8));
            }
            if p.zoom != zoom {
                p.zoom = zoom;
                out.push(format!("zoom {k} {zoom}"));
            }
        }
        // Keys go to the page in front unless the other one was touched last.
        if !places.iter().flatten().any(|p| Some(p.0) == *focus) {
            *focus = places[0].map(|p| p.0);
            if let Some(k) = focus {
                out.push(format!("focus {k} 1"));
            }
        }
    }

    /// Load the page in front again (or stop loading it).
    pub(crate) fn reload(&mut self) {
        if matches!(self.web.engine, Engine::Stopped | Engine::Missing) {
            self.web.engine = Engine::Starting;
            self.web.start = true;
            return;
        }
        let t = self.model.tab_mut();
        let k = t.key;
        let Some(p) = self.web.pages.get_mut(&k) else {
            t.scroll = 0;
            return;
        };
        if p.crashed {
            self.renew();
        } else if p.loading {
            p.loading = false;
            self.web.out.push(format!("stop {k}"));
        } else {
            (p.error, p.insecure) = (None, None);
            self.web.out.push(format!("reload {k}"));
        }
    }

    /// Back or forward among the pages the engine remembers. False: it has none there.
    pub(crate) fn page_step(&mut self, back: bool) -> bool {
        let k = self.model.tab().key;
        let go = self.front_page().is_some_and(|p| if back { p.back } else { p.forward });
        if go {
            self.web.pages.entry(k).and_modify(|p| (p.error, p.insecure) = (None, None));
            self.web.out.push(format!("{} {k}", if back { "back" } else { "forward" }));
        }
        go
    }

    pub(crate) fn place_at(&self, x: i32, y: i32) -> Option<(u32, Rect)> {
        self.web.places.iter().flatten().find(|(k, r)| r.has(x, y) && self.web.pages.get(k).is_some_and(|p| p.error.is_none() && p.insecure.is_none() && !p.crashed)).copied()
    }

    /// A finger on a page (or the mouse's button). True: the page has it.
    pub(crate) fn page_down(&mut self, id: u8, mouse: bool, x: i32, y: i32) -> bool {
        let at = self.place_at(x, y);
        if !self.web.fingers.is_empty() {
            // One more finger, as for pinching: on the same page, or it is nobody's.
            if let Some((k, r)) = at.filter(|a| self.web.on.is_some_and(|o| o.0 == a.0) && !mouse && !self.web.mouse) {
                self.web.fingers.push((id, x, y));
                self.web.out.push(format!("touch {k} 0 {} {} {id}", x - r.x, y - r.y));
            }
            return true;
        }
        self.web.on = at;
        let Some((k, r)) = at else { return false };
        self.web.mouse = mouse;
        self.web.fingers.push((id, x, y));
        self.web_focus(k);
        self.caret_lost();
        if self.web.mouse {
            self.web.over = Some(k);
            self.web.out.push(format!("mouse {k} 1 {} {}", x - r.x, y - r.y));
        } else {
            self.web.out.push(format!("touch {k} 0 {} {} {id}", x - r.x, y - r.y));
        }
        true
    }

    /// The keys go to page `k`.
    pub(crate) fn web_focus(&mut self, k: u32) {
        if let Some(old) = self.web.focus.replace(k).filter(|o| *o != k) {
            self.web.out.push(format!("focus {old} 0"));
        }
        self.web.out.push(format!("focus {k} 1"));
    }

    /// Finger `id` on a page moved (1), left (2) or turned out to mean something else (3).
    /// `to`: where it moved. False: no page has it.
    pub(crate) fn page_finger(&mut self, id: u8, phase: u8, to: Option<(i32, i32)>) -> bool {
        let (Some((k, r)), Some(i)) = (self.web.on, self.web.fingers.iter().position(|f| f.0 == id)) else { return false };
        if let Some((x, y)) = to {
            self.web.fingers[i] = (id, x, y);
        }
        let (_, x, y) = self.web.fingers[i];
        if phase > 1 {
            self.web.fingers.remove(i);
        }
        if self.web.mouse {
            self.web.out.push(format!("mouse {k} {} {} {}", if phase == 1 { 0 } else { 2 }, x - r.x, y - r.y));
        } else {
            self.web.out.push(format!("touch {k} {phase} {} {} {id}", x - r.x, y - r.y));
        }
        true
    }

    /// A finger moves sideways over a page: does the page have a use for that? (The engine
    /// says "side".) `right`: which way it moves. Returns the page.
    pub(crate) fn page_asked_side(&mut self, from: (i32, i32), right: bool) -> Option<u32> {
        let (k, r) = self.web.on?;
        self.web.out.push(format!("side {k} {} {} {}", right as u8, from.0 - r.x, from.1 - r.y));
        Some(k)
    }

    /// The mouse is at (x, y), no button held. (`free`: nothing of the browser's is there.)
    pub(crate) fn page_hover(&mut self, free: bool, x: i32, y: i32) {
        let at = self.place_at(x, y).filter(|_| free);
        if let Some(old) = self.web.over.filter(|o| at.is_none_or(|a| a.0 != *o)) {
            self.web.out.push(format!("mouse {old} 3 0 0"));
        }
        self.web.over = at.map(|a| a.0);
        let Some((k, r)) = at else { return };
        self.web.say_last(&format!("mouse {k} 0 "), format!("{} {}", x - r.x, y - r.y));
    }

    pub(crate) fn page_wheel(&mut self, x: i32, y: i32, steps: i32) -> bool {
        let Some((k, r)) = self.place_at(x, y) else { return false };
        self.web.out.push(format!("wheel {k} {} {} {steps} 0", x - r.x, y - r.y));
        true
    }

    /// The same sideways. `ask`: and does the page have a use for it? (As for a finger.)
    pub(crate) fn page_pan(&mut self, x: i32, y: i32, steps: i32, ask: bool) -> Option<u32> {
        let (k, r) = self.place_at(x, y)?;
        self.web.out.push(format!("wheel {k} {} {} 0 {steps}", x - r.x, y - r.y));
        if ask {
            self.web.out.push(format!("side {k} {} {} {}", (steps < 0) as u8, x - r.x, y - r.y));
        }
        Some(k)
    }

    /// A key for a page. False: no page wants it.
    pub(crate) fn page_key(&mut self, key: Key) -> bool {
        let Some(k) = self.typing_in() else { return false };
        let (vk, ch, mods) = match key {
            Key::Enter => (0x0D, 0x0D, 0),
            Key::Backspace => (0x08, 0x08, 0),
            Key::Escape => (0x1B, 0, 0),
            Key::Left => (0x25, 0, 0),
            Key::Up => (0x26, 0, 0),
            Key::Right => (0x27, 0, 0),
            Key::Down => (0x28, 0, 0),
            Key::Ctrl(c @ ('A' | 'C' | 'X' | 'Z' | 'Y')) => (c as u32, 0, CTRL),
            Key::Ctrl(_) | Key::CtrlShift(_) => return false,
            Key::Edit(m, code) => {
                // From its USB code to the engine's: Insert, Home, Page Up, Delete, End, Page
                // Down, the arrows; Backspace; Z.
                const VK: [u32; 10] = [0x2D, 0x24, 0x21, 0x2E, 0x23, 0x22, 0x27, 0x25, 0x28, 0x26];
                let vk = match code {
                    0x49..=0x52 => VK[code as usize - 0x49],
                    0x2A => 0x08,
                    0x1D => 0x5A,
                    _ => return false,
                };
                (vk, 0, (m & 1) as u32 * CTRL + (m >> 1 & 1) as u32 * SHIFT)
            }
            Key::Char('\t') => (0x09, 0x09, 0),
            Key::Char(c) => {
                let up = c.to_ascii_uppercase();
                let vk = if up.is_ascii_alphanumeric() || c == ' ' { up as u32 } else { 0 };
                (vk, c as u32, if c.is_ascii_uppercase() { SHIFT } else { 0 })
            }
        };
        self.web.out.push(format!("key {k} {vk} {ch} {mods}"));
        self.login_typed();
        if let Some(p) = self.web.pages.get_mut(&k).filter(|_| ch >= 0x20 || mods & CTRL != 0) {
            p.typed = true;
        }
        true
    }

    /// The page's article alone, or the page again.
    pub(crate) fn read(&mut self) {
        let way = if self.is_dark() { 2 } else { 1 };
        match self.front_page() {
            Some(p) if is_web(&p.url) => {
                let m = format!("read {} {}", self.model.tab().key, if p.reading { 0 } else { way });
                self.web.out.push(m);
            }
            Some(_) => {}
            None => self.reader = !self.reader,
        }
    }

    pub(crate) fn is_reading(&self) -> bool {
        self.front_page().map_or(self.reader, |p| p.reading)
    }

    /// Would something be lost if the desktop closed the browser now, to free memory? What
    /// `LzGuiKeep` takes: 1 a page that was typed in
    /// or a private one, 2 a file being saved, 3 a question.
    pub fn keep(&self) -> u32 {
        let notes = &self.web.notes;
        if notes.iter().any(|n| matches!(n, Note::Ask { .. })) {
            3
        } else if self.loads.running().next().is_some() {
            2
        } else {
            self.web.pages.values().any(|p| (p.typed || p.secret) && !p.crashed) as u32
        }
    }

    /// The one that shows: questions first.
    fn note(&self) -> usize {
        let first = |keep: bool| self.web.notes.iter().position(|n| if keep { matches!(n, Note::Keep { .. }) } else { matches!(n, Note::Ask { .. }) });
        first(false).or_else(|| first(true)).unwrap_or(0)
    }

    /// A file that is there is said for a while, or until the list shows it.
    pub(crate) fn notes_tick(&mut self, now: u64) {
        let Ui { web, loads, panel, .. } = self;
        let before = web.notes.len();
        web.notes.retain_mut(|n| match n {
            Note::Saving { id, until } => match loads.by_id(*id).map(|l| l.percent) {
                Some(100) => *panel != crate::ui::Panel::Downloads && now < *until.get_or_insert(now + NOTE_MS),
                p => p.is_some(),
            },
            Note::Say { until, .. } => now < *until.get_or_insert(now + NOTE_MS),
            Note::Keep { until, .. } => Ui::keep_until(until, now),
            Note::Ask { .. } => true,
        });
        self.dirty |= before != self.web.notes.len();
    }

    pub(crate) fn note_done(&mut self, yes: bool) {
        if self.web.notes.is_empty() {
            return;
        }
        match self.web.notes.remove(self.note()) {
            Note::Ask { n, .. } => self.web.out.push(format!("answer {n} {}", yes as u8)),
            Note::Saving { id, .. } if yes => self.open_load(id, false),
            Note::Saving { .. } | Note::Say { .. } | Note::Keep { .. } => {}
        }
    }

    // ---- From the engine -------------------------------------------------------------------

    pub fn engine_says(&mut self, m: &str) {
        let (name, rest) = m.split_once(' ').unwrap_or((m, ""));
        let mut w = rest.splitn(2, ' ');
        let n: u32 = w.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        let text = w.next().unwrap_or("");
        let numbers = |t: &str| t.split(' ').filter_map(|v| v.parse::<i32>().ok()).collect::<Vec<i32>>();
        match name {
            "ready" => self.web.engine = Engine::Ready,
            "failed" => return self.engine_gone(Engine::Stopped),
            "paint" => {
                // (`n` is the picture here.)
                if let [k, x, y, w, h] = numbers(text)[..] {
                    if let Some(p) = self.web.pages.get_mut(&(k as u32)).filter(|p| p.shown.is_some_and(|s| s.0 == n as usize)) {
                        if !core::mem::replace(&mut p.painted, true) {
                            self.redraw();
                        }
                        if self.web.fresh.len() < 64 {
                            self.web.fresh.push((n as usize, rect(x, y, w, h)));
                        } else {
                            self.redraw();
                        }
                    }
                }
                return;
            }
            "open" => {
                self.model.open_from(n, text);
                self.changed();
                return;
            }
            "ask" => {
                let mut w = text.splitn(3, ' ');
                let key = w.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let kind = w.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                if kind == 2 {
                    // A page that asks for text gets "cancel": there is no field for it yet.
                    self.web.out.push(format!("answer {n} 0"));
                    return;
                }
                self.web.notes.push(Note::Ask { n, key, kind, text: w.next().unwrap_or("").to_string() });
            }
            "side" => {
                self.side_free(n, text == "1");
                return;
            }
            "menu" => return self.menu_wanted(n, text),
            "copied" => {
                self.copied = Some(text.replace('\u{2028}', "\n"));
                return;
            }
            "login" => return self.login_field(n, text),
            "signed" => return self.signed_in(n, text),
            "from" => return self.load_from(n, text),
            "saving" => {
                if !self.load_state(n, text) {
                    return;
                }
            }
            _ => {
                let Some(p) = self.web.pages.get_mut(&n) else { return };
                match name {
                    "url" => {
                        // (A page that failed keeps its message while Chromium loads one of
                        // its own behind it.)
                        if p.url != text {
                            p.error = None;
                        }
                        p.insecure = None;
                        // (Still full screen: a page may change its address by itself, as when
                        // the next video starts. Chromium says when it isn't any more.)
                        // (Nor is what was typed gone then: only with a page that loads.)
                        p.typed &= !p.loading || p.url == text;
                        p.url = text.to_string();
                        self.spot_gone(n);
                        let Some(p) = self.web.pages.get(&n) else { return };
                        if p.error.is_none() {
                            let itself = !p.loading;
                            self.visited(n, text, itself);
                        }
                        let Some(t) = self.model.tabs.iter_mut().find(|t| t.key == n) else { return };
                        // The address shown follows the page (links, redirects).
                        if is_web(t.url()) && t.url() != text && !text.is_empty() {
                            let at = t.at;
                            t.trail[at] = text.to_string();
                            self.changed();
                        }
                    }
                    "title" => {
                        // Chromium names a page without a title by its address.
                        p.title = if p.url.ends_with(text) { String::new() } else { text.to_string() };
                        let (url, title) = (p.url.clone(), p.title.clone());
                        self.visit_named(n, &url, &title);
                    }
                    "state" => {
                        if let [loading, back, forward] = numbers(text)[..] {
                            (p.loading, p.back, p.forward) = (loading != 0, back != 0, forward != 0);
                        }
                    }
                    "error" => {
                        p.error = numbers(text).first().copied();
                        let url = p.url.clone();
                        self.not_visited(n, &url);
                    }
                    "found" => {
                        if let [count, at] = numbers(text)[..] {
                            self.seek_found(n, count, at);
                        }
                        return;
                    }
                    "crashed" => p.crashed = true,
                    "blocked" => {
                        let key = n;
                        let n = text.parse().unwrap_or(0);
                        self.web.blocked += u32::saturating_sub(n, p.blocked);
                        p.blocked = n;
                        if n == 0 {
                            // A new page.
                            p.stopped.clear();
                            p.told = false;
                        }
                        self.popup_for(key);
                    }
                    "stopped" => {
                        let mut w = text.splitn(3, ' ');
                        let count = w.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                        let (kind, host) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
                        match p.stopped.iter_mut().find(|s| s.0 == host && s.1 == kind) {
                            Some(s) => s.2 = count,
                            None => p.stopped.push((host.to_string(), kind.to_string(), count)),
                        }
                        // (`blocked` follows: drawn then.)
                        return;
                    }
                    "insecure" => p.insecure = Some(text.to_string()),
                    "asleep" => {
                        let y = numbers(text).first().copied().unwrap_or(0);
                        let title = core::mem::take(&mut p.title);
                        self.web.pages.remove(&n);
                        self.web.naps.insert(n, (title, y));
                    }
                    "full" => p.full = text == "1",
                    "reading" => {
                        p.reading = text == "1";
                        if text == "-1" {
                            self.web.notes.retain(|n| !matches!(n, Note::Say { .. }));
                            self.web.notes.push(Note::Say { text: "This page has no article to show on its own.", until: None });
                        }
                    }
                    // (No words are suggested in a private tab, so that none can be learned.)
                    "prose" if p.secret => return,
                    "prose" => {
                        let n = numbers(text);
                        p.prose = n.first().map_or(0, |k| (*k).clamp(0, 2) as u8);
                        p.said = (n.get(1) == Some(&1)).then(String::new);
                        p.place = if let [_, _, x, y, w, h] = n[..] { rect(x, y, w, h) } else { Rect::default() };
                    }
                    "field" => {
                        let on = text == "1";
                        if p.field == on {
                            return;
                        }
                        p.field = on;
                    }
                    _ => return,
                }
            }
        }
        self.redraw();
    }

    // ---- Drawing ---------------------------------------------------------------------------

    /// The page of tab `i` in `r`, picture `slot`.
    pub(crate) fn draw_web(&mut self, c: &mut Canvas, r: Rect, back: Rect, i: usize, slot: usize) {
        let t = &self.model.tabs[i];
        let url = t.url().to_string();
        self.web.places[slot] = Some((t.key, r));
        let page = self.web.pages.get(&t.key);
        if let Some(to) = page.and_then(|p| p.insecure.clone()).filter(|_| self.web.engine == Engine::Ready) {
            let from_page = page.is_some_and(|p| p.painted) && to.trim_end_matches('/') != url.trim_end_matches('/');
            let buttons = [("Open anyway", Act::Insecure(true), false), ("Go back", if from_page { Act::Insecure(false) } else { Act::Back }, true)];
            self.draw_message(c, r, back, &to, "This page isn't encrypted. Others on the way can read it and change it, so don't type anything private there.", None, &buttons);
            return;
        }
        let secure = url.starts_with("https://");
        let (what, tip) = match self.web.engine {
            Engine::Missing => ("Web pages can't be shown yet. The engine that draws them isn't on this computer.", false),
            Engine::Stopped => ("The engine that draws web pages stopped.", true),
            Engine::Starting => ("Starting the web engine", false),
            Engine::Ready => match page {
                Some(p) if p.crashed => ("This page stopped working. Your other pages are fine.", true),
                Some(p) if p.error.is_some() => (why(p.error.unwrap_or(0), secure), true),
                Some(p) if p.painted => {
                    c.fill(back, if self.is_dark() { 0x1C2029 } else { 0xF1F2F6 });
                    self.draw_part(c, slot, rect(0, 0, r.w, r.h));
                    return;
                }
                _ => ("Opening", false),
            },
        };
        let error = page.and_then(|p| p.error);
        self.draw_message(c, r, back, &url, what, error, if tip { &[("Try again", Act::Reload, true)] } else { &[] });
    }

    /// Part `p` of the page in picture `slot`, where it was drawn last. Returns that place.
    fn draw_part(&self, c: &mut Canvas, slot: usize, p: Rect) -> Rect {
        let (Some((_, r)), Some(pic)) = (self.web.places[slot], self.web.pictures[slot]) else { return Rect::default() };
        let to = rect(r.x + p.x, r.y + p.y, p.w, p.h).and(r).and(c.clip).and(rect(r.x, r.y, pic.stride, pic.lines)).and(rect(0, 0, c.w, c.h));
        if to.w <= 0 {
            return Rect::default();
        }
        for y in to.y..to.bottom() {
            let row = &mut c.px[(y * c.w + to.x) as usize..][..to.w as usize];
            // SAFETY: inside the picture (`to` was cut to it), which stays mapped. The
            // engine may be writing it: then a line can be half new, until its next message.
            unsafe { core::ptr::copy_nonoverlapping(pic.px.add(((y - r.y) * pic.stride + to.x - r.x) as usize), row.as_mut_ptr(), row.len()) };
        }
        to
    }

    /// Only the new parts of the pages, over the last picture of the window. Returns where.
    pub(crate) fn draw_fresh(&mut self, c: &mut Canvas) -> Rect {
        // One part for each page: a page that scrolls says the same one again and again.
        let mut parts = [Rect::default(); 2];
        for (slot, p) in core::mem::take(&mut self.web.fresh) {
            parts[slot] = parts[slot].with(p);
        }
        let mut new = Rect::default();
        for (slot, p) in parts.into_iter().enumerate().filter(|(_, p)| p.w > 0) {
            let live = self.web.places[slot].and_then(|v| self.web.pages.get(&v.0)).is_some_and(|p| p.painted && p.error.is_none() && p.insecure.is_none() && !p.crashed);
            if live {
                new = new.with(self.draw_part(c, slot, p));
            }
        }
        // The pop-up and the box to find something lie over the page: again where that was drawn over it.
        if let Some(r) = self.popup_place().filter(|r| r.and(new).w > 0 && r.and(new).h > 0) {
            let k = self.colors();
            self.draw_popup(c, r, &k);
            new = new.with(r);
        }
        if let Some(r) = self.seek_place().filter(|r| r.and(new).w > 0 && r.and(new).h > 0) {
            let k = self.colors();
            self.draw_seek(c, r, &k);
            new = new.with(r);
        }
        if let Some(r) = self.login_place().filter(|r| r.and(new).w > 0 && r.and(new).h > 0) {
            let k = self.colors();
            self.draw_logins(c, r, &k);
            new = new.with(r);
        }
        new
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_message(&mut self, c: &mut Canvas, r: Rect, back: Rect, url: &str, what: &str, error: Option<i32>, buttons: &[(&str, Act, bool)]) {
        let k = self.colors();
        c.fill(back, k.bar);
        let was = c.clip;
        c.clip = r.and(was);
        let w = (r.w - self.s(80)).min(self.s(760)).max(self.s(60));
        let x = r.x + (r.w - w) / 2;
        let mut y = r.y + (r.h / 2 - self.s(190)).max(self.s(20));
        let d = self.s(104);
        c.round(rect(x + (w - d) / 2, y, d, d), self.s(28), Ui::site_color(url));
        c.icon(rect(x + (w - d) / 2, y, d, d), Icon::Globe, self.s(60), 0xFFFFFF);
        y += d + self.s(24);
        c.centred(rect(x, y, w, self.s(44)), &crate::model::title_of(url), self.s(36), true, k.text);
        y += self.s(58);
        for l in c.fonts.wrap(what, self.s(23), false, w) {
            c.centred(rect(x, y, w, self.s(34)), &l, self.s(23), false, k.dim);
            y += self.s(35);
        }
        if let Some(n) = error {
            c.centred(rect(x, y, w, self.s(30)), &format!("Error {}", -n), self.s(18), false, k.dim);
            y += self.s(30);
        }
        let (bw, g) = (self.s(220), self.s(16));
        let mut bx = x + (w - buttons.len() as i32 * (bw + g) + g) / 2;
        for (name, act, main) in buttons {
            self.pill(c, rect(bx, y + g, bw, self.s(60)), name, *act, *main, &k);
            bx += bw + g;
        }
        c.clip = was;
    }

    fn pill(&mut self, c: &mut Canvas, b: Rect, name: &str, a: Act, main: bool, k: &Colors) {
        let col = if main { k.accent } else { k.field };
        c.round(b, self.s(15), if self.pressed(a) { crate::canvas::mix(col, 0, 50) } else { col });
        c.centred(b, name, self.s(22), main, if main { 0xFFFFFF } else { k.text });
        self.hit(c, b, a);
    }

    /// The first question or saved file, in the bar `r` under the page.
    pub(crate) fn draw_note(&mut self, c: &mut Canvas, r: Rect, k: &Colors) {
        let (text, no, yes) = match self.web.notes.get(self.note()) {
            Some(Note::Ask { key, kind, text, .. }) => {
                let site = self.model.tabs.iter().find(|t| t.key == *key).map_or("The page", |t| host(t.url()));
                match kind {
                    3 => (format!("Save {text} from {site}?"), "Don't save", "Save"),
                    4 => (format!("{site} wants to use the camera or microphone."), "Don't allow", "Allow"),
                    1 => (format!("{site} asks: {text}"), "Cancel", "OK"),
                    _ => (format!("{site} says: {text}"), "", "OK"),
                }
            }
            Some(Note::Saving { id, .. }) => match self.loads.list.iter().find(|l| l.id == *id).map(|l| (l.percent, &l.name)) {
                Some((100, name)) => (format!("{name} is in Downloads"), "Close", "Open"),
                Some((-1, name)) => (format!("{name} wasn't saved"), "", "OK"),
                Some((p, name)) => (format!("Saving {name}: {p}%"), "", "Hide"),
                None => return,
            },
            Some(Note::Say { text, .. }) => (text.to_string(), "", "OK"),
            Some(Note::Keep { .. }) => (String::new(), "", ""),
            None => return,
        };
        c.fill(r, k.panel);
        c.fill(rect(r.x, r.y, r.w, 1), k.rule);
        self.hits.push((r, Act::Nothing));
        if text.is_empty() {
            return self.draw_keep(c, r, k);
        }
        let (bw, bh, g) = (self.s(150), self.s(54), self.s(12));
        let mut end = r.right() - g;
        for (name, a) in [(yes, Act::Note(true)), (no, Act::Note(false))] {
            if !name.is_empty() {
                end -= bw;
                self.pill(c, rect(end, r.y + (r.h - bh) / 2, bw, bh), name, a, a == Act::Note(true), k);
                end -= g;
            }
        }
        c.line(rect(r.x + self.s(24), r.y, end - r.x - self.s(30), r.h), &text, self.s(22), false, k.text);
    }
}

/// Why a page didn't load, in words. (Chromium's net_error_list.h.)
fn why(code: i32, secure: bool) -> &'static str {
    match -code {
        105 | 137 => "There is no site with this address, or the internet can't be reached.",
        106 => "You are not connected to the internet.",
        7 | 118 => "The site took too long to answer.",
        10 | 20 | 138 => "Your firewall or privacy settings don't let the browser go there.",
        200..=299 => "This site can't prove it is the real one, so the page was not opened.",
        102 | 104 if secure => "The site doesn't answer on a secure connection.",
        _ => "The page couldn't be opened.",
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ui::Set;

    pub(crate) fn start() -> (Ui, &'static [u32]) {
        let mut ui = Ui::new("");
        ui.resize(1536, 890, 60, 230, 1000);
        let px: &'static [u32] = alloc::vec![0x123456u32; 1800 * 1200].leak();
        for p in ui.web.pictures.iter_mut() {
            *p = Some(Picture { px: px.as_ptr(), stride: 1800, lines: 1200 });
        }
        ui.engine_says("ready");
        (ui, px)
    }

    pub(crate) fn draw(ui: &mut Ui, px: &mut Vec<u32>) -> Vec<String> {
        px.resize((ui.w * ui.h) as usize, 0);
        ui.draw(px);
        ui.follow();
        ui.take_messages()
    }

    #[test]
    fn reading_view() {
        let (mut ui, px) = start();
        ui.model.go("https://a.org/");
        let mut px = px.to_vec();
        draw(&mut ui, &mut px);
        let k = ui.model.tab().key;
        ui.act(Act::Reader);
        let way = if ui.is_dark() { 2 } else { 1 };
        assert_eq!(draw(&mut ui, &mut px), [format!("read {k} {way}")]);
        assert!(!ui.is_reading());
        ui.engine_says(&format!("reading {k} 1"));
        assert!(ui.is_reading());
        ui.act(Act::Reader);
        assert_eq!(draw(&mut ui, &mut px), [format!("read {k} 0")]);
        ui.engine_says(&format!("reading {k} 0"));
        // No article: said for a while, once.
        ui.engine_says(&format!("reading {k} -1"));
        ui.engine_says(&format!("reading {k} -1"));
        assert!(!ui.is_reading() && matches!(ui.web.notes[..], [Note::Say { .. }]));
        ui.notes_tick(1000);
        ui.notes_tick(1000 + NOTE_MS);
        assert!(ui.web.notes.is_empty());
    }

    #[test]
    fn a_page_opens_is_drawn_and_gets_touches_and_keys() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        assert!(draw(&mut ui, &mut px).is_empty(), "the start page needs no engine");
        ui.model.go("https://a.org/");
        ui.redraw();
        let k = ui.model.tab().key;
        let m = draw(&mut ui, &mut px);
        let m = &m[1..]; // (first the site's rules)
        assert_eq!(m[0], format!("new {k} https://a.org/"));
        assert!(m[1].starts_with(&format!("show {k} 0 1536 ")) && m[1].ends_with(" 144"), "{m:?}");
        assert!(draw(&mut ui, &mut px).is_empty(), "told twice");
        ui.engine_says(&format!("paint 0 {k} 10 20 30 40"));
        draw(&mut ui, &mut px);
        let r = ui.web.places[0].unwrap().1;
        assert_eq!(px[((r.y + 5) * ui.w + 5) as usize], 0x123456);
        // Later only the new part is copied.
        px.fill(0);
        ui.engine_says(&format!("paint 0 {k} 10 20 30 40"));
        draw(&mut ui, &mut px);
        assert_eq!(px.iter().filter(|p| **p == 0x123456).count(), 30 * 40);
        assert_eq!(px[((r.y + 20) * ui.w + 10) as usize], 0x123456);
        ui.down(400, r.y + 50, 0);
        ui.moved(400, r.y + 40, 10);
        ui.up(20);
        assert_eq!(ui.take_messages(), [format!("focus {k} 1"), format!("touch {k} 0 400 50 0"), format!("touch {k} 1 400 40 0"), format!("touch {k} 2 400 40 0")]);
        // A field has the caret: keys come up, the page gets smaller, and keys go there.
        ui.engine_says(&format!("field {k} 1"));
        let m = draw(&mut ui, &mut px);
        assert!(ui.web.places[0].unwrap().1.h < r.h && m[0].starts_with("show"));
        ui.act(Act::Key('a'));
        ui.act(Act::Enter);
        assert_eq!(ui.take_messages(), [format!("key {k} 65 97 0"), format!("key {k} 13 13 0")]);
        // Ctrl+Shift+Left and Delete.
        ui.key(Key::Edit(3, 0x50));
        ui.key(Key::Edit(0, 0x4C));
        assert_eq!(ui.take_messages(), [format!("key {k} 37 0 6"), format!("key {k} 46 0 0")]);
    }

    #[test]
    fn links_change_the_address_and_back_leaves_the_web_last() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        draw(&mut ui, &mut px);
        let k = ui.model.tab().key;
        ui.engine_says(&format!("url {k} https://a.org/two"));
        ui.engine_says(&format!("title {k} Page two"));
        ui.engine_says(&format!("state {k} 0 1 0"));
        assert_eq!((ui.model.tab().url(), ui.title(0).as_str()), ("https://a.org/two", "Page two"));
        assert!(draw(&mut ui, &mut px).is_empty());
        ui.act(Act::Back);
        assert_eq!(ui.take_messages(), [format!("back {k}")]);
        ui.engine_says(&format!("url {k} https://a.org/"));
        ui.engine_says(&format!("state {k} 0 0 1"));
        ui.act(Act::Back);
        assert_eq!(ui.model.tab().url(), "");
        assert_eq!(draw(&mut ui, &mut px), [format!("hide {k}")]);
        ui.act(Act::Forward);
        assert!(draw(&mut ui, &mut px)[0].starts_with("show"));
        // A typed address goes on in the same page.
        ui.act(Act::Address);
        "b.org".chars().for_each(|c| ui.act(Act::Key(c)));
        ui.act(Act::Enter);
        assert_eq!(draw(&mut ui, &mut px)[1..], [format!("go {k} https://b.org/")]);
        assert_eq!(ui.model.tab().trail.len(), 2);
        ui.act(Act::CloseTab(0));
        assert_eq!(draw(&mut ui, &mut px), [format!("close {k}")]);
    }

    #[test]
    fn two_pages_side_by_side_and_errors() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        ui.model.open("https://b.org/");
        ui.act(Act::Split);
        let m = draw(&mut ui, &mut px);
        assert_eq!(m.iter().filter(|m| m.starts_with("new")).count(), 2);
        let (b, a) = (ui.web.places[0].unwrap(), ui.web.places[1].unwrap());
        assert!(a.1.x >= b.1.right());
        ui.down(a.1.x + 9, a.1.y + 9, 0);
        ui.up(5);
        assert!(ui.take_messages().contains(&format!("touch {} 0 9 9 0", a.0)));
        ui.engine_says(&format!("error {} -105 https://a.org/", a.0));
        draw(&mut ui, &mut px);
        ui.down(a.1.x + 9, a.1.y + 9, 0);
        ui.up(5);
        assert!(ui.take_messages().is_empty(), "an error message isn't the page");
        ui.act(Act::Set(Set::Zoom(10)));
        assert_eq!(draw(&mut ui, &mut px), [format!("zoom {} 110", b.0)]);
        ui.engine_gone(Engine::Stopped);
        draw(&mut ui, &mut px);
        ui.take_start();
        ui.act(Act::Reload);
        assert!(ui.take_start());
    }

    #[test]
    fn the_screen_keys_suggest_and_correct_words_in_a_page() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        let k = ui.model.tab().key;
        draw(&mut ui, &mut px);
        ui.engine_says(&format!("paint 0 {k} 0 0 30 40"));
        draw(&mut ui, &mut px);
        let r = ui.web.places[0].unwrap().1;
        ui.down(r.x + 50, r.y + 50, 0);
        ui.up(50);
        let field = |ui: &mut Ui, kind: u8, empty: u8| {
            ui.engine_says(&format!("prose {k} {kind} {empty}"));
            ui.engine_says(&format!("field {k} 1"));
        };
        // What the page has in its field after these messages.
        fn typed(ui: &mut Ui, px: &mut Vec<u32>, text: &str) -> String {
            let mut s = String::new();
            for c in text.chars() {
                ui.act(match c {
                    '<' => Act::Delete,
                    '\n' => Act::Enter,
                    '0'..='2' => Act::Offer(c as usize - '0' as usize),
                    c => Act::Key(c),
                });
                for m in draw(ui, px).iter().filter(|m| m.starts_with("key ")) {
                    match m.split(' ').nth(3).unwrap().parse().unwrap() {
                        8 => drop(s.pop()),
                        c => s.push(char::from_u32(c).unwrap()),
                    }
                }
            }
            s
        }
        let offers = |ui: &Ui| ui.hits.iter().filter(|h| matches!(h.1, Act::Offer(_))).count();

        // A password: no words are even asked for.
        field(&mut ui, 0, 1);
        assert!(!ui.may_help());
        assert_eq!(typed(&mut ui, &mut px, "teh "), "teh ");
        assert_eq!(offers(&ui), 0);

        field(&mut ui, 2, 1);
        assert!(ui.may_help() && !ui.has_words());
        ui.lend_words(include_bytes!("../shared/assets/words.bin"));
        ui.set_words(7, "");
        assert_eq!(typed(&mut ui, &mut px, "teh"), "teh");
        assert_eq!(offers(&ui), 3);
        assert_eq!(typed(&mut ui, &mut px, "<<<teh good m1!"), "the good morning!");
        field(&mut ui, 2, 1);
        assert_eq!(typed(&mut ui, &mut px, "teh <"), "teh ", "taken back");
        field(&mut ui, 2, 1);
        assert_eq!(typed(&mut ui, &mut px, "wierd\nwierd "), "wierd\rweird ", "Enter sends what is there");
        // Suggestions only, as the page wants it.
        field(&mut ui, 1, 1);
        assert_eq!(typed(&mut ui, &mut px, "wierd "), "wierd ");
        // Something is there already, or the caret was moved: from the next word on.
        field(&mut ui, 2, 0);
        assert_eq!(typed(&mut ui, &mut px, "wierd wierd "), "wierd weird ");
        assert_eq!(typed(&mut ui, &mut px, "wie"), "wie");
        ui.key(Key::Left);
        draw(&mut ui, &mut px);
        assert_eq!(offers(&ui), 0);
        assert_eq!(typed(&mut ui, &mut px, "rd "), "rd ");
        // The person wants none of it.
        ui.set_words(0, "");
        field(&mut ui, 2, 1);
        assert_eq!(typed(&mut ui, &mut px, "wierd "), "wierd ");
        assert_eq!(offers(&ui), 0);
    }

    #[test]
    fn a_real_keyboards_words_are_told_to_the_desktop() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        let k = ui.model.tab().key;
        draw(&mut ui, &mut px);
        ui.engine_says(&format!("paint 0 {k} 0 0 30 40"));
        draw(&mut ui, &mut px);
        let r = ui.web.places[0].unwrap().1;
        ui.down(r.x + 50, r.y + 50, 0);
        ui.up(50);
        ui.set_keyboard(true);
        let field = |ui: &mut Ui, kind: u8| {
            ui.engine_says(&format!("prose {k} {kind} 1 20 30 200 40"));
            ui.engine_says(&format!("field {k} 1"));
        };
        field(&mut ui, 2);
        "a mor".chars().for_each(|c| ui.key(Key::Char(c)));
        ui.key(Key::Backspace);
        assert_eq!(ui.spot(), format!("spot {} {} 40 1 1 1\ta mo\t\n", r.x + 20, r.y + 30));
        let keys = draw(&mut ui, &mut px).iter().filter(|m| m.starts_with("key ")).count();
        assert_eq!(keys, 6, "each goes to the page once");
        ui.key(Key::Left);
        assert_eq!(ui.spot(), "", "the caret is somewhere else");
        // A password.
        field(&mut ui, 0);
        "secret".chars().for_each(|c| ui.key(Key::Char(c)));
        assert_eq!(ui.spot(), "");
    }

    #[test]
    fn rules_go_to_the_engine_before_the_page() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        let k = ui.model.tab().key;
        let m = draw(&mut ui, &mut px);
        assert_eq!(m[..2], ["site a.org 1 1 1 0 0 0 0".to_string(), format!("new {k} https://a.org/")]);
        ui.act(Act::Set(Set::Level(2)));
        let m = draw(&mut ui, &mut px);
        let now = ui.model.tab().key;
        assert_ne!(now, k, "strict: in a new process");
        assert_eq!(m[..3], [format!("close {k}"), "site a.org 2 1 1 0 0 0 0".to_string(), format!("new {now} https://a.org/")]);
        let k = now;
        ui.act(Act::Set(Set::Scripts));
        assert_eq!(draw(&mut ui, &mut px), ["site a.org 2 0 1 0 0 0 0".to_string(), format!("reload {k}")]);
        ui.act(Act::Set(Set::Scripts));
        draw(&mut ui, &mut px);
        ui.act(Act::Set(Set::Level(1)));
        assert_eq!(draw(&mut ui, &mut px)[1], "site a.org 1 1 1 0 0 0 0", "back to the start: told too");
        // The text size is the browser's own business.
        ui.act(Act::Set(Set::Zoom(10)));
        let k = ui.model.tab().key;
        assert_eq!(draw(&mut ui, &mut px), [format!("zoom {k} 110")]);
    }

    #[test]
    fn youtubes_ads_are_skipped_only_once_that_is_turned_on() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://www.youtube.com/watch?v=1");
        let k = ui.model.tab().key;
        assert!(!draw(&mut ui, &mut px).iter().any(|m| m.starts_with("skipads")), "off at first");
        ui.act(Act::Set(Set::SkipAds));
        let (m, now) = (draw(&mut ui, &mut px), ui.model.tab().key);
        assert_eq!(m[..3], [format!("close {k}"), "skipads 1".to_string(), format!("new {now} https://www.youtube.com/watch?v=1")]);
        assert!(draw(&mut ui, &mut px).is_empty(), "told once");
        // A changed rule opens the page anew: its first page was told to skip them.
        ui.act(Act::Set(Set::Level(0)));
        assert_eq!(draw(&mut ui, &mut px)[0], format!("close {now}"));
        // An engine that starts again is told again.
        ui.engine_gone(Engine::Starting);
        ui.engine_says("ready");
        assert!(draw(&mut ui, &mut px).contains(&"skipads 1".to_string()));
        // Off again, also for a page in the background; other sites' pages stay as they are.
        let k = ui.model.tab().key;
        ui.model.open("https://notyoutube.com/");
        ui.redraw();
        let other = ui.model.tab().key;
        draw(&mut ui, &mut px);
        ui.act(Act::Set(Set::SkipAds));
        assert_eq!(draw(&mut ui, &mut px), [format!("close {k}"), "skipads 0".to_string()]);
        assert_eq!(ui.model.tab().key, other);
    }

    #[test]
    fn a_page_that_is_not_encrypted_asks_first() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("http://a.org/");
        let k = ui.model.tab().key;
        draw(&mut ui, &mut px);
        ui.engine_says(&format!("insecure {k} http://a.org/"));
        assert!(draw(&mut ui, &mut px).is_empty());
        ui.act(Act::Insecure(true));
        let m = draw(&mut ui, &mut px);
        assert_eq!(m[..2], ["site a.org 1 1 0 0 0 0 0".to_string(), format!("go {k} http://a.org/")]);
        // From a link: the page stays where it was, or goes there.
        ui.engine_says(&format!("url {k} http://a.org/"));
        ui.engine_says(&format!("insecure {k} http://b.org/x"));
        ui.act(Act::Insecure(false));
        assert!(draw(&mut ui, &mut px).is_empty());
        assert_eq!(ui.model.tab().url(), "http://a.org/");
        ui.engine_says(&format!("insecure {k} http://b.org/x"));
        ui.act(Act::Insecure(true));
        assert!(draw(&mut ui, &mut px).contains(&format!("go {k} http://b.org/x")));
    }

    #[test]
    fn a_tab_that_slept_opens_where_it_was() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        let k = ui.model.tab().key;
        draw(&mut ui, &mut px);
        ui.engine_says(&format!("title {k} The first"));
        ui.engine_says(&format!("blocked {k} 0"));
        ui.engine_says(&format!("blocked {k} 3"));
        ui.engine_says(&format!("blocked {k} 5"));
        assert_eq!(ui.web.blocked, 5);
        ui.model.open("https://b.org/");
        ui.redraw();
        assert!(draw(&mut ui, &mut px).contains(&format!("hide {k}")));
        ui.engine_says(&format!("asleep {k} 1200"));
        assert!(draw(&mut ui, &mut px).is_empty(), "nothing to do until it is looked at");
        assert_eq!(ui.title(0), "The first");
        ui.act(Act::Tab(0));
        let m = draw(&mut ui, &mut px);
        assert!(m.contains(&format!("new {k} https://a.org/")) && m.contains(&format!("scroll {k} 1200")), "{m:?}");
    }

    #[test]
    fn a_video_gets_the_whole_screen_and_gives_it_back() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        let k = ui.model.tab().key;
        draw(&mut ui, &mut px);
        ui.engine_says(&format!("full {k} 1"));
        assert!(!ui.full(), "not before it has a picture");
        ui.engine_says(&format!("paint 0 {k} 0 0 10 10"));
        assert!(ui.full());
        let (w, h) = (ui.w, ui.h);
        assert!(draw(&mut ui, &mut px).iter().any(|m| m.starts_with(&format!("show {k} 0 {w} {h} "))));
        ui.key(crate::ui::Key::Escape);
        let m = draw(&mut ui, &mut px);
        assert!(!ui.full() && m.contains(&format!("unfull {k}")), "{m:?}");
        assert!(!m.iter().any(|m| m.starts_with(&format!("show {k} 0 {w} {h} "))) && m.iter().any(|m| m.starts_with("show")));
        // The next video changes the address and keeps the screen; another page ends it.
        ui.engine_says(&format!("full {k} 1"));
        assert!(ui.full());
        ui.engine_says(&format!("url {k} https://a.org/next"));
        assert!(ui.full());
        // The ` key is Esc on small keyboards, but a letter in a text field.
        ui.web.focus = Some(k);
        ui.engine_says(&format!("field {k} 1"));
        ui.key(crate::ui::Key::Char('`'));
        assert!(ui.full());
        ui.engine_says(&format!("field {k} 0"));
        ui.key(crate::ui::Key::Char('`'));
        assert!(!ui.full());
        ui.engine_says(&format!("full {k} 1"));
        ui.engine_says(&format!("full {k} 0"));
        assert!(!ui.full());
    }

    /// A tab with a page that can go back, and where the page is.
    fn with_page(ui: &mut Ui) -> (u32, Rect) {
        ui.model.go("https://a.org/");
        let k = ui.model.tab().key;
        draw(ui, &mut Vec::new());
        ui.engine_says(&format!("paint 0 {k} 0 0 10 10"));
        draw(ui, &mut Vec::new());
        (k, ui.web.places[0].unwrap().1)
    }

    #[test]
    fn two_fingers_on_a_page_are_two() {
        let (mut ui, _) = start();
        let (k, r) = with_page(&mut ui);
        let go = |ui: &mut Ui, id, what, x, y| {
            ui.pointer(false, id);
            match what {
                0 => ui.down(r.x + x, r.y + y, 0),
                1 => ui.moved(r.x + x, r.y + y, 0),
                2 => ui.up(0),
                _ => ui.dropped(),
            }
        };
        go(&mut ui, 1, 0, 300, 300);
        go(&mut ui, 2, 0, 500, 300);
        go(&mut ui, 1, 1, 200, 300); // (sideways, but no swipe: there are two)
        go(&mut ui, 2, 1, 600, 300);
        go(&mut ui, 1, 2, 0, 0);
        go(&mut ui, 2, 1, 700, 300);
        go(&mut ui, 2, 3, 0, 0);
        go(&mut ui, 2, 1, 1, 1);
        let want = ["0 300 300 1", "0 500 300 2", "1 200 300 1", "1 600 300 2", "2 200 300 1", "1 700 300 2", "3 700 300 2"];
        assert_eq!(ui.take_messages()[1..], want.map(|w| format!("touch {k} {w}")));
        assert!(!ui.model.tab().url().is_empty());
    }

    #[test]
    fn a_swipe_on_a_page_goes_back_if_the_page_has_no_use_for_it() {
        for (free, far, back) in [(1, 300, true), (0, 300, false), (1, 100, false)] {
            let (mut ui, _) = start();
            let (k, r) = with_page(&mut ui);
            let (x, y) = (r.x + 400, r.y + 300);
            ui.down(x, y, 0);
            ui.moved(x + 40, y + 3, 10);
            assert_eq!(ui.take_messages().last(), Some(&format!("side {k} 1 400 300")));
            ui.engine_says(&format!("side {k} {free}"));
            ui.moved(x + far, y + 5, 20);
            assert_eq!(ui.take_messages(), [if free == 1 { format!("touch {k} 3 440 303 0") } else { format!("touch {k} 1 {} 305 0", 400 + far) }]);
            ui.up(30);
            assert_eq!(ui.model.tab().url().is_empty(), back, "free {free}, {far} far");
        }
        // Up and down, or with nothing to go forward to, the page isn't even asked.
        let (mut ui, _) = start();
        let (_, r) = with_page(&mut ui);
        for (dx, dy) in [(5, 60), (-80, 0)] {
            ui.down(r.x + 400, r.y + 300, 0);
            ui.moved(r.x + 400 + dx, r.y + 300 + dy, 10);
            ui.up(20);
        }
        assert!(!ui.take_messages().iter().any(|m| m.starts_with("side")));
    }

    #[test]
    fn two_fingers_sideways_on_a_touchpad_go_back_once() {
        for free in [1, 0] {
            let (mut ui, _) = start();
            let (k, r) = with_page(&mut ui);
            let (x, y) = (r.x + 40, r.y + 30);
            ui.pan(x, y, -1, 0);
            assert_eq!(ui.take_messages(), [format!("wheel {k} 40 30 0 -1"), format!("side {k} 1 40 30")]);
            ui.engine_says(&format!("side {k} {free}"));
            (1..5).for_each(|i| ui.pan(x, y, -1, i * 20));
            assert!(!ui.model.tab().url().is_empty());
            (5..20).for_each(|i| ui.pan(x, y, -1, i * 20));
            assert_eq!(ui.model.tab().url().is_empty(), free == 1);
            assert_eq!(ui.take_messages().iter().filter(|m| m.starts_with("wheel")).count(), if free == 1 { 0 } else { 19 });
            assert!(ui.tick(400) && !ui.tick(1000));
        }
    }

    #[test]
    fn the_mouse_is_a_mouse_to_a_page() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        let k = ui.model.tab().key;
        draw(&mut ui, &mut px);
        let r = ui.web.places[0].unwrap().1;
        ui.hover(r.x + 5, r.y + 6);
        ui.hover(r.x + 7, r.y + 8);
        assert_eq!(ui.take_messages(), [format!("mouse {k} 0 7 8")]);
        ui.pointer(true, 15);
        ui.down(r.x + 7, r.y + 8, 0);
        ui.moved(r.x + 9, r.y + 8, 5);
        ui.up(10);
        assert_eq!(ui.take_messages(), [format!("focus {k} 1"), format!("mouse {k} 1 7 8"), format!("mouse {k} 0 9 8"), format!("mouse {k} 2 9 8")]);
        ui.hover(r.x + 9, r.y - 1);
        ui.hover(r.x + 9, r.y - 2);
        assert_eq!(ui.take_messages(), [format!("mouse {k} 3 0 0")]);
        ui.pointer(false, 0);
        ui.down(r.x + 60, r.y + 8, 20);
        ui.up(30);
        assert_eq!(ui.take_messages(), [format!("focus {k} 1"), format!("touch {k} 0 60 8 0"), format!("touch {k} 2 60 8 0")]);
    }

    #[test]
    fn questions_are_answered() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.go("https://a.org/");
        draw(&mut ui, &mut px);
        let k = ui.model.tab().key;
        ui.engine_says(&format!("ask 1 {k} 3 my file.zip"));
        ui.engine_says(&format!("ask 2 {k} 0 hello there"));
        assert_eq!(ui.keep(), 3, "a question");
        draw(&mut ui, &mut px);
        ui.act(Act::Note(true));
        ui.act(Act::Note(true));
        assert_eq!(ui.take_messages(), ["answer 1 1", "answer 2 1"]);
        assert_eq!(ui.keep(), 0);
        ui.engine_says("saving 7 1 40 0 40 100 my file.zip");
        assert_eq!(ui.keep(), 2, "a file being saved");
        ui.engine_says("saving 7 1 100 0 100 100 my file.zip");
        assert_eq!(ui.keep(), 0);
        // Typed in a page: kept until another one loads.
        ui.engine_says(&format!("state {k} 0 0 0"));
        ui.engine_says(&format!("url {k} https://a.org/form"));
        ui.web.focus = Some(k);
        assert!(ui.page_key(Key::Left) && ui.keep() == 0);
        assert!(ui.page_key(Key::Char('x')) && ui.keep() == 1);
        ui.engine_says(&format!("url {k} https://a.org/form?page=2"));
        assert_eq!(ui.keep(), 1, "the page changed its address by itself");
        ui.engine_says(&format!("state {k} 1 0 0"));
        ui.engine_says(&format!("url {k} https://a.org/sent"));
        assert_eq!(ui.keep(), 0);
        ui.take_messages();
        assert_eq!((ui.web.notes.len(), ui.take_saved()), (1, alloc::vec![(1, "my file.zip".to_string())]));
        for odd in ["", "paint", "paint 9 9 9", "url", "state 1", "ask", "ask 1", "saving", "nonsense 4 5"] {
            ui.engine_says(odd);
        }
        draw(&mut ui, &mut px);
    }

    #[test]
    fn private_tabs_have_a_store_of_their_own_and_leave_no_rules() {
        let (mut ui, _) = start();
        let mut px = Vec::new();
        ui.model.open_private("https://p.org/");
        let k = ui.model.tab().key;
        let m = draw(&mut ui, &mut px);
        assert_eq!(m[..2], ["site p.org 1 1 1 0 0 0 1".to_string(), format!("private {k} https://p.org/")]);
        assert_eq!(ui.keep(), 1);
        ui.engine_says(&format!("open {k} https://q.org/"));
        assert!(ui.model.tab().private, "a private page's link");
        let q = ui.model.current();
        ui.act(Act::Set(Set::Scripts));
        let m = draw(&mut ui, &mut px);
        assert_eq!(m[0], "site q.org 1 0 1 0 0 0 1");
        assert!(!ui.model.save().contains(".org"));
        ui.act(Act::NewTab);
        assert!(!ui.model.tab().private);
        ui.act(Act::CloseTab(q));
        assert!(draw(&mut ui, &mut px).iter().all(|m| m != "bare"));
        ui.act(Act::CloseTab(ui.model.tabs.iter().position(|t| t.private).unwrap()));
        assert_eq!(draw(&mut ui, &mut px).last().unwrap(), "bare");
        assert!(ui.model.sites.is_empty() && ui.model.closed.is_empty());
        // In a normal tab the same site is told anew, for the store that is kept.
        ui.model.go("https://q.org/");
        ui.redraw();
        assert_eq!(draw(&mut ui, &mut px)[0], "site q.org 1 1 1 0 0 0 0");
        ui.act(Act::NewTab);
        let old = ui.model.tabs.iter().position(|t| t.url() == "https://q.org/").unwrap();
        ui.act(Act::CloseTab(old));
        ui.key(Key::CtrlShift('T'));
        assert_eq!(ui.model.tab().url(), "https://q.org/");
    }
}
