//! What the browser remembers: tabs, workspaces, bookmarks, how it looks and the rules
//! for each site. Saved as plain `name=value` lines (`BROWSER.INI` in the program's own
//! private folder).

use crate::marks::Marks;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};

pub const WORKSPACES: [&str; 3] = ["Home", "Work", "Study"];
pub const ENGINES: [(&str, &str); 3] = [("Brave Search", "https://search.brave.com/search?q="), ("DuckDuckGo", "https://duckduckgo.com/?q="), ("Wikipedia", "https://en.wikipedia.org/w/index.php?search=")];
pub const ACCENTS: [u32; 6] = [0x0A84FF, 0x8B5CF6, 0xE2574C, 0xE08A3C, 0x2FA968, 0x7D8699];
pub const WALLS: [(&str, u32, u32); 4] = [("Dusk", 0x1B2A5A, 0xA0566A), ("Ocean", 0x0B3B5C, 0x1F8A9C), ("Forest", 0x17382F, 0x6B8F4E), ("Plain", 0x1B1F2A, 0x1B1F2A)];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Top,
    Side,
    Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    /// Names the tab to the engine. Not saved.
    pub key: u32,
    pub space: u8,
    pub pinned: bool,
    /// Visited addresses ("" is the start page) and which one shows.
    pub trail: Vec<String>,
    pub at: usize,
    pub scroll: i32,
    /// Nothing of it is written down, and its pages have a store of their own.
    pub private: bool,
    /// The address that history (past.rs) has or was told to leave out.
    pub noted: String,
}

/// A number no other tab has had.
pub fn new_key() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Tab {
    pub fn new(space: u8, url: &str) -> Tab {
        Tab { key: new_key(), space, pinned: false, trail: alloc::vec![url.to_string()], at: 0, scroll: 0, private: false, noted: String::new() }
    }
    pub fn url(&self) -> &str {
        &self.trail[self.at]
    }
    pub fn title(&self) -> String {
        if self.private && self.url().is_empty() {
            return String::from("Private tab");
        }
        title_of(self.url())
    }
}

/// The rules for one site (its panel). Only what differs from the start is saved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    /// Blocking: 0 off, 1 standard, 2 strict.
    pub level: u8,
    pub scripts: bool,
    pub secure: bool,
    pub dark: bool,
    pub zoom: u16,
    /// Camera and microphone: 0 ask, 1 allow, 2 never.
    pub camera: u8,
    pub forget: bool,
}

impl Default for Site {
    fn default() -> Self {
        Site { level: 1, scripts: true, secure: true, dark: false, zoom: 100, camera: 0, forget: false }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub tabs: Vec<Tab>,
    /// The tab in front in each workspace (index into `tabs`).
    pub front: [usize; 3],
    pub space: u8,
    pub layout: Layout,
    pub accent: u8,
    /// 0 light, 1 dark, 2 by the time of day.
    pub look: u8,
    pub compact: bool,
    pub glass: bool,
    pub wall: u8,
    pub tiles: bool,
    pub cards: bool,
    pub engine: u8,
    pub swipe: bool,
    /// Show what was blocked on a page in a small pop-up.
    pub tell: bool,
    /// Skip the ads in YouTube's videos. Off until the person turns it on: YouTube's terms
    /// may not allow it.
    pub skip_ads: bool,
    /// Passwords: offer to save them, lock them when the browser closes, and sites not to
    /// ask for (as "https://host").
    pub offer_keys: bool,
    pub lock_keys: bool,
    pub never_keys: Vec<String>,
    /// Toolbar buttons shown: bookmark, split, reader, shield (bits 0 to 3).
    pub buttons: u8,
    /// The bookmarks bar is shown.
    pub bar: bool,
    /// (In a file of their own.)
    pub marks: Marks,
    pub sites: BTreeMap<String, Site>,
    /// The rules that were changed in a private tab, as they were (None: none).
    pub before: BTreeMap<String, Option<Site>>,
    /// Tabs closed since the start, to open again: the last one at the end.
    pub closed: Vec<Tab>,
}

impl Default for Model {
    fn default() -> Self {
        let mut marks = Marks::default();
        marks.add(0, "", SAMPLE);
        Model {
            tabs: alloc::vec![Tab::new(0, "")],
            front: [0; 3],
            space: 0,
            layout: Layout::Top,
            accent: 0,
            look: 2,
            compact: false,
            glass: true,
            wall: 0,
            tiles: true,
            cards: true,
            engine: 0,
            swipe: true,
            tell: true,
            skip_ads: false,
            offer_keys: true,
            lock_keys: false,
            never_keys: Vec::new(),
            buttons: 15,
            bar: true,
            marks,
            sites: BTreeMap::new(),
            before: BTreeMap::new(),
            closed: Vec::new(),
        }
    }
}

/// A page kept inside the app, to try the browser on before pages come from the web.
pub const SAMPLE: &str = "https://mountain-trails.example/";

/// "https://www.site.org/a" -> "site.org".
pub fn host(url: &str) -> &str {
    let h = url.split_once("://").map_or(url, |(_, r)| r);
    let h = h.split(['/', '?', '#']).next().unwrap_or(h);
    h.strip_prefix("www.").unwrap_or(h)
}

pub fn is_youtube(url: &str) -> bool {
    ["youtube.com", "youtube-nocookie.com"].iter().any(|y| host(url).strip_suffix(y).is_some_and(|r| r.is_empty() || r.ends_with('.')))
}

pub fn title_of(url: &str) -> String {
    if url.is_empty() {
        return String::from("New tab");
    }
    if url == SAMPLE {
        return String::from("Mountain trails");
    }
    if let Some((_, q)) = ENGINES.iter().find_map(|e| url.strip_prefix(e.1).map(|q| (e, q))) {
        return decode(&q.replace('+', " "));
    }
    host(url).to_string()
}

/// What was typed in the address bar as an address: a search unless it looks like one.
pub fn address(typed: &str, engine: u8) -> String {
    let t = typed.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        return t.to_string();
    }
    let h = host(t);
    let name = h.rsplit_once(':').filter(|(_, p)| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit())).map_or(h, |(n, _)| n);
    let dotted = name.contains('.') && !name.starts_with('.') && !name.ends_with('.') && !name.contains("..");
    let plain = name.chars().all(|c| c.is_alphanumeric() || c == '.' || c == '-');
    if !t.contains(' ') && plain && (dotted || name == "localhost") {
        // Secure unless asked otherwise.
        return if t.contains('/') { format!("https://{t}") } else { format!("https://{t}/") };
    }
    search(t, engine)
}

/// The address that looks for `words`.
pub fn search(words: &str, engine: u8) -> String {
    let mut out = String::from(ENGINES[engine as usize % ENGINES.len()].1);
    for b in words.trim().bytes() {
        match b {
            b' ' => out.push('+'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// %XX back to text.
fn decode(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| core::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Model {
    pub fn site(&self, url: &str) -> Site {
        self.sites.get(host(url)).copied().unwrap_or_default()
    }

    pub fn change_site(&mut self, url: &str, f: impl FnOnce(&mut Site)) {
        let mut s = self.site(url);
        if self.tab().private {
            let was = self.sites.get(host(url)).copied();
            self.before.entry(host(url).to_string()).or_insert(was);
        } else {
            self.before.remove(host(url));
        }
        f(&mut s);
        if s == Site::default() {
            self.sites.remove(host(url));
        } else {
            self.sites.insert(host(url).to_string(), s);
        }
    }

    /// Tabs of the workspace in front: pinned first.
    pub fn shown(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.tabs.len()).filter(|&i| self.tabs[i].space == self.space).collect();
        v.sort_by_key(|&i| !self.tabs[i].pinned);
        v
    }

    pub fn current(&self) -> usize {
        self.front[self.space as usize]
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.current()]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        let i = self.current();
        &mut self.tabs[i]
    }

    /// In a tab of its own: a private one, if it is a page and the tab in front is private.
    pub fn open(&mut self, url: &str) {
        let private = !url.is_empty() && self.tabs.get(self.current()).is_some_and(|t| t.private && t.space == self.space);
        self.open_as(url, private);
    }

    pub fn open_private(&mut self, url: &str) {
        self.open_as(url, true);
    }

    /// A page of tab `key` opens another.
    pub fn open_from(&mut self, key: u32, url: &str) {
        let private = self.tabs.iter().find(|t| t.key == key).map_or(self.tab().private, |t| t.private);
        self.open_as(url, private);
    }

    fn open_as(&mut self, url: &str, private: bool) {
        self.tabs.push(Tab { private, ..Tab::new(self.space, url) });
        self.front[self.space as usize] = self.tabs.len() - 1;
    }

    /// The tab closed last, where it was. False: there is none.
    pub fn reopen(&mut self) -> bool {
        let Some(t) = self.closed.pop() else { return false };
        self.space = t.space;
        self.tabs.push(Tab { key: new_key(), ..t });
        self.front[self.space as usize] = self.tabs.len() - 1;
        true
    }

    pub fn go(&mut self, url: &str) {
        let t = self.tab_mut();
        if t.url() == url {
            return;
        }
        t.trail.truncate(t.at + 1);
        t.trail.push(url.to_string());
        if t.trail.len() > 50 {
            t.trail.remove(0);
        }
        t.at = t.trail.len() - 1;
        t.scroll = 0;
    }

    /// Back (-1) or forward (1). False when there is nowhere to go.
    pub fn step(&mut self, by: i32) -> bool {
        let t = self.tab_mut();
        let to = t.at as i32 + by;
        if to < 0 || to >= t.trail.len() as i32 {
            return false;
        }
        t.at = to as usize;
        t.scroll = 0;
        true
    }

    /// Is tab `i` the last one worth a window? (The only one in its workspace, and it or
    /// everything in the others is empty.)
    pub fn is_last(&self, i: usize) -> bool {
        let t = &self.tabs[i];
        let mut others = self.tabs.iter().enumerate().filter(|(k, _)| *k != i);
        others.clone().all(|(_, o)| o.space != t.space) && (t.url().is_empty() || others.all(|(_, o)| o.url().is_empty()))
    }

    /// Close tab `i`; its neighbour comes to the front. The last one becomes a new tab.
    pub fn close(&mut self, i: usize) {
        let t = self.tabs[i].clone();
        if !t.private && t.trail.iter().any(|u| !u.is_empty()) && !self.site(t.url()).forget {
            self.closed.push(t);
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        self.take_out(i);
        if !self.tabs.iter().any(|t| t.private) {
            for (h, s) in core::mem::take(&mut self.before) {
                match s {
                    Some(s) => self.sites.insert(h, s),
                    None => self.sites.remove(&h),
                };
            }
        }
    }

    fn take_out(&mut self, i: usize) {
        let space = self.tabs[i].space;
        let order: Vec<usize> = {
            let mut v: Vec<usize> = (0..self.tabs.len()).filter(|&k| self.tabs[k].space == space).collect();
            v.sort_by_key(|&k| !self.tabs[k].pinned);
            v
        };
        if order.len() == 1 {
            self.tabs[i] = Tab::new(space, "");
            return;
        }
        let at = order.iter().position(|&k| k == i).unwrap_or(0);
        if self.front[space as usize] == i {
            self.front[space as usize] = *order.get(at + 1).unwrap_or(&order[at.saturating_sub(1)]);
        }
        self.tabs.remove(i);
        for f in self.front.iter_mut() {
            if *f > i {
                *f -= 1;
            }
        }
    }

    pub fn go_space(&mut self, s: u8) {
        self.space = s;
        let f = self.front[s as usize];
        if self.tabs.get(f).is_none_or(|t| t.space != s) {
            match self.tabs.iter().position(|t| t.space == s) {
                Some(i) => self.front[s as usize] = i,
                None => self.open(""),
            }
        }
    }

    pub fn save(&self) -> String {
        let mut o = String::from("LZBROWSER1\n");
        let layout = match self.layout {
            Layout::Top => 0,
            Layout::Side => 1,
            Layout::Bottom => 2,
        };
        for (k, v) in [
            ("layout", layout),
            ("accent", self.accent),
            ("look", self.look),
            ("compact", self.compact as u8),
            ("glass", self.glass as u8),
            ("wall", self.wall),
            ("tiles", self.tiles as u8),
            ("cards", self.cards as u8),
            ("engine", self.engine),
            ("swipe", self.swipe as u8),
            ("tell", self.tell as u8),
            ("skip-youtube-ads", self.skip_ads as u8),
            ("offer-keys", self.offer_keys as u8),
            ("lock-keys", self.lock_keys as u8),
            ("buttons", self.buttons),
            ("bar", self.bar as u8),
            ("space", self.space),
        ] {
            o.push_str(&format!("{k}={v}\n"));
        }
        for s in &self.never_keys {
            o.push_str(&format!("never-keys={s}\n"));
        }
        let changed = self.before.iter().filter_map(|(h, s)| Some((h, s.as_ref()?)));
        for (h, s) in self.sites.iter().filter(|s| !self.before.contains_key(s.0)).chain(changed) {
            o.push_str(&format!("site={h} {} {} {} {} {} {} {}\n", s.level, s.scripts as u8, s.secure as u8, s.dark as u8, s.zoom, s.camera, s.forget as u8));
        }
        for (i, t) in self.tabs.iter().enumerate() {
            // "Clear on close": the site's tabs are not kept.
            if t.private || !t.url().is_empty() && self.site(t.url()).forget {
                continue;
            }
            let front = self.front[t.space as usize] == i;
            o.push_str(&format!("tab={} {} {} {}\n", t.space, t.pinned as u8, front as u8, t.url()));
        }
        o
    }

    /// Read a saved file; anything missing or damaged keeps its start value.
    pub fn load(text: &str) -> Model {
        let mut m = Model::default();
        if !text.starts_with("LZBROWSER1") {
            return m;
        }
        m.tabs.clear();
        m.marks = Marks::default();
        let mut front = [None; 3];
        for (k, v) in text.lines().skip(1).filter_map(|l| l.split_once('=')) {
            let n = v.parse::<u8>().unwrap_or(0);
            match k {
                "layout" => m.layout = [Layout::Top, Layout::Side, Layout::Bottom][n.min(2) as usize],
                "accent" => m.accent = n % ACCENTS.len() as u8,
                "look" => m.look = n.min(2),
                "compact" => m.compact = n != 0,
                "glass" => m.glass = n != 0,
                "wall" => m.wall = n % WALLS.len() as u8,
                "tiles" => m.tiles = n != 0,
                "cards" => m.cards = n != 0,
                "engine" => m.engine = n % ENGINES.len() as u8,
                "swipe" => m.swipe = n != 0,
                "tell" => m.tell = n != 0,
                "skip-youtube-ads" => m.skip_ads = n != 0,
                "offer-keys" => m.offer_keys = n != 0,
                "lock-keys" => m.lock_keys = n != 0,
                "never-keys" => m.never_keys.push(v.to_string()),
                "buttons" => m.buttons = n & 15,
                "space" => m.space = n.min(2),
                "bar" => m.bar = n != 0,
                // (Before they had their own file.)
                "mark" => {
                    m.marks.add(0, "", v);
                }
                "site" => {
                    let mut w = v.split(' ');
                    let h = w.next().unwrap_or("").to_string();
                    let f: Vec<u16> = w.filter_map(|x| x.parse().ok()).collect();
                    if let [level, scripts, secure, dark, zoom, camera, forget] = f[..] {
                        m.sites.insert(h, Site { level: level.min(2) as u8, scripts: scripts != 0, secure: secure != 0, dark: dark != 0, zoom: zoom.clamp(50, 300), camera: camera.min(2) as u8, forget: forget != 0 });
                    }
                }
                "tab" => {
                    let w: Vec<&str> = v.splitn(4, ' ').collect();
                    if let [s, p, f, url] = w[..] {
                        let mut t = Tab::new(s.parse::<u8>().unwrap_or(0).min(2), url);
                        t.pinned = p == "1";
                        t.noted = url.to_string();
                        if f == "1" {
                            front[t.space as usize] = Some(m.tabs.len());
                        }
                        m.tabs.push(t);
                    }
                }
                _ => {}
            }
        }
        for s in 0..3 {
            m.front[s] = front[s].or_else(|| m.tabs.iter().position(|t| t.space as usize == s)).unwrap_or(usize::MAX);
        }
        m.go_space(m.space);
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_searches() {
        for (typed, want) in [
            ("zarus.org", "https://zarus.org/"),
            ("zarus.org/a b", "https://search.brave.com/search?q=zarus.org%2Fa+b"),
            ("http://10.0.2.2:8000/x", "http://10.0.2.2:8000/x"),
            ("localhost:80", "https://localhost:80/"),
            ("rust", "https://search.brave.com/search?q=rust"),
            ("what is 1.5?", "https://search.brave.com/search?q=what+is+1.5%3F"),
            ("café", "https://search.brave.com/search?q=caf%C3%A9"),
            ("  ", ""),
        ] {
            assert_eq!(address(typed, 0), want, "{typed}");
        }
        assert_eq!(title_of(&address("café au lait", 1)), "café au lait");
        assert_eq!(host("https://www.a.org/x?y"), "a.org");
    }

    #[test]
    fn closing_tabs_keeps_the_right_one_in_front() {
        let mut m = Model::default();
        m.open("https://a.org/");
        m.open("https://b.org/");
        m.go_space(1);
        m.go("https://w.org/");
        m.go_space(0);
        m.close(0);
        assert_eq!(m.tab().url(), "https://b.org/");
        m.close(m.current());
        assert_eq!(m.tab().url(), "https://a.org/");
        m.close(m.current());
        assert_eq!(m.tab().url(), "");
        m.go_space(1);
        assert_eq!(m.tab().url(), "https://w.org/");
        m.go_space(2);
        assert_eq!(m.tab().space, 2);
    }

    #[test]
    fn save_and_load() {
        let mut m = Model::default();
        m.layout = Layout::Side;
        m.tell = false;
        m.skip_ads = true;
        m.open("https://a.org/x=1");
        m.tab_mut().pinned = true;
        m.open("https://gone.org/");
        m.change_site("https://gone.org/", |s| s.forget = true);
        m.change_site("https://a.org/", |s| s.zoom = 130);
        let n = Model::load(&m.save());
        assert_eq!(n.layout, Layout::Side);
        assert!(!n.tell && Model::load("LZBROWSER1\n").tell);
        assert!(n.skip_ads && !Model::load("LZBROWSER1\n").skip_ads && !Model::default().skip_ads);
        assert_eq!(n.tabs.len(), 2);
        assert!(n.tabs[1].pinned && n.tabs[1].url() == "https://a.org/x=1");
        assert_eq!(n.site("https://a.org/y").zoom, 130);
        assert!(n.bar && !Model::load("LZBROWSER1\nbar=0\n").bar);
        assert_eq!(Model::load("LZBROWSER1\nmark=https://old.org/\n").marks.count(), 1);
        // Damaged files never stop it starting.
        for bad in ["", "LZBROWSER1\n", "LZBROWSER1\ntab=9 x\nspace=7\nsite= 1\nlayout=77\n"] {
            assert!(Model::load(bad).tab().url().is_empty());
        }
    }

    #[test]
    fn back_and_forward() {
        let mut m = Model::default();
        m.go("https://a.org/");
        m.go("https://b.org/");
        assert!(m.step(-1) && m.step(-1) && !m.step(-1));
        assert!(m.step(1));
        m.go("https://c.org/");
        assert!(!m.step(1));
        assert_eq!(m.tab().trail.len(), 3);
    }
}
