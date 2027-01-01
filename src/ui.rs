//! The window: where everything goes, what a touch or key does.

use crate::bookmarks::{Over, Shelf};
use crate::canvas::{Canvas, Fonts, Icon, Rect, mix, rect};
use crate::field::{Clip, Edit, Field, To, edit};
use crate::model::{self, ACCENTS, Layout, Model, WORKSPACES};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use crate::web::{Web, is_web};

/// What a tap on something does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Tab(usize),
    CloseTab(usize),
    NewTab,
    Space(u8),
    Back,
    Forward,
    Reload,
    Address,
    Shield,
    Mark,
    Split,
    Reader,
    Tune,
    /// A bookmark: open it, in a new tab, or its row in the panel.
    Open(u32),
    OpenNew(u32),
    Row(u32),
    /// A bookmark folder: its list, or all in it in tabs.
    Folder(u32),
    OpenAll(u32),
    /// The bookmarks in the panel: a folder's, one to edit, and what else there is to do.
    Marks(u32),
    Edit(u32),
    MarkTools,
    Remove(u32),
    Undo,
    /// Choose the bookmark's folder; that one.
    Pick,
    Put(u32),
    SaveHtml,
    File(usize),
    /// Type in a box.
    Write(Writing),
    CloseOver,
    /// Customise's pages: 0 main, 1 toolbar buttons, 2 start page, 3 swipes and shortcuts.
    Page(u8),
    Set(Set),
    Key(char),
    Shift,
    Symbols,
    Delete,
    Enter,
    HideKeys,
    /// A suggested word.
    Offer(usize),
    /// The address that isn't encrypted: open it, or stay.
    Insecure(bool),
    /// Answers what the bar under the page asks.
    Note(bool),
    /// The list of what was blocked on the page (blocked.rs), or back from it.
    Blocked(bool),
    /// The menu behind the three dots.
    Menu,
    NewPrivate,
    /// Open the tab closed last again.
    Reopen,
    /// The pages visited; one of them, in a new tab, or off the list; and clearing them.
    History,
    Visit(u32),
    DropVisit(u32),
    ClearPage,
    Clear(u8),
    /// The files saved; one of them: open it, show it in Files, wait or go on, away with it.
    Downloads,
    OpenLoad(u32),
    ShowLoad(u32),
    LoadAgain(u32),
    DropLoad(u32),
    ClearLoads,
    /// Find in page: open the box or close it; the next place or the one before.
    Find(bool),
    FindNext(bool),
    /// From the menu of what is under the finger (menus.rs).
    Picked(crate::menus::Pick),
    /// Saved passwords (keys.rs): the panel; unlock it; one's row, its password, its name (true)
    /// or password copied, its site, away with it.
    Keys,
    SeeKeys,
    KeyRow(u32),
    ShowKey,
    CopyKey(bool),
    GoToKey,
    DropKey,
    LockKeys,
    NewMaster,
    /// The unlock box: go on, by Face ID (true) or the master password, "Forgot it?".
    UnlockGo,
    UnlockOther(bool),
    Forgot,
    StartAgain,
    /// Under a page's field: that one.
    FillIn(u32),
    /// The bar that asks: 0 not now, 1 never, 2 save.
    KeepLogin(u8),
    /// Takes the tap, does nothing (the background of a panel).
    Nothing,
}

/// What is being typed (`Ui::typing`): the address, a bookmark's name or address, what to
/// look for, a new folder's name.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Writing {
    Address,
    Name(u32),
    Url(u32),
    Search,
    Folder,
    SearchPast,
    Find,
    SearchKeys,
    /// The master password, the same again, the PIN, the master password until now.
    Master,
    Again,
    Pin,
    Old,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Set {
    Layout(Layout),
    Accent(u8),
    Look(u8),
    Compact,
    Glass,
    Wall(u8),
    Tiles,
    Cards,
    Engine,
    Swipe,
    Tell,
    SkipAds,
    Button(u8),
    Bar,
    Level(u8),
    Scripts,
    Secure,
    Dark,
    Zoom(i8),
    Camera,
    Forget,
    OfferKeys,
    LockKeys,
    NeverKeys,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    None,
    Site,
    /// What was blocked on the page.
    Blocked,
    Customise(u8),
    Marks(u32),
    EditMark(u32),
    MarkTools,
    History,
    ClearHistory,
    Downloads,
    Keys,
    NewMaster,
}

/// Keys that aren't characters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(char),
    /// Ctrl and a letter ('A' to 'Z').
    Ctrl(char),
    CtrlShift(char),
    Enter,
    Backspace,
    Escape,
    Left,
    Right,
    Up,
    Down,
    /// Ctrl or Shift (`field::CTRL`, `SHIFT`) with an arrow, Home, Delete...: its USB code.
    Edit(u8, u8),
}

/// What was copied from the address bar, until the window hands it to the desktop. (Ctrl+V
/// comes as if typed.)
struct Copied<'a>(&'a mut Option<String>);

impl Clip for Copied<'_> {
    fn get(&mut self) -> Option<String> {
        None
    }
    fn set(&mut self, t: &str) {
        *self.0 = Some(t.to_string());
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Area {
    Page,
    Panel,
    Side,
    Over,
}

/// A finger on the window.
#[derive(Clone, Copy)]
struct Press {
    act: Option<Act>,
    area: Option<Area>,
    from: (i32, i32),
    last: (i32, i32),
    at: u64,
    /// When it last moved, and how fast (pixels a second, up or down).
    moved: u64,
    speed: f32,
    dragging: bool,
    held: bool,
}

pub struct Colors {
    pub strip: u32,
    pub bar: u32,
    pub panel: u32,
    pub card: u32,
    pub field: u32,
    pub on: u32,
    pub text: u32,
    pub dim: u32,
    pub rule: u32,
    pub accent: u32,
}

pub struct Ui {
    pub model: Model,
    pub web: Web,
    /// (Taken out while drawing.)
    fonts: Option<Fonts>,
    pub(crate) w: i32,
    pub(crate) h: i32,
    /// Height of the title strip, and how much of its left the window's lights take.
    pub(crate) strip: i32,
    lights: i32,
    /// The last tab was closed: the window goes too.
    pub quit: bool,
    /// Text size asked for in Settings (1000 = as designed for the Surface's screen).
    pub(crate) scale: i32,
    /// What is being typed, and where.
    pub(crate) typing: Option<Field>,
    pub(crate) writing: Writing,
    pub(crate) shelf: Shelf,
    pub(crate) past: crate::past::Past,
    pub(crate) loads: crate::loads::Loads,
    pub(crate) keys: crate::keys::Keys,
    pub(crate) seek: Option<crate::seek::Seek>,
    /// The place in the page kept inside is to be scrolled to.
    pub(crate) seek_show: bool,
    /// Where the page in front was drawn last.
    pub(crate) page_at: Option<Rect>,
    pub(crate) over: Over,
    pub(crate) over_h: i32,
    pub(crate) over_scroll: i32,
    pub(crate) draw_again: bool,
    pub(crate) spot: crate::menus::Spot,
    pub(crate) paste: bool,
    pub(crate) copied: Option<String>,
    pub(crate) panel: Panel,
    /// Suggestions over the keys on the screen, and what the person wants of them (words.rs).
    pub(crate) words: words::Helper<'static>,
    pub(crate) wants: u8,
    pub(crate) split: bool,
    pub(crate) reader: bool,
    shift: bool,
    symbols: bool,
    /// A real keyboard is in use: no on-screen keys.
    pub keyboard: bool,
    /// Hour (0 to 23) and the date line of the start page.
    pub hour: u8,
    /// Seconds since 1601 by the clock on the wall.
    pub now: u64,
    system_dark: bool,
    pub date: String,
    pub(crate) hits: Vec<(Rect, Act)>,
    /// Buttons that can't be used now: they still have a name.
    idle: Vec<(Rect, Act)>,
    pub(crate) areas: Vec<(Rect, Area)>,
    press: Option<Press>,
    /// Where the finger is (or was).
    pub(crate) finger: (i32, i32),
    /// The finger the event is about, or the mouse; and the one `press` is about.
    id: u8,
    mouse: bool,
    pressing: u8,
    /// Where the only finger on a page went down, until it is clear what it does.
    lone: Option<(i32, i32)>,
    slide: Option<Slide>,
    pan: Option<Pan>,
    pub(crate) zoom: crate::zoom::Zoom,
    pub(crate) popup: Option<crate::blocked::Popup>,
    fling: Option<(Area, f32, u64)>,
    pub(crate) panel_scroll: i32,
    side_scroll: i32,
    /// How far each area can scroll (as `Area`).
    pub(crate) limit: [i32; 4],
    pub(crate) dirty: bool,
    save: bool,
    /// The part of the strip the browser uses; the rest drags the window.
    pub strip_used: (i32, i32),
}

const HOLD_MS: u64 = 550;

/// Two fingers on a touchpad going sideways: how many steps so far (left is negative, and
/// means back), when the last came, and what became of it.
struct Pan {
    page: u32,
    steps: i32,
    last: u64,
    state: Panning,
}

#[derive(PartialEq)]
enum Panning {
    /// The page was asked; it has no use for it; it has, or it is done.
    Asked,
    Ours,
    Over,
}

/// Steps that make a swipe, and the pause that ends one.
const PAN_STEPS: i32 = 6;
const PAN_MS: u64 = 350;

/// A finger that moves sideways over a page, to go back or forward.
struct Slide {
    page: u32,
    id: u8,
    from: (i32, i32),
    right: bool,
    /// The page has no use for it: it is ours. (Until then the page gets it too.)
    ours: bool,
}

impl Ui {
    pub fn new(saved: &str) -> Ui {
        Ui {
            model: Model::load(saved),
            web: Web::default(),
            fonts: Some(Fonts::new()),
            w: 1,
            h: 1,
            strip: 60,
            lights: 0,
            quit: false,
            scale: 1000,
            typing: None,
            writing: Writing::Address,
            shelf: Shelf::default(),
            past: Default::default(),
            loads: Default::default(),
            keys: Default::default(),
            seek: None,
            seek_show: false,
            page_at: None,
            over: Over::None,
            over_h: 0,
            over_scroll: 0,
            draw_again: false,
            spot: Default::default(),
            paste: false,
            id: 0,
            mouse: false,
            pressing: 0,
            lone: None,
            slide: None,
            pan: None,
            zoom: Default::default(),
            popup: None,
            copied: None,
            panel: Panel::None,
            words: words::Helper::default(),
            wants: 0,
            split: false,
            reader: false,
            shift: false,
            symbols: false,
            keyboard: false,
            hour: 12,
            now: 0,
            system_dark: true,
            date: String::new(),
            hits: Vec::new(),
            idle: Vec::new(),
            areas: Vec::new(),
            press: None,
            finger: (0, 0),
            fling: None,
            panel_scroll: 0,
            side_scroll: 0,
            limit: [0; 4],
            dirty: true,
            save: false,
            strip_used: (0, 0),
        }
    }

    /// The window is `w` x `h`, its top `strip` rows being the title bar with the
    /// window's lights in the first `lights` pixels (0: full screen, no lights).
    pub fn resize(&mut self, w: i32, h: i32, strip: i32, lights: i32, scale: i32) {
        let now = (w, h, strip, lights, scale);
        if now != (self.w, self.h, self.strip, self.lights, self.scale) {
            (self.w, self.h, self.strip, self.lights, self.scale) = now;
            self.dirty = true;
        }
    }

    /// A length on the design's 1200-line screen, at the chosen size.
    pub(crate) fn s(&self, v: i32) -> i32 {
        let k = if self.model.compact { 86 } else { 100 };
        (v * self.scale * k + 50_000) / 100_000
    }

    /// The tab in front is a private one: the whole window shows it.
    fn private(&self) -> bool {
        self.model.tab().private
    }

    pub fn is_dark(&self) -> bool {
        if self.private() {
            return true;
        }
        match self.model.look {
            0 => false,
            1 => true,
            _ => self.system_dark,
        }
    }

    pub(crate) fn colors(&self) -> Colors {
        let accent = ACCENTS[self.model.accent as usize];
        if self.private() {
            return Colors { strip: 0x2B2145, bar: 0x231A3A, panel: 0x1D1531, card: 0x2C2247, field: 0x41345F, on: 0x57477D, text: 0xEEEAF7, dim: 0xB3A8CC, rule: 0x3E3260, accent: 0x8B5CF6 };
        }
        if self.is_dark() {
            Colors { strip: 0x262A33, bar: 0x1C2029, panel: 0x181C25, card: 0x232833, field: 0x363C49, on: 0x4A5160, text: 0xE9EBF0, dim: 0xA6ADBC, rule: 0x333947, accent }
        } else {
            Colors { strip: 0xDFE2EA, bar: 0xF1F2F6, panel: 0xE9EBF1, card: 0xFFFFFF, field: 0xDFE2EA, on: 0xFFFFFF, text: 0x1C1F26, dim: 0x626A7A, rule: 0xE1E4EB, accent }
        }
    }

    /// Something to draw since the last `draw`?
    pub fn dirty(&self) -> bool {
        self.dirty || !self.web.fresh.is_empty()
    }

    /// Draw everything again at the next `draw` (the picture was lost or resized).
    pub fn redraw(&mut self) {
        self.dirty = true;
    }

    /// The hour and the date line; draws again only when they show something new.
    pub fn set_clock(&mut self, now: u64) {
        self.now = now;
        let (hour, date) = crate::clock::now(now);
        if (self.hour, &self.date) != (hour, &date) {
            (self.hour, self.date) = (hour, date);
            self.dirty = true;
        }
    }

    /// Whether the rest of Zarus OS is dark: "Auto" looks like it.
    pub fn set_system_dark(&mut self, dark: bool) {
        self.dirty |= self.system_dark != dark;
        self.system_dark = dark;
    }

    pub fn set_keyboard(&mut self, on: bool) {
        self.dirty |= self.keyboard != on && (self.typing.is_some() || self.page_wants_keys());
        self.keyboard = on;
    }

    /// The settings and tabs to write down, when they changed.
    pub fn take_save(&mut self) -> Option<String> {
        core::mem::take(&mut self.save).then(|| self.model.save())
    }

    /// Text for the desktop's clipboard.
    pub fn take_copied(&mut self) -> Option<String> {
        self.copied.take()
    }

    pub(crate) fn changed(&mut self) {
        self.dirty = true;
        self.save = true;
    }

    fn keys_shown(&self) -> bool {
        (self.typing.is_some() || self.page_wants_keys()) && !self.keyboard
    }

    // ---- Drawing -------------------------------------------------------------------------

    /// Draw what changed: `px` still holds the last picture, unless `redraw` was called.
    /// Returns the part with something new when that is only a page's, None for all.
    pub fn draw(&mut self, px: &mut [u32]) -> Option<Rect> {
        let mut fonts = self.fonts.take().unwrap_or_default();
        let all = rect(0, 0, self.w, self.h);
        let mut c = Canvas { px, w: self.w, h: self.h, clip: all, fonts: &mut fonts };
        // (New parts of the page would cover a swipe's arrow, or a box over it.)
        let part = if self.dirty || (self.slid().is_some() || self.over != Over::None) && !self.web.fresh.is_empty() {
            self.dirty = false;
            self.draw_again = true;
            while core::mem::take(&mut self.draw_again) {
                self.hits.clear();
                self.idle.clear();
                self.areas.clear();
                self.web.fresh.clear();
                self.draw_all(&mut c);
            }
            if self.slid().is_some() {
                let k = self.colors();
                self.draw_slid(&mut c, &k);
            }
            None
        } else {
            Some(self.draw_fresh(&mut c))
        };
        self.fonts = Some(fonts);
        part
    }

    fn draw_all(&mut self, c: &mut Canvas) {
        if self.full() {
            let all = rect(0, 0, self.w, self.h);
            self.strip_used = (0, 0);
            self.web.places = [None; 2];
            return self.draw_page(c, all, all, self.model.current(), true);
        }
        let k = self.colors();
        let bar_h = self.s(76);
        let offers_h = self.offers_h();
        let keys_h = if self.keys_shown() { (self.s(330)).min(self.h / 2) + offers_h } else { 0 };
        let below = self.h - keys_h;
        let layout = self.model.layout;
        // The page reaches under the glass toolbar.
        let bar = match layout {
            Layout::Top => rect(0, self.strip, self.w, bar_h),
            Layout::Side => rect(0, 0, self.w, self.strip),
            Layout::Bottom => rect(0, below - bar_h, self.w, bar_h),
        };
        let side_w = if layout == Layout::Side { self.s(300).min(self.w / 3) } else { 0 };
        let body = match layout {
            Layout::Top => rect(0, bar.bottom(), self.w, below - bar.bottom()),
            Layout::Side => rect(side_w, self.strip, self.w - side_w, below - self.strip),
            Layout::Bottom => rect(0, self.strip, self.w, bar.y - self.strip),
        };
        // The bookmarks bar, over the page.
        let marks_h = if self.model.bar { self.s(56) } else { 0 };
        let marks = rect(body.x, body.y, body.w, if body.h > 4 * marks_h { marks_h } else { 0 });
        let body = rect(body.x, body.y + marks.h, body.w, body.h - marks.h);
        let panel_w = if self.panel == Panel::None { 0 } else { self.s(460).min(self.w / 2) };
        let note_h = if self.web.notes.is_empty() { 0 } else { self.s(80).min(body.h / 2) };
        let page = rect(body.x, body.y, body.w - panel_w, body.h - note_h);
        let back = rect(0, self.strip, self.w, below - self.strip);
        self.draw_pages(c, page, back);
        let glass = self.model.glass;
        let cover = |c: &mut Canvas, r: Rect, col: u32| if glass { c.glass(r, col, 234) } else { c.fill(r, col) };
        if side_w > 0 {
            let r = rect(0, self.strip, side_w, below - self.strip);
            cover(c, r, k.panel);
            c.fill(rect(side_w - 1, r.y, 1, r.h), k.rule);
            self.draw_side(c, r, &k);
        }
        if panel_w > 0 {
            let r = rect(page.right(), body.y, panel_w, body.h);
            cover(c, r, k.panel);
            c.fill(rect(r.x, r.y, 1, r.h), k.rule);
            self.draw_panel(c, r, &k);
        }
        if let Some(r) = self.popup_place() {
            self.draw_popup(c, r, &k);
            self.hit(c, r, Act::Blocked(true));
        }
        if let Some(r) = self.seek_place() {
            self.draw_seek(c, r, &k);
            self.seek_hits(c, r);
        }
        if let Some(r) = self.login_place() {
            self.draw_logins(c, r, &k);
            self.login_hits(c, r);
        }
        if note_h > 0 {
            self.draw_note(c, rect(page.x, page.bottom(), page.w, note_h), &k);
        }
        if layout != Layout::Side {
            cover(c, bar, k.bar);
            self.draw_bar(c, bar.inset(0), &k);
            c.fill(rect(0, 0, self.w, self.strip), k.strip);
            let end = self.draw_tabs(c, &k);
            self.strip_used = (self.lights, end);
        } else {
            c.fill(rect(0, 0, self.w, self.strip), k.strip);
            // A little room on the right to drag the window by.
            let grip = if self.lights > 0 { self.s(56) } else { 0 };
            self.draw_bar(c, rect(self.lights, 0, self.w - self.lights - grip, self.strip), &k);
            self.strip_used = (self.lights, self.w - grip);
        }
        if marks.h > 0 {
            cover(c, marks, k.bar);
            self.draw_marks_bar(c, marks, &k);
        }
        self.draw_over(c, rect(body.x, body.y, body.w, (below - body.y).max(0)), &k);
        if keys_h > 0 {
            self.draw_keys(c, rect(0, below + offers_h, self.w, keys_h - offers_h), &k);
            if offers_h > 0 {
                self.draw_offers(c, rect(0, below, self.w, offers_h), &k);
            }
        }
    }

    pub(crate) fn hit(&mut self, c: &Canvas, r: Rect, a: Act) {
        let r = r.and(c.clip);
        if r.w > 0 && r.h > 0 {
            self.hits.push((r, a));
        }
    }

    /// What is under a finger that hasn't started a scroll looks pressed.
    pub(crate) fn pressed(&self, a: Act) -> bool {
        self.press.is_some_and(|p| p.act == Some(a) && !p.dragging)
    }

    /// The icons' names, for the pointer resting on one: a line "x y w h name" each. Only
    /// what a tap there would reach.
    pub fn tips(&self) -> String {
        let mut s = String::new();
        for (&(r, a), idle) in self.hits.iter().map(|h| (h, false)).chain(self.idle.iter().map(|h| (h, true))) {
            let Some(t) = self.tip(a) else { continue };
            if self.find(r.x + r.w / 2, r.y + r.h / 2) == (!idle).then_some(a) {
                s.push_str(&format!("{} {} {} {} {t}\n", r.x, r.y, r.w, r.h));
            }
        }
        s
    }

    /// What an icon is for; None for what says so itself.
    fn tip(&self, a: Act) -> Option<&'static str> {
        Some(match a {
            Act::Back => "Back",
            Act::Forward => "Forward",
            Act::Reload if self.front_page().is_some_and(|p| p.loading) => "Stop loading",
            Act::Reload => "Reload",
            Act::Tune => "Customise",
            Act::Reader if self.is_reading() => "Leave reading view",
            Act::Reader => "Reading view",
            Act::Split => "Two tabs side by side",
            Act::Mark if self.model.marks.at(self.model.tab().url()).is_some() => "Edit bookmark",
            Act::Mark => "Bookmark",
            Act::Marks(0) => "All bookmarks",
            Act::Marks(_) => "Back",
            Act::Edit(_) => "Edit",
            Act::MarkTools => "More",
            Act::Write(Writing::Folder) if matches!(self.panel, Panel::Marks(_)) => "New folder",
            Act::Shield => "Site protection",
            Act::NewTab => "New tab",
            Act::CloseTab(_) => "Close tab",
            Act::Page(0) | Act::Blocked(false) => "Back",
            Act::Menu => "Menu",
            Act::DropVisit(_) => "Remove from history",
            Act::ShowLoad(_) => "Show in Files",
            Act::LoadAgain(id) => match self.loads.list.iter().find(|l| l.id == id).map(|l| (l.n.is_some(), l.waits())) {
                Some((true, false)) => "Pause",
                Some((true, true)) => "Go on",
                _ => "Try again",
            },
            Act::DropLoad(id) if self.loads.running().any(|l| l.id == id) => "Stop",
            Act::DropLoad(_) => "Remove from the list",
            Act::History if self.panel == Panel::ClearHistory => "Back",
            Act::Keys if self.panel == Panel::NewMaster => "Back",
            Act::ShowKey => "Show or hide the password",
            Act::CopyKey(true) => "Copy the name",
            Act::CopyKey(false) => "Copy the password",
            Act::FindNext(true) => "Next",
            Act::FindNext(false) => "Previous",
            Act::Find(false) => "Close",
            Act::Set(Set::Zoom(n)) if n > 0 => "Larger text",
            Act::Set(Set::Zoom(_)) => "Smaller text",
            _ => return None,
        })
    }

    fn button(&mut self, c: &mut Canvas, r: Rect, i: Icon, a: Act, on: bool, live: bool, k: &Colors) {
        let pressed = live && self.pressed(a);
        let b = r.inset(self.s(3));
        if on {
            c.round(b, self.s(13), k.accent);
        } else if pressed {
            c.round(b, self.s(13), k.on);
        }
        let ink = if on { 0xFFFFFF } else if live { k.text } else { mix(k.bar, k.dim, 150) };
        c.icon(b, i, self.s(29), ink);
        if live {
            self.hit(c, r, a);
        } else {
            self.idle.push((r.and(c.clip), a));
        }
    }

    fn draw_bar(&mut self, c: &mut Canvas, r: Rect, k: &Colors) {
        let bh = self.s(60).min(r.h);
        let y = r.y + (r.h - bh) / 2;
        let t = self.model.tab();
        let url = t.url().to_string();
        let web = !url.is_empty();
        let live = self.front_page();
        let (back, fwd) = (self.can_go(true), self.can_go(false));
        let again = if live.is_some_and(|p| p.loading) { Icon::Close } else { Icon::Reload };
        let mut x = r.x + self.s(8);
        for (i, a, live) in [(Icon::Back, Act::Back, back), (Icon::Forward, Act::Forward, fwd), (again, Act::Reload, web)] {
            self.button(c, rect(x, y, bh, bh), i, a, false, live, k);
            x += bh;
        }
        let mut end = r.right() - self.s(8);
        let (panel, marked, buttons) = (self.panel, self.model.marks.at(&url).is_some(), self.model.buttons);
        self.button(c, rect(end - bh, y, bh, bh), Icon::More, Act::Menu, self.over == Over::Menu, true, k);
        end -= bh;
        self.button(c, rect(end - bh, y, bh, bh), Icon::Tune, Act::Tune, matches!(panel, Panel::Customise(_)), true, k);
        end -= bh;
        for (bit, i, a, on, live) in [
            (2, Icon::Reader, Act::Reader, self.is_reading(), web),
            (1, Icon::Split, Act::Split, self.split, self.model.shown().len() > 1),
            (0, Icon::Star, Act::Mark, marked, web),
            (3, Icon::Shield, Act::Shield, matches!(panel, Panel::Site | Panel::Blocked), web),
        ] {
            if buttons >> bit & 1 != 0 {
                let b = rect(end - bh, y, bh, bh);
                self.button(c, b, i, a, on, live, k);
                let n = if a == Act::Shield { self.front_page().map_or(0, |p| p.blocked) } else { 0 };
                if n > 0 {
                    // How much was blocked, over the shield's corner.
                    let t = if n > 99 { String::from("99+") } else { format!("{n}") };
                    let w = c.fonts.width(&t, self.s(15), true) + self.s(12);
                    let r = rect(b.right() - w, b.y + self.s(4), w, self.s(22));
                    c.round(r, self.s(11), if on { 0xFFFFFF } else { k.accent });
                    c.centred(r, &t, self.s(15), true, if on { k.accent } else { 0xFFFFFF });
                }
                end -= bh;
            }
        }
        // The address.
        let f = rect(x + self.s(6), y + self.s(4), end - x - self.s(12), bh - self.s(8));
        if f.w < self.s(80) {
            return;
        }
        let rad = self.s(15);
        let size = self.s(24);
        let typing = self.typing.is_some() && self.writing == Writing::Address;
        if typing {
            c.ring(f, rad, self.s(2).max(2), k.accent, k.field);
        } else {
            c.round(f, rad, k.field);
        }
        self.hit(c, f, Act::Address);
        let secure = url.starts_with("https://") && self.front_page().is_some_and(|p| p.is_here());
        let icon = if typing || !web { Icon::Find } else if secure { Icon::Lock } else { Icon::Globe };
        c.icon(rect(f.x + self.s(8), f.y, self.s(34), f.h), icon, self.s(26), k.dim);
        let tr = rect(f.x + self.s(50), f.y, f.w - self.s(66), f.h);
        if typing {
            self.draw_typed(c, tr, size, "Search or enter address", k);
        } else if web {
            let shown = url.strip_prefix("https://").unwrap_or(&url);
            c.line(tr, shown.strip_suffix('/').unwrap_or(shown), size, false, k.text);
        } else {
            c.line(tr, "Search or enter address", size, false, k.dim);
        }
    }

    /// What is being typed, with its caret (`hint` while there is nothing).
    pub(crate) fn draw_typed(&self, c: &mut Canvas, tr: Rect, size: i32, hint: &str, k: &Colors) {
        let Some((mut t, mut caret, mut sel)) = self.typing.as_ref().map(|f| (String::from(&**f), f.at(), f.selected())) else { return };
        if self.writing.is_secret() {
            let dots = |at: usize| t[..at].chars().count() * '•'.len_utf8();
            (caret, sel) = (dots(caret), dots(sel.start)..dots(sel.end));
            let n = t.chars().count();
            crate::keys::erase(&mut t);
            t = "•".repeat(n);
        }
        let was = c.clip;
        c.clip = tr.and(was);
        // Keep the caret in sight.
        let at = c.fonts.width(&t[..caret], size, false);
        let x = tr.x - (at - tr.w + self.s(8)).max(0);
        let ty = tr.y + (tr.h - size * 6 / 5) / 2;
        if t.is_empty() {
            c.line(rect(tr.x + self.s(5), tr.y, tr.w - self.s(5), tr.h), hint, size, false, k.dim);
        } else {
            if !sel.is_empty() {
                let (a, b) = (c.fonts.width(&t[..sel.start], size, false), c.fonts.width(&t[..sel.end], size, false));
                c.wash(rect(x + a, ty, b - a, size * 6 / 5 + self.s(4)), k.accent, 110);
            }
            c.text(x, ty, &t, size, false, k.text);
        }
        if t.is_empty() || sel != (0..t.len()) {
            c.fill(rect(x + at, ty, self.s(2).max(2), size * 6 / 5 + self.s(2)), k.accent);
        }
        c.clip = was;
    }

    /// The colour of a site's little square.
    pub(crate) fn site_color(url: &str) -> u32 {
        const C: [u32; 7] = [0xE79A5B, 0xD3573F, 0x3FA7E0, 0x3B82F6, 0x8B5CF6, 0x2FA968, 0xC2557F];
        if url.is_empty() {
            return 0x8A7BFF;
        }
        let n = model::host(url).bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        C[(n >> 3) as usize % C.len()]
    }

    /// One tab (in the strip or the side list).
    fn tab(&mut self, c: &mut Canvas, r: Rect, i: usize, k: &Colors) {
        let on = self.model.current() == i;
        let t = self.model.tabs[i].clone();
        if on || self.pressed(Act::Tab(i)) {
            c.round(r, self.s(13), k.on);
        }
        self.hit(c, r, Act::Tab(i));
        let f = self.s(24);
        let icon = rect(r.x + self.s(14), r.y + (r.h - f) / 2, f, f);
        if t.private {
            c.icon(icon.inset(-self.s(3)), Icon::Mask, self.s(27), 0xB79CFF);
        } else {
            c.round(icon, self.s(7), Self::site_color(t.url()));
        }
        let letter = model::title_of(t.url()).chars().next().unwrap_or(' ').to_uppercase().next().unwrap_or(' ');
        let mut b = [0; 4];
        if !t.url().is_empty() && !t.private {
            c.centred(icon, letter.encode_utf8(&mut b), self.s(16), true, 0xFFFFFF);
        }
        let cw = if on && !t.pinned { r.h.min(self.s(46)) } else { self.s(10) };
        let tr = rect(icon.right() + self.s(10), r.y, r.right() - icon.right() - self.s(10) - cw, r.h);
        if tr.w > self.s(20) {
            c.line(tr, &self.title(i), self.s(21), on, if on { k.text } else { k.dim });
        }
        if on && !t.pinned {
            let x = rect(r.right() - cw, r.y, cw, r.h);
            c.icon(x, Icon::Close, self.s(22), k.dim);
            // (More than the cross for a finger, and up to the window's edge.)
            let wide = self.s(68).min(r.w / 2).max(cw);
            self.hit(c, rect(r.right() - wide, r.y - self.s(6), wide + self.s(4), r.h + self.s(10)), Act::CloseTab(i));
        }
    }

    /// The tabs in the title strip. Returns where they end.
    fn draw_tabs(&mut self, c: &mut Canvas, k: &Colors) -> i32 {
        let order = self.model.shown();
        let gap = self.s(6);
        let th = (self.strip * 5 / 6).min(self.s(52));
        let y = (self.strip - th) / 2;
        let mut x = self.lights + gap;
        // The new-tab button, and something left to drag the window by.
        let room = self.w - x - th - if self.lights > 0 { self.s(80) } else { gap };
        let pinned = order.iter().filter(|&&i| self.model.tabs[i].pinned).count() as i32;
        let small = self.s(52);
        let loose = order.len() as i32 - pinned;
        let each = ((room - pinned * (small + gap)) / loose.max(1) - gap).clamp(self.s(52), self.s(270));
        for i in order {
            let w = if self.model.tabs[i].pinned { small } else { each };
            if x + w > self.w - th - gap {
                break; // (more tabs than fit: the rest are in the side list)
            }
            self.tab(c, rect(x, y, w, th), i, k);
            x += w + gap;
        }
        self.button(c, rect(x, y, th, th), Icon::Plus, Act::NewTab, false, true, k);
        x + th
    }

    fn draw_side(&mut self, c: &mut Canvas, r: Rect, k: &Colors) {
        self.areas.push((r, Area::Side));
        let was = c.clip;
        c.clip = r.and(was);
        let (m, rh) = (self.s(12), self.s(56));
        let top = r.y + self.s(14) - self.side_scroll;
        let mut y = top;
        let w = (r.w - 2 * m - 2 * self.s(6)) / 3;
        for (n, name) in WORKSPACES.iter().enumerate() {
            let b = rect(r.x + m + n as i32 * (w + self.s(6)), y, w, self.s(52));
            let on = self.model.space == n as u8;
            c.round(b, self.s(13), if on { k.accent } else { k.card });
            c.centred(b, name, self.s(20), on, if on { 0xFFFFFF } else { k.text });
            self.hit(c, b, Act::Space(n as u8));
        }
        y += self.s(62);
        let order = self.model.shown();
        let mut heading = None;
        for i in order {
            let p = self.model.tabs[i].pinned;
            if heading != Some(p) {
                heading = Some(p);
                c.text(r.x + m + self.s(8), y + self.s(8), if p { "Pinned" } else { "Tabs" }, self.s(19), false, k.dim);
                y += self.s(40);
            }
            self.tab(c, rect(r.x + m, y, r.w - 2 * m, rh), i, k);
            y += rh + self.s(4);
        }
        let b = rect(r.x + m, y, r.w - 2 * m, rh);
        if self.pressed(Act::NewTab) {
            c.round(b, self.s(13), k.on);
        }
        c.icon(rect(b.x + self.s(12), b.y, self.s(28), b.h), Icon::Plus, self.s(26), k.dim);
        c.line(rect(b.x + self.s(48), b.y, b.w - self.s(48), b.h), "New tab", self.s(21), false, k.dim);
        self.hit(c, b, Act::NewTab);
        y += rh + self.s(14);
        self.limit[2] = (y - top - r.h).max(0);
        c.clip = was;
    }

    fn draw_keys(&mut self, c: &mut Canvas, r: Rect, k: &Colors) {
        c.fill(r, k.strip);
        self.hits.push((r, Act::Nothing));
        let rows: [&str; 3] = if self.symbols { ["1234567890", "-_:;()&@\"'", "%+=?!#~"] } else { ["qwertyuiop", "asdfghjkl", "zxcvbnm"] };
        let g = self.s(8);
        let kh = (r.h - 5 * g) / 4;
        let kw = (r.w - 11 * g) / 10;
        let size = self.s(27);
        let keycap = |ui: &mut Ui, c: &mut Canvas, b: Rect, label: Result<&str, Icon>, a: Act, col: u32, ink: u32| {
            c.round(b, ui.s(11), if ui.pressed(a) { k.accent } else { col });
            match label {
                Ok(t) => c.centred(b, t, size, false, ink),
                Err(i) => c.icon(b, i, ui.s(30), ink),
            }
            // No gaps between keys for a finger to fall in.
            ui.hits.push((rect(b.x - g / 2, b.y - g / 2, b.w + g, b.h + g), a));
        };
        for (n, row) in rows.iter().enumerate() {
            let count = row.len() as i32;
            let mut x = r.x + (r.w - count * kw - (count - 1) * g) / 2;
            let y = r.y + g + n as i32 * (kh + g);
            if n == 2 {
                let side = x - r.x - 2 * g;
                if !self.symbols {
                    let (col, ink) = if self.shift { (k.accent, 0xFFFFFF) } else { (k.field, k.text) };
                    keycap(self, c, rect(r.x + g, y, side, kh), Err(Icon::Shift), Act::Shift, col, ink);
                }
                keycap(self, c, rect(r.right() - g - side, y, side, kh), Err(Icon::Delete), Act::Delete, k.field, k.text);
            }
            for ch in row.chars() {
                let ch = if self.shift { ch.to_ascii_uppercase() } else { ch };
                let mut b = [0; 4];
                keycap(self, c, rect(x, y, kw, kh), Ok(ch.encode_utf8(&mut b)), Act::Key(ch), k.card, k.text);
                x += kw + g;
            }
        }
        let y = r.y + g + 3 * (kh + g);
        let label = if self.symbols { "ABC" } else { "123" };
        let unit = |n: i32| r.x + g + n * (kw + g);
        keycap(self, c, rect(unit(0), y, kw * 3 / 2, kh), Ok(label), Act::Symbols, k.field, k.text);
        let hx = unit(0) + kw * 3 / 2 + g;
        keycap(self, c, rect(hx, y, kw, kh), Err(Icon::Hide), Act::HideKeys, k.field, k.text);
        keycap(self, c, rect(hx + kw + g, y, kw * 7 / 10, kh), Ok("/"), Act::Key('/'), k.card, k.text);
        let sx = hx + kw + g + kw * 7 / 10 + g;
        let gx = unit(8);
        let dx = gx - kw * 7 / 10 - g;
        keycap(self, c, rect(sx, y, dx - g - sx, kh), Ok("space"), Act::Key(' '), k.card, k.dim);
        keycap(self, c, rect(dx, y, kw * 7 / 10, kh), Ok("."), Act::Key('.'), k.card, k.text);
        keycap(self, c, rect(gx, y, r.right() - g - gx, kh), Ok(match self.writing {
            Writing::Find if self.typing.is_some() => "Next",
            w if self.typing.is_some() && w != Writing::Address => "Done",
            _ => "Go",
        }), Act::Enter, k.accent, 0xFFFFFF);
    }

    // ---- Touch ---------------------------------------------------------------------------

    pub(crate) fn find(&self, x: i32, y: i32) -> Option<Act> {
        // The last drawn is on top.
        self.hits.iter().rev().find(|(r, _)| r.has(x, y)).map(|h| h.1)
    }

    /// What the next `down`, `moved` or `up` is about: the mouse, or which finger.
    pub fn pointer(&mut self, mouse: bool, id: u8) {
        (self.mouse, self.id) = (mouse, id);
    }

    /// The mouse moves with no button held: the page under it knows.
    pub fn hover(&mut self, x: i32, y: i32) {
        let over = self.find(x, y).is_none();
        self.page_hover(over, x, y);
    }

    pub fn down(&mut self, x: i32, y: i32, now: u64) {
        if !self.mouse && self.zoom_down((self.id, x, y)) {
            self.lone = None;
            return;
        }
        if !self.web.fingers.is_empty() {
            self.lone = None;
            self.slide = self.slide.take().filter(|s| s.ours);
            self.page_down(self.id, self.mouse, x, y);
            return;
        }
        // (One finger at a time for the browser's own buttons and lists.)
        if self.press.is_some() || self.slide.is_some() {
            return;
        }
        self.finger = (x, y);
        let act = self.find(x, y);
        self.fling = None;
        if act.is_none() && (self.mouse || !self.at_edge(x)) && self.page_down(self.id, self.mouse, x, y) {
            self.lone = Some((x, y)).filter(|_| !self.mouse);
            // (The address bar lets go; the page has the finger.)
            self.stop_typing();
            return;
        }
        // A field, key or tab in the way of scrolling still scrolls when dragged.
        let area = self.areas.iter().rev().find(|(r, _)| r.has(x, y)).map(|a| a.1);
        self.pressing = self.id;
        self.press = Some(Press { act, area, from: (x, y), last: (x, y), at: now, moved: now, speed: 0.0, dragging: false, held: false });
        self.dirty = true;
    }

    /// Over a page from the web a swipe to go back or forward starts at the window's edge:
    /// elsewhere sideways movement is the page's.
    fn at_edge(&self, x: i32) -> bool {
        let m = self.s(26);
        self.model.swipe && (x < m || x >= self.w - m)
    }

    /// Is there a page to go back or forward to?
    pub(crate) fn can_go(&self, back: bool) -> bool {
        let (t, p) = (self.model.tab(), self.front_page());
        if back { t.at > 0 || p.is_some_and(|p| p.back) } else { t.at + 1 < t.trail.len() || p.is_some_and(|p| p.forward) }
    }

    /// The only finger on a page moved. Sideways, it may mean back or forward: the page is
    /// asked if it scrolls that way or does something of its own there.
    fn maybe_slide(&mut self, x: i32, y: i32) {
        let Some(from) = self.lone else { return };
        let (dx, dy) = (x - from.0, y - from.1);
        if dx.abs() + dy.abs() < self.s(14) {
            return;
        }
        self.lone = None;
        if self.full() {
            return self.zoom_drag(from, (self.id, x, y));
        }
        if !self.model.swipe || dx.abs() < 2 * dy.abs() || !self.can_go(dx > 0) {
            return;
        }
        if self.web.on.is_some_and(|o| o.0 == self.model.tab().key) {
            let page = self.page_asked_side(from, dx > 0);
            self.slide = page.map(|page| Slide { page, id: self.id, from, right: dx > 0, ours: false });
        }
    }

    /// The page's answer to that.
    pub(crate) fn side_free(&mut self, page: u32, free: bool) {
        if let Some(p) = self.pan.as_mut().filter(|p| p.page == page && p.state == Panning::Asked) {
            p.state = if free { Panning::Ours } else { Panning::Over };
            self.dirty = true;
            return self.pan_far();
        }
        let Some(s) = self.slide.take_if(|s| s.page == page && !s.ours) else { return };
        let Some(&(_, x, y)) = self.web.fingers.iter().find(|f| f.0 == s.id) else { return };
        if free && (x > s.from.0) == s.right && (x - s.from.0).abs() > 2 * (y - s.from.1).abs() {
            self.page_finger(s.id, 3, None);
            self.finger = (x, y);
            self.slide = Some(Slide { ours: true, ..s });
            self.dirty = true;
        }
    }

    /// How far the finger is on its way back (true) or forward, of 1000.
    fn slid(&self) -> Option<(bool, i32)> {
        if let Some(p) = self.pan.as_ref().filter(|p| p.state == Panning::Ours) {
            return Some((p.steps < 0, (p.steps.abs() * 1000 / PAN_STEPS).min(1000))).filter(|s| self.can_go(s.0));
        }
        let (right, dx) = match (&self.slide, &self.press) {
            (Some(s), _) if s.ours => (s.right, self.finger.0 - s.from.0),
            (_, Some(p)) if self.model.swipe && p.dragging && p.area == Some(Area::Page) => {
                let (dx, dy) = (p.last.0 - p.from.0, p.last.1 - p.from.1);
                if dx.abs() <= 2 * dy.abs() {
                    return None;
                }
                (dx > 0, dx)
            }
            _ => return None,
        };
        let far = if right { dx } else { -dx }.max(0);
        self.can_go(right).then(|| (right, (far * 1000 / self.s(150)).min(1000)))
    }

    /// The arrow that comes in from the side meanwhile; filled when letting go would do it.
    fn draw_slid(&mut self, c: &mut Canvas, k: &Colors) {
        let Some((right, far)) = self.slid() else { return };
        let (d, r) = (self.s(64), self.web.places[0].map_or(rect(0, self.strip, self.w, self.h - self.strip), |p| p.1));
        let x = if right { r.x - d + (d + self.s(20)) * far / 1000 } else { r.right() - (d + self.s(20)) * far / 1000 };
        let b = rect(x, r.y + (r.h - d) / 2, d, d);
        let old = core::mem::replace(&mut c.clip, r);
        let full = far == 1000;
        c.round(b, d / 2, k.rule);
        c.round(b.inset(self.s(2)), d / 2 - self.s(2), if full { k.accent } else { k.panel });
        c.icon(b, if right { Icon::Back } else { Icon::Forward }, self.s(30), if full { 0xFFFFFF } else { k.text });
        c.clip = old;
    }

    /// The fingers mean something else now (a gesture of the desktop's): nothing is tapped.
    pub fn dropped(&mut self) {
        self.shelf.lift = None;
        (self.lone, self.fling) = (None, None);
        self.zoom_up(self.id);
        self.page_finger(self.id, 3, None);
        if self.press.is_some() && self.pressing == self.id {
            self.press = None;
        }
        self.slide = self.slide.take().filter(|s| s.id != self.id);
        self.dirty = true;
    }

    pub(crate) fn scroll(&mut self, a: Area, by: i32) -> bool {
        let limit = self.limit[a as usize];
        let at = match a {
            Area::Page => &mut self.model.tab_mut().scroll,
            Area::Panel => &mut self.panel_scroll,
            Area::Side => &mut self.side_scroll,
            Area::Over => &mut self.over_scroll,
        };
        let to = (*at + by).clamp(0, limit);
        let moved = to != *at;
        *at = to;
        self.dirty |= moved;
        moved
    }

    pub fn moved(&mut self, x: i32, y: i32, now: u64) {
        let slop = self.s(14);
        if self.zoom_moved(self.id, x, y) {
            return;
        }
        if self.page_finger(self.id, 1, Some((x, y))) {
            return self.maybe_slide(x, y);
        }
        if self.slide.as_ref().is_some_and(|s| s.ours && s.id == self.id) {
            self.finger = (x, y);
            self.dirty = true;
            return;
        }
        if self.pressing != self.id {
            return;
        }
        self.finger = (x, y);
        if self.shelf.lift.is_some() {
            return self.carry(x, y);
        }
        let Some(p) = self.press.as_mut() else { return };
        if !p.dragging {
            if (x - p.from.0).abs() + (y - p.from.1).abs() < slop || p.held {
                return;
            }
            p.dragging = true;
            p.last = (x, y);
            self.dirty = true;
            return;
        }
        let dy = p.last.1 - y;
        let ms = now.saturating_sub(p.moved).max(1) as f32;
        p.speed = p.speed * 0.5 + dy as f32 * 1000.0 / ms * 0.5;
        p.moved = now;
        p.last = (x, y);
        if let Some(a) = p.area {
            self.scroll(a, dy);
            // (The arrow of a swipe moves along.)
            self.dirty |= a == Area::Page && self.model.swipe;
        }
    }

    pub fn up(&mut self, now: u64) {
        if self.zoom_up(self.id) {
            return;
        }
        if self.page_finger(self.id, 2, None) {
            self.lone = None;
            self.slide = None;
            return;
        }
        if self.slide.as_ref().is_some_and(|s| s.id == self.id) {
            let slid = self.slid();
            self.slide = None;
            self.dirty = true;
            if let Some((right, 1000)) = slid {
                self.act(if right { Act::Back } else { Act::Forward });
            }
            return;
        }
        if self.pressing != self.id {
            return;
        }
        let Some(p) = self.press.take() else { return };
        self.dirty = true;
        if p.held {
            return self.put_down();
        }
        if !p.dragging {
            if let Some(a) = p.act {
                self.act(a);
            }
            return;
        }
        let (dx, dy) = (p.last.0 - p.from.0, p.last.1 - p.from.1);
        // A finger that rolled a little on a button, where nothing scrolls, still meant it.
        if let Some(a) = p.act.filter(|a| p.area.is_none() && self.find(p.last.0, p.last.1) == Some(*a)) {
            self.act(a);
            return;
        }
        if self.model.swipe && p.area == Some(Area::Page) && dx.abs() > self.s(150) && dx.abs() > 2 * dy.abs() {
            self.act(if dx > 0 { Act::Back } else { Act::Forward });
            return;
        }
        // A finger that stopped before lifting doesn't throw.
        if let Some(a) = p.area.filter(|_| now.saturating_sub(p.moved) < 60 && !(-120.0..120.0).contains(&p.speed)) {
            self.fling = Some((a, p.speed.clamp(-6000.0, 6000.0), now));
        }
    }

    pub fn wheel(&mut self, x: i32, y: i32, steps: i32) {
        let area = self.areas.iter().rev().find(|(r, _)| r.has(x, y)).map(|a| a.1);
        if self.over == Over::None && self.page_wheel(x, y, steps) {
            return;
        }
        if let Some(a) = area {
            self.scroll(a, -steps * self.s(70));
        }
    }

    /// Two fingers sideways on a touchpad (or a wheel tilted), `steps` to the right: a page
    /// that scrolls that way does; else it goes back or forward, once for each swipe.
    pub fn pan(&mut self, x: i32, y: i32, steps: i32, now: u64) {
        self.pan = self.pan.take().filter(|p| now.saturating_sub(p.last) < PAN_MS);
        if let Some(p) = self.pan.as_mut() {
            p.last = now;
            p.steps += steps;
            if p.state == Panning::Ours {
                self.dirty = true;
                return self.pan_far();
            }
            if p.page != 0 {
                self.page_pan(x, y, steps, false);
            }
            return;
        }
        let ask = self.model.swipe && !self.full() && self.can_go(steps < 0) && self.place_at(x, y).is_some_and(|a| a.0 == self.model.tab().key);
        let page = self.page_pan(x, y, steps, ask);
        let state = if ask { Panning::Asked } else { Panning::Over };
        self.pan = page.map(|page| Pan { page, steps, last: now, state });
    }

    /// Far enough to go?
    fn pan_far(&mut self) {
        if let Some((back, 1000)) = self.slid() {
            if let Some(p) = self.pan.as_mut() {
                (p.state, p.page) = (Panning::Over, 0); // (the rest of it moves nothing)
            }
            self.act(if back { Act::Back } else { Act::Forward });
        }
    }

    /// Time passes: scrolling glides on, a held tab gets pinned. True while something moves.
    pub fn tick(&mut self, now: u64) -> bool {
        if self.pan.take_if(|p| now.saturating_sub(p.last) >= PAN_MS).is_some() {
            self.dirty = true;
        }
        self.popup_tick(now);
        let waits = self.keys_tick(now);
        self.notes_tick(now);
        self.carry_on();
        if let Some((a, v, t)) = self.fling {
            let ms = now.saturating_sub(t).min(50);
            if ms > 0 {
                let on = self.scroll(a, (v * ms as f32 / 1000.0) as i32);
                let mut v = v;
                (0..ms).for_each(|_| v *= 0.9975);
                self.fling = (on && !(-60.0..60.0).contains(&v)).then_some((a, v, now));
            }
        }
        if let Some(p) = self.press.as_mut().filter(|p| !p.held && !p.dragging && now.saturating_sub(p.at) > HOLD_MS) {
            match p.act {
                Some(Act::Tab(i)) => {
                    p.held = true;
                    self.model.tabs[i].pinned ^= true;
                    self.changed();
                }
                Some(Act::Delete) if self.typing.is_some() => {
                    p.held = true;
                    self.edit(Edit::SelectAll);
                    self.erase();
                }
                Some(Act::Row(id)) => {
                    p.held = true;
                    self.lift(id);
                }
                Some(Act::Visit(id)) => {
                    p.held = true;
                    self.open_visit(id, true);
                }
                // On the bar, in a list or on the start page: what it is.
                Some(Act::Open(id) | Act::Folder(id)) => {
                    p.held = true;
                    self.act(Act::Edit(id));
                }
                _ => {}
            }
        }
        waits || self.fling.is_some() || self.press.is_some() || self.pan.is_some()
    }

    // ---- What things do ------------------------------------------------------------------

    fn focus(&mut self) {
        self.write(Writing::Address);
    }

    pub(crate) fn start_typing(&mut self, w: Writing, t: &str) {
        self.stop_typing();
        self.writing = w;
        self.typing = Some(if w.is_secret() { Field::new(200).secret() } else { address_box(t) });
        (self.shift, self.symbols) = (false, w == Writing::Pin);
        self.dirty = true;
    }

    pub(crate) fn show_panel(&mut self, p: Panel) {
        self.panel = p;
        self.panel_scroll = 0;
    }

    pub fn act(&mut self, a: Act) {
        self.dirty = true;
        let typing_act = matches!(a, Act::Key(_) | Act::UnlockGo | Act::Offer(_) | Act::Shift | Act::Symbols | Act::Delete | Act::Enter | Act::Address | Act::Write(_) | Act::FindNext(_) | Act::Nothing);
        if !typing_act {
            self.stop_typing();
        }
        // The box over the page stays for what is in it.
        let menu = self.over == Over::Menu;
        let over_act = matches!(a, Act::UnlockGo | Act::UnlockOther(_) | Act::Forgot | Act::Mark | Act::Pick | Act::Put(_) | Act::Folder(_) | Act::Remove(_)) || typing_act && a != Act::Address;
        if !over_act {
            self.over = Over::None;
        }
        match a {
            Act::Tab(i) => {
                self.model.front[self.model.space as usize] = i;
                self.changed();
            }
            Act::CloseTab(i) => {
                self.quit |= self.model.is_last(i);
                self.model.close(i);
                self.changed();
            }
            Act::NewTab => {
                self.model.open("");
                self.changed();
                if self.keyboard {
                    self.focus();
                }
            }
            Act::Space(s) => {
                self.model.go_space(s);
                self.changed();
            }
            Act::Back | Act::Forward => {
                if !self.page_step(a == Act::Back) && self.model.step(if a == Act::Back { -1 } else { 1 }) {
                    self.changed();
                }
            }
            Act::Reload => self.reload(),
            Act::Insecure(true) => self.open_insecure(),
            Act::Insecure(false) => self.drop_insecure(),
            Act::Address => self.act(Act::Write(Writing::Address)),
            Act::Write(w) => match self.typing.as_mut().filter(|_| self.writing == w) {
                None => self.write(w),
                Some(t) => t.put(t.len(), t.len()),
            },
            Act::Menu => {
                if !menu {
                    self.over = Over::Menu;
                    self.over_scroll = 0;
                }
            }
            Act::Picked(p) => self.picked(p),
            Act::NewPrivate => {
                self.model.open_private("");
                self.changed();
                if self.keyboard {
                    self.focus();
                }
            }
            Act::Reopen => {
                if self.model.reopen() {
                    self.changed();
                }
            }
            Act::History if self.panel == Panel::History => self.show_panel(Panel::None),
            Act::History => self.show_past(),
            Act::Visit(id) => self.open_visit(id, false),
            Act::DropVisit(id) => self.drop_visit(id),
            Act::ClearPage => self.show_panel(Panel::ClearHistory),
            Act::Clear(n) => self.clear_past(n),
            Act::Downloads if self.panel == Panel::Downloads => self.show_panel(Panel::None),
            Act::Downloads => self.show_loads(),
            Act::OpenLoad(id) => self.open_load(id, false),
            Act::ShowLoad(id) => self.open_load(id, true),
            Act::LoadAgain(id) => self.load_again(id),
            Act::DropLoad(id) => self.drop_load(id),
            Act::ClearLoads => self.clear_loads(),
            Act::Keys if self.panel == Panel::Keys => self.show_panel(Panel::None),
            Act::Keys => self.show_keys(),
            Act::SeeKeys => self.see_keys(),
            Act::KeyRow(id) => self.key_row(id),
            Act::ShowKey => self.show_key(),
            Act::CopyKey(name) => self.copy_key(name),
            Act::GoToKey => self.go_to_key(),
            Act::DropKey => self.drop_key(),
            Act::LockKeys => self.lock_keys(),
            Act::NewMaster => self.new_master(),
            Act::UnlockGo => self.unlock_go(),
            Act::UnlockOther(face) => self.unlock_other(face),
            Act::Forgot => self.forgot(),
            Act::StartAgain => self.start_again(),
            Act::FillIn(id) => self.fill_in(id),
            Act::KeepLogin(how) => self.keep_login(how),
            Act::Find(true) => self.seek_open(),
            Act::Find(false) => self.seek_close(),
            Act::FindNext(on) => self.seek_step(on),
            Act::Shield => self.show_panel(if matches!(self.panel, Panel::Site | Panel::Blocked) { Panel::None } else { Panel::Site }),
            Act::Blocked(list) => {
                self.popup = None;
                self.show_panel(if list { Panel::Blocked } else { Panel::Site });
            }
            Act::Tune => self.show_panel(if matches!(self.panel, Panel::Customise(_)) { Panel::None } else { Panel::Customise(0) }),
            Act::Page(n) => self.show_panel(Panel::Customise(n)),
            Act::Mark => self.star(),
            Act::Marks(p) => {
                // (From the bar the second tap puts them away.)
                if p == 0 && self.panel == Panel::Marks(0) {
                    self.show_panel(Panel::None);
                } else {
                    self.show_marks(p);
                }
            }
            Act::Edit(id) => self.edit_mark(id),
            Act::MarkTools => self.mark_tools(),
            Act::Remove(id) => self.remove_mark(id),
            Act::Undo => self.undo_remove(),
            Act::Pick => self.shelf.pick ^= true,
            Act::Put(f) => self.put_mark(f),
            Act::SaveHtml => self.save_html(),
            Act::File(k) => self.pick_file(k),
            Act::Folder(id) => self.folder_menu(id),
            Act::OpenAll(id) => self.open_all(id),
            Act::Open(id) | Act::Row(id) => self.open_mark(id, false),
            Act::OpenNew(id) => self.open_mark(id, true),
            Act::CloseOver => {}
            Act::Split => self.split = !self.split,
            Act::Reader => self.read(),
            Act::Set(s) => {
                self.set(s);
                self.changed();
            }
            Act::Note(yes) => self.note_done(yes),
            Act::Key(ch) => {
                if !self.help(Some(ch)) && !self.page_key(Key::Char(ch)) {
                    self.insert(ch);
                }
                self.shift = false;
            }
            Act::Shift => self.shift = !self.shift,
            Act::Symbols => self.symbols = !self.symbols,
            Act::Delete => {
                if !self.help(None) && !self.page_key(Key::Backspace) {
                    self.erase();
                }
            }
            Act::Enter => {
                self.said_enter();
                if !self.page_key(Key::Enter) {
                    self.enter();
                }
            }
            Act::Offer(k) => self.pick_offer(k),
            Act::HideKeys => self.hide_page_keys(),
            Act::Nothing => {}
        }
        if self.model.tab().url().is_empty() && matches!(self.panel, Panel::Site | Panel::Blocked) {
            self.panel = Panel::None;
        }
        if self.model.shown().len() < 2 {
            self.split = false;
        }
    }

    fn set(&mut self, s: Set) {
        let url = self.model.tab().url().to_string();
        let m = &mut self.model;
        match s {
            Set::Layout(l) => m.layout = l,
            Set::Accent(n) => m.accent = n,
            Set::Look(n) => m.look = n,
            Set::Compact => m.compact ^= true,
            Set::Glass => m.glass ^= true,
            Set::Wall(n) => m.wall = n,
            Set::Tiles => m.tiles ^= true,
            Set::Cards => m.cards ^= true,
            Set::Engine => m.engine = (m.engine + 1) % model::ENGINES.len() as u8,
            Set::Swipe => m.swipe ^= true,
            Set::Tell => m.tell ^= true,
            Set::SkipAds => {
                m.skip_ads ^= true;
                self.renew_youtube();
            }
            Set::Bar => m.bar ^= true,
            Set::Button(b) => m.buttons ^= 1 << b,
            Set::Level(n) => {
                let was = m.site(&url).level;
                m.change_site(&url, |s| s.level = n);
                // (A tab that opened on YouTube keeps skipping its ads through a reload.)
                let skips = m.skip_ads && model::is_youtube(&url);
                self.rules_changed((was == 2) != (n == 2) || skips);
            }
            Set::Scripts => {
                m.change_site(&url, |s| s.scripts ^= true);
                self.rules_changed(false);
            }
            Set::Secure => {
                m.change_site(&url, |s| s.secure ^= true);
                self.rules_changed(false);
            }
            Set::Dark => m.change_site(&url, |s| s.dark ^= true),
            Set::Zoom(by) => m.change_site(&url, |s| s.zoom = (s.zoom as i32 + by as i32).clamp(50, 300) as u16),
            Set::Camera => m.change_site(&url, |s| s.camera = (s.camera + 1) % 3),
            Set::Forget => m.change_site(&url, |s| s.forget ^= true),
            Set::OfferKeys | Set::LockKeys | Set::NeverKeys => self.set_keys(s),
        }
    }

    fn insert(&mut self, ch: char) {
        if let Some(t) = self.typing.as_mut() {
            t.insert(ch);
            self.typed();
        }
    }

    fn erase(&mut self) {
        self.edit(Edit::Remove(To::Left));
    }

    fn edit(&mut self, e: Edit) {
        if let Some(t) = self.typing.as_mut() {
            t.edit(e, &mut Copied(&mut self.copied));
            self.typed();
        }
    }

    fn typed(&mut self) {
        self.dirty = true;
        if matches!(self.writing, Writing::Search | Writing::SearchPast | Writing::SearchKeys) {
            self.panel_scroll = 0;
        }
    }

    fn enter(&mut self) {
        if self.writing == Writing::Find && self.typing.is_some() {
            return self.seek_step(true);
        }
        if self.writing.is_secret() && self.typing.is_some() {
            return self.unlock_go();
        }
        if self.writing != Writing::Address {
            let named = matches!(self.writing, Writing::Name(_));
            self.stop_typing();
            if named {
                self.over = Over::None;
            }
            return;
        }
        if let Some(t) = self.typing.take() {
            let url = model::address(&t, self.model.engine);
            if !url.is_empty() {
                self.visit(url);
                self.changed();
            }
            self.dirty = true;
        }
    }

    /// Go to an address in the tab in front.
    pub(crate) fn visit(&mut self, url: String) {
        // From one web page to another: the engine keeps the way back.
        if self.front_page().is_some() && is_web(&url) {
            let t = self.model.tab_mut();
            let at = t.at;
            t.trail[at] = url;
        } else {
            self.model.go(&url);
        }
    }

    pub fn key(&mut self, key: Key) {
        if self.over == Over::Spot && !matches!(key, Key::Escape | Key::Enter) {
            // Going on in the page: the menu goes.
            self.over = Over::None;
            self.dirty = true;
        }
        // The unlock box without a caret (it checks a password, or looks for a face): nothing
        // that is typed goes to the page behind it.
        if self.over == Over::Unlock && self.typing.is_none() && key != Key::Escape {
            if key == Key::Enter {
                self.unlock_go();
            }
            return;
        }
        if self.real_key(key) {
            return;
        }
        self.caret_lost();
        if self.over != Over::None && matches!(key, Key::Escape | Key::Enter) && self.typing.is_none() {
            return self.act(Act::CloseOver);
        }
        match key {
            Key::CtrlShift('O') => self.act(Act::Marks(0)),
            Key::CtrlShift('B') => self.act(Act::Set(Set::Bar)),
            Key::CtrlShift('N') => self.act(Act::NewPrivate),
            Key::CtrlShift('T') => self.act(Act::Reopen),
            Key::CtrlShift('R') => self.act(Act::Reader),
            Key::CtrlShift(_) => {}
            Key::Ctrl('H') => self.act(Act::History),
            Key::Ctrl('J') => self.act(Act::Downloads),
            Key::Ctrl('F') => self.act(Act::Find(true)),
            Key::Ctrl('T') => self.act(Act::NewTab),
            Key::Ctrl('W') => self.act(Act::CloseTab(self.model.current())),
            Key::Ctrl('L') => self.focus(),
            Key::Ctrl('D') => self.act(Act::Mark),
            Key::Ctrl('R') => self.act(Act::Reload),
            Key::Ctrl('B') => {
                let side = self.model.layout == Layout::Side;
                self.act(Act::Set(Set::Layout(if side { Layout::Top } else { Layout::Side })));
            }
            // (A letter's USB code: A is 4.)
            Key::Ctrl(c @ ('A' | 'C' | 'X' | 'Y' | 'Z')) if self.typing.is_some() => self.key(Key::Edit(1, c as u8 - b'A' + 4)),
            Key::Ctrl(_) => drop(self.page_key(key)),
            // Small keyboards send ` for their Esc key: it ends the full screen too, unless
            // the page is being typed in.
            Key::Char('`' | '~') if self.full() && !self.page_field() => self.leave_full(),
            Key::Enter | Key::Backspace | Key::Char(_) | Key::Left | Key::Right | Key::Up | Key::Down if self.page_key(key) => {}
            Key::Escape if self.full() => self.leave_full(),
            Key::Escape => {
                if self.seek.is_some() && (self.typing.is_none() || self.writing == Writing::Find) {
                    return self.seek_close();
                }
                self.page_key(key);
                self.end_page_full();
                if self.typing.take().is_none() {
                    self.panel = Panel::None;
                } else if self.writing == Writing::Search {
                    self.shelf.search.clear();
                } else if self.writing == Writing::SearchPast {
                    self.past.search.clear();
                } else if self.writing == Writing::SearchKeys {
                    self.keys.search.clear();
                } else if self.over == Over::Unlock {
                    self.over = Over::None;
                }
                self.dirty = true;
            }
            Key::Enter => self.enter(),
            Key::Backspace => self.erase(),
            Key::Char(c) if self.typing.is_some() => self.insert(c),
            Key::Left => self.edit(Edit::Go(To::Left, false)),
            Key::Right => self.edit(Edit::Go(To::Right, false)),
            Key::Edit(mods, code) if self.typing.is_some() => {
                if let Some(e) = edit(mods, code) {
                    self.edit(e);
                }
            }
            Key::Edit(..) if self.page_key(key) => {}
            // No page and nothing being typed: Home, End, Page Up and Page Down.
            Key::Edit(0, code @ (0x4A | 0x4B | 0x4D | 0x4E)) => {
                let by = if matches!(code, 0x4A | 0x4D) { 1 << 24 } else { self.h * 3 / 4 };
                self.scroll(Area::Page, if matches!(code, 0x4A | 0x4B) { -by } else { by });
            }
            Key::Edit(..) => {}
            Key::Up => drop(self.scroll(Area::Page, -self.s(80))),
            Key::Down => drop(self.scroll(Area::Page, self.s(80))),
            Key::Char(' ') => drop(self.scroll(Area::Page, self.h / 2)),
            Key::Char(_) => {}
        }
    }
}

/// The address bar being typed in, with all of `t` selected.
fn address_box(t: &str) -> Field {
    let mut f = Field::new(2000).with(t);
    f.select_all();
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(ui: &mut Ui) {
        let mut px = alloc::vec![0; (ui.w * ui.h) as usize];
        ui.draw(&mut px);
    }

    fn tap(ui: &mut Ui, a: Act) {
        shown(ui);
        let r = ui.hits.iter().rev().find(|h| h.1 == a).unwrap_or_else(|| panic!("{a:?} isn't on screen")).0;
        let (x, y) = (r.x + r.w / 2, r.y + r.h / 2);
        assert_eq!(ui.find(x, y), Some(a), "something covers {a:?}");
        ui.down(x, y, 0);
        ui.up(50);
    }

    fn start() -> Ui {
        let mut ui = Ui::new("");
        ui.resize(1536, 890, 60, 230, 1000);
        ui
    }

    #[test]
    fn typing_on_the_screen_keys_opens_an_address() {
        let mut ui = start();
        tap(&mut ui, Act::Address);
        for c in "a.org".chars() {
            tap(&mut ui, Act::Key(c));
        }
        tap(&mut ui, Act::Delete);
        tap(&mut ui, Act::Key('g'));
        tap(&mut ui, Act::Enter);
        assert_eq!(ui.model.tab().url(), "https://a.org/");
        assert!(ui.typing.is_none() && ui.take_save().is_some() && ui.take_save().is_none());
        tap(&mut ui, Act::Back);
        assert_eq!(ui.model.tab().url(), "");
    }

    #[test]
    fn the_address_bar_has_windows_keys() {
        use crate::field::{CTRL, SHIFT};
        let mut ui = start();
        ui.key(Key::Ctrl('L'));
        "red.org/one two".chars().for_each(|c| ui.key(Key::Char(c)));
        ui.key(Key::Edit(CTRL | SHIFT, 0x50));
        ui.key(Key::Edit(CTRL | SHIFT, 0x50));
        shown(&mut ui);
        ui.key(Key::Ctrl('X'));
        assert_eq!(ui.take_copied().as_deref(), Some("one two"));
        assert_eq!(ui.typing.as_deref(), Some("red.org/"));
        ui.key(Key::Edit(0, 0x4A));
        ui.key(Key::Edit(CTRL, 0x4C));
        assert_eq!(ui.typing.as_deref(), Some(".org/"));
        ui.key(Key::Ctrl('Z'));
        ui.key(Key::Ctrl('Z'));
        assert_eq!(ui.typing.as_deref(), Some("red.org/one two"));
        ui.key(Key::Ctrl('A'));
        ui.key(Key::Backspace);
        assert!(ui.typing.as_deref() == Some("") && ui.take_copied().is_none());
    }

    #[test]
    fn every_layout_and_size_can_be_used_and_left_again() {
        for (w, h, scale) in [(1536, 890, 1000), (1200, 1700, 1000), (900, 600, 1600), (1800, 1200, 660), (400, 300, 1000), (60, 40, 2500)] {
            let mut ui = start();
            ui.resize(w, h, 60, 0, scale);
            for l in [Layout::Side, Layout::Bottom, Layout::Top] {
                ui.act(Act::Set(Set::Layout(l)));
                ui.model.go("https://b.org/");
                ui.act(Act::Mark);
                shown(&mut ui);
                ui.act(Act::Pick);
                shown(&mut ui);
                ui.act(Act::CloseOver);
                for p in [Panel::None, Panel::Marks(0), Panel::EditMark(1), Panel::MarkTools, Panel::Site, Panel::Blocked, Panel::Customise(0), Panel::Customise(1), Panel::Customise(2), Panel::Customise(3)] {
                    for url in ["", model::SAMPLE, "https://a.org/"] {
                        ui.model.go(url);
                        ui.panel = p;
                        ui.act(Act::Address);
                        shown(&mut ui);
                        ui.typing = None;
                        shown(&mut ui);
                    }
                }
            }
            if w > 1000 {
                tap(&mut ui, Act::Tune);
            }
        }
    }

    #[test]
    fn a_drag_scrolls_instead_of_tapping_and_a_swipe_goes_back() {
        let mut ui = start();
        ui.model.go(model::SAMPLE);
        ui.resize(1536, 500, 60, 230, 1000);
        shown(&mut ui);
        ui.down(700, 400, 0);
        for i in 1..10 {
            ui.moved(700, 400 - i * 20, i as u64 * 16);
        }
        assert!(ui.model.tab().scroll > 100, "{}", ui.model.tab().scroll);
        ui.up(150);
        assert!(ui.tick(166));
        ui.down(300, 300, 1000);
        ui.moved(400, 300, 1020);
        ui.moved(600, 305, 1040);
        ui.up(1050);
        assert_eq!(ui.model.tab().url(), "");
    }

    #[test]
    fn holding_a_tab_pins_it() {
        let mut ui = start();
        ui.act(Act::NewTab);
        shown(&mut ui);
        let r = ui.hits.iter().find(|h| h.1 == Act::Tab(0)).unwrap().0;
        ui.down(r.x + 20, r.y + 20, 0);
        ui.tick(700);
        ui.up(800);
        assert!(ui.model.tabs[0].pinned && ui.model.current() == 1);
    }

    #[test]
    fn a_rolling_finger_closes_a_tab_and_the_last_one_closes_the_window() {
        let mut ui = start();
        ui.model.go("https://a.org/");
        ui.act(Act::NewTab);
        shown(&mut ui);
        let r = ui.hits.iter().rev().find(|h| h.1 == Act::CloseTab(1)).unwrap().0;
        assert!(r.w >= 60 && r.h >= 50, "{} x {} is small for a finger", r.w, r.h);
        ui.down(r.x + 6, r.y + 10, 0);
        ui.moved(r.x + 26, r.y + 14, 20);
        ui.moved(r.x + 30, r.y + 14, 40);
        ui.up(60);
        assert!(ui.model.tabs.len() == 1 && !ui.quit);
        assert_eq!(ui.model.tab().url(), "https://a.org/");
        // On and away again: not meant.
        shown(&mut ui);
        let r = ui.hits.iter().rev().find(|h| h.1 == Act::CloseTab(0)).unwrap().0;
        ui.down(r.x + 6, r.y + 10, 1000);
        ui.moved(r.x + 26, r.y + 200, 1020);
        ui.moved(r.x + 30, r.y + 240, 1040);
        ui.up(1060);
        assert_eq!(ui.model.tab().url(), "https://a.org/");
        tap(&mut ui, Act::CloseTab(0));
        assert!(ui.quit && ui.model.tab().url().is_empty());
    }
}
