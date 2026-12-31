//! Downloads: the files being saved and those that were, with what can be done with them.
//! The engine saves them; the window's side (main.rs) moves them to Downloads and opens them.

use crate::canvas::{Canvas, Icon, Rect, mix, rect};
use crate::clock;
use crate::model;
use crate::ui::{Act, Colors, Panel, Ui};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Load {
    /// Names it until the browser closes; and the engine's number while it is being saved.
    pub id: u32,
    pub n: Option<u32>,
    /// The tab it came from.
    pub key: u32,
    pub url: String,
    pub name: String,
    when: u64,
    /// 100 is done, -1 stopped.
    pub percent: i32,
    waits: bool,
    got: u64,
    size: u64,
    /// From a private tab: only listed while there is one.
    pub secret: bool,
    /// It is (as far as we know) still in Downloads.
    there: bool,
}

/// What the window's side is asked about a file in Downloads (LzWebFile's numbers).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FileAsk {
    There,
    Open,
    Show,
}

#[derive(Default)]
pub(crate) struct Loads {
    /// The oldest first.
    pub list: Vec<Load>,
    last: u32,
    asks: Vec<(FileAsk, u32)>,
    pub save: bool,
}

const HEAD: &str = "LZFILES1";
const MOST: usize = 200;

impl Loads {
    pub fn by_id(&mut self, id: u32) -> Option<&mut Load> {
        self.list.iter_mut().find(|l| l.id == id)
    }

    /// The one with the engine's number `n`, new if need be.
    fn at(&mut self, n: u32, now: u64) -> &mut Load {
        let i = self.list.iter().position(|l| l.n == Some(n)).unwrap_or_else(|| {
            self.last += 1;
            self.list.push(Load { id: self.last, n: Some(n), key: 0, url: String::new(), name: String::new(), when: now, percent: 0, waits: false, got: 0, size: 0, secret: false, there: true });
            self.list.len() - 1
        });
        &mut self.list[i]
    }

    pub fn running(&self) -> impl Iterator<Item = &Load> {
        self.list.iter().filter(|l| l.n.is_some() && !l.name.is_empty())
    }

    /// The last private tab is gone, and its files from the list.
    pub fn forget_secret(&mut self) {
        self.list.retain(|l| !l.secret);
    }

    /// The engine is gone, and what it was saving with it.
    pub fn stop_all(&mut self) {
        self.list.retain(|l| !l.name.is_empty());
        for l in self.list.iter_mut() {
            if l.n.take().is_some() {
                l.percent = -1;
            }
        }
        self.save = true;
    }
}

impl Load {
    pub fn waits(&self) -> bool {
        self.waits
    }
}

/// "3.2 MB"
fn bytes(n: u64) -> String {
    match n {
        0..1000 => format!("{n} bytes"),
        1000..1_000_000 => format!("{} KB", n.div_ceil(1000)),
        1_000_000..1_000_000_000 => format!("{}.{} MB", n / 1_000_000, n / 100_000 % 10),
        _ => format!("{}.{} GB", n / 1_000_000_000, n / 100_000_000 % 10),
    }
}

impl Ui {
    pub fn load_loads(&mut self, text: &str) {
        let Some(rest) = text.strip_prefix(HEAD) else { return };
        for (first, name) in rest.lines().filter_map(|l| l.split_once('\t')) {
            if let [when, percent, size, url] = first.splitn(4, ' ').collect::<Vec<_>>()[..] {
                let (Ok(when), Ok(percent), Ok(size)) = (when.parse(), percent.parse::<i32>(), size.parse::<u64>()) else { continue };
                self.loads.last += 1;
                self.loads.list.push(Load { id: self.loads.last, n: None, key: 0, url: url.to_string(), name: name.to_string(), when, percent: if percent == 100 { 100 } else { -1 }, waits: false, got: size, size, secret: false, there: true });
            }
        }
    }

    pub fn take_loads(&mut self) -> Option<String> {
        core::mem::take(&mut self.loads.save).then(|| {
            let mut o = format!("{HEAD}\n");
            for l in self.loads.list.iter().filter(|l| !l.secret && !l.name.is_empty()) {
                o.push_str(&format!("{} {} {} {}\t{}\n", l.when, l.percent, l.size, l.url, l.name));
            }
            o
        })
    }

    /// Files to look for, open or show, by name.
    pub fn take_file_asks(&mut self) -> Vec<(FileAsk, u32, String)> {
        core::mem::take(&mut self.loads.asks).into_iter().filter_map(|(a, id)| Some((a, id, self.loads.by_id(id)?.name.clone()))).collect()
    }

    /// Whether it was there.
    pub fn file_there(&mut self, id: u32, there: bool) {
        if let Some(l) = self.loads.by_id(id).filter(|l| l.there != there) {
            l.there = there;
            self.redraw();
        }
    }

    /// File `id` is in Downloads now: 1 under its name, `k` as "name (k)", 0 it isn't.
    pub fn file_kept(&mut self, id: u32, k: u32) {
        let Some(l) = self.loads.by_id(id) else { return };
        if k > 1 {
            l.name = match l.name.rsplit_once('.').filter(|(n, _)| !n.is_empty()) {
                Some((n, e)) => format!("{n} ({k}).{e}"),
                None => format!("{} ({k})", l.name),
            };
        }
        l.percent = if k == 0 { -1 } else { 100 };
        self.loads.save = true;
        self.redraw();
    }

    /// "from N URL"
    pub(crate) fn load_from(&mut self, n: u32, url: &str) {
        let now = self.now;
        let l = self.loads.at(n, now);
        // (No longer than it can be asked for again; none of a "data:" address.)
        l.url = if url.len() < 2000 && url.starts_with("http") { url.to_string() } else { String::new() };
    }

    /// "saving N K PERCENT WAITS GOT SIZE NAME". True: the bar under the page should say so.
    pub(crate) fn load_state(&mut self, n: u32, rest: &str) -> bool {
        let w: Vec<&str> = rest.splitn(6, ' ').collect();
        let [key, percent, waits, got, size, name] = w[..] else { return false };
        let num = |t: &str| t.parse::<u64>().unwrap_or(0);
        let (key, percent) = (num(key) as u32, percent.parse().unwrap_or(0));
        let now = self.now;
        let new = !self.loads.running().any(|l| l.n == Some(n));
        // (Stopped before it was heard of.)
        if new && name == "-" {
            return false;
        }
        let secret = self.web.secret(key) || self.model.tabs.iter().any(|t| t.key == key && t.private);
        let l = self.loads.at(n, now);
        let was = (l.percent, l.waits, l.got * 200 / l.size.max(1));
        if new {
            (l.key, l.name, l.secret) = (key, name.to_string(), secret);
        }
        (l.percent, l.waits, l.got, l.size) = (percent, waits == "1", num(got), num(size));
        let same = was == (l.percent, l.waits, l.got * 200 / l.size.max(1));
        if percent == 100 {
            // (Unknown until then, with some servers.)
            l.size = l.got;
        }
        let id = l.id;
        if percent == 100 {
            self.web.keep.push((id, name.to_string()));
        }
        if matches!(percent, 100 | -1) {
            l_done(&mut self.loads, id);
        }
        if new {
            self.web.notes.push(crate::web::Note::Saving { id, until: None });
            let over = self.loads.list.len().saturating_sub(MOST);
            let mut cut = 0;
            self.loads.list.retain(|l| l.n.is_some() || l.id == id || {
                cut += 1;
                cut > over
            });
        }
        new || !same
    }

    pub(crate) fn show_loads(&mut self) {
        self.loads.asks.extend(self.loads.list.iter().filter(|l| l.percent == 100).map(|l| (FileAsk::There, l.id)));
        self.show_panel(Panel::Downloads);
    }

    /// A tap on one of them: open it.
    pub(crate) fn open_load(&mut self, id: u32, show: bool) {
        if self.loads.by_id(id).is_some_and(|l| l.percent == 100) {
            self.loads.asks.push((if show { FileAsk::Show } else { FileAsk::Open }, id));
            self.loads.asks.push((FileAsk::There, id));
        }
    }

    /// Wait, or go on; for one that stopped: once more.
    pub(crate) fn load_again(&mut self, id: u32) {
        let Some(l) = self.loads.by_id(id) else { return };
        if let Some(n) = l.n {
            l.waits ^= true;
            let m = format!("file {n} {}", if l.waits { 1 } else { 2 });
            return self.web.out.push(m);
        }
        let l = l.clone();
        if l.percent != -1 || l.url.is_empty() {
            return;
        }
        self.loads.list.retain(|o| o.id != id);
        self.loads.save = true;
        // By a page of the same kind, or in a tab of its own.
        match self.web.any_page(l.secret) {
            Some(k) => self.web.out.push(format!("get {k} {}", l.url)),
            None => {
                self.model.open(&l.url);
                self.changed();
            }
        }
    }

    /// The cross: stop saving it, or take it off the list (the file stays).
    pub(crate) fn drop_load(&mut self, id: u32) {
        match self.loads.by_id(id).and_then(|l| l.n) {
            Some(n) => {
                self.web.out.push(format!("file {n} 0"));
                // (Who stops it needn't be told so.)
                self.web.notes.retain(|o| !matches!(o, crate::web::Note::Saving { id: i, .. } if *i == id));
            }
            None => {
                self.loads.list.retain(|l| l.id != id);
                self.loads.save = true;
            }
        }
    }

    pub(crate) fn clear_loads(&mut self) {
        self.loads.list.retain(|l| l.n.is_some());
        self.loads.save = true;
    }

    // ---- Drawing ---------------------------------------------------------------------------

    pub(crate) fn loads_panel(&mut self, c: &mut Canvas, a: Rect, k: &Colors) -> i32 {
        let list: Vec<Load> = self.loads.list.iter().rev().filter(|l| !l.name.is_empty()).cloned().collect();
        let going = self.loads.running().count();
        let sub = if going > 0 { format!("{going} on the way") } else { format!("{} file{}", list.len(), if list.len() == 1 { "" } else { "s" }) };
        let mut y = self.head(c, a, "Downloads", &sub, None, k);
        if list.is_empty() {
            return self.say_small(c, a, y, "Files you save from pages go to the folder Downloads and are listed here.", k.dim);
        }
        let rh = self.s(80);
        let card = rect(a.x, y, a.w, rh * list.len() as i32);
        self.long_card(c, card, rh, k);
        for (i, l) in list.iter().enumerate() {
            let r = rect(a.x, card.y + i as i32 * rh, a.w, rh);
            if r.and(c.clip).h > 0 {
                self.load_row(c, r, l, i > 0, k);
            }
        }
        y = card.bottom() + self.s(18);
        if list.len() > going {
            let h = self.s(56);
            self.wide_button(c, rect(a.x, y, a.w, h), "Empty this list", Act::ClearLoads, 1, k);
            y += h + self.s(12);
        }
        self.say_small(c, a, y, "The files themselves stay in Downloads.", k.dim)
    }

    fn load_row(&mut self, c: &mut Canvas, r: Rect, l: &Load, line: bool, k: &Colors) {
        let done = l.percent == 100;
        let act = Act::OpenLoad(l.id);
        let live = done && l.there;
        if live && self.pressed(act) {
            c.round(r, self.s(17), mix(k.card, k.dim, 50));
        } else if line {
            c.fill(rect(r.x + self.s(18), r.y, r.w - self.s(18), 1), k.rule);
        }
        c.icon(rect(r.x + self.s(8), r.y, self.s(44), r.h), if done { Icon::Page } else { Icon::ToTray }, self.s(30), if live || l.n.is_some() { k.accent } else { k.dim });
        let d = self.s(54);
        let site = model::host(&l.url);
        let what = match (l.n.is_some(), l.percent) {
            (true, p) => {
                let far = if l.size > 0 { format!("{} of {} · {p}%", bytes(l.got), bytes(l.size)) } else { bytes(l.got) };
                if l.waits { format!("Paused · {far}") } else { far }
            }
            (_, -1) => String::from("Stopped"),
            _ if !l.there => String::from("Moved or deleted"),
            _ => format!("{} · {}", bytes(l.size), clock::day_of(l.when, self.now)),
        };
        let what = if site.is_empty() || l.n.is_some() { what } else { format!("{what} · {site}") };
        // From the right: away with it; and what else there is to do.
        let mut end = r.right();
        let more = match (l.n.is_some(), l.percent) {
            (true, _) => Some((if l.waits { Icon::Play } else { Icon::Pause }, Act::LoadAgain(l.id))),
            (_, -1) => Some((Icon::Reload, Act::LoadAgain(l.id))).filter(|_| !l.url.is_empty()),
            _ => Some((Icon::Folder, Act::ShowLoad(l.id))).filter(|_| l.there),
        };
        if live {
            self.hit(c, r, act);
        }
        for (i, a) in [Some((Icon::Close, Act::DropLoad(l.id))), more].into_iter().flatten() {
            end -= d;
            self.small_button(c, rect(end, r.y, d, r.h), i, a, k);
        }
        let t = rect(r.x + self.s(58), r.y, end - r.x - self.s(62), 0);
        c.line(rect(t.x, r.y + self.s(11), t.w, self.s(32)), &l.name, self.s(21), false, if done && !l.there { k.dim } else { k.text });
        c.line(rect(t.x, r.y + self.s(42), t.w, self.s(24)), &what, self.s(17), false, k.dim);
        if l.n.is_some() {
            let b = rect(t.x, r.bottom() - self.s(10), t.w, self.s(4).max(2));
            c.round(b, b.h / 2, k.field);
            if l.size > 0 {
                c.round(rect(b.x, b.y, (b.w * l.percent.clamp(0, 100) / 100).max(b.h), b.h), b.h / 2, if l.waits { k.dim } else { k.accent });
            }
        }
    }
}

fn l_done(all: &mut Loads, id: u32) {
    if let Some(l) = all.by_id(id) {
        (l.n, l.waits) = (None, false);
    }
    all.save = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::Note;

    fn start() -> (Ui, u32) {
        let mut ui = Ui::new("");
        ui.resize(1536, 890, 60, 230, 1000);
        ui.engine_says("ready");
        ui.model.go("https://a.org/");
        ui.draw(&mut alloc::vec![0; 1536 * 890]);
        ui.follow();
        ui.take_messages();
        let k = ui.model.tab().key;
        (ui, k)
    }

    #[test]
    fn a_file_is_listed_paused_and_opened() {
        let (mut ui, k) = start();
        ui.engine_says("from 3 https://a.org/plan.pdf");
        assert!(ui.web.notes.is_empty(), "not before the person said yes");
        ui.engine_says(&format!("saving 3 {k} 20 0 2000000 10000000 plan.pdf"));
        assert_eq!(ui.keep(), 2);
        let id = ui.loads.list[0].id;
        ui.act(Act::Downloads);
        ui.act(Act::LoadAgain(id));
        ui.act(Act::LoadAgain(id));
        assert_eq!(ui.take_messages(), ["file 3 1", "file 3 2"]);
        ui.engine_says(&format!("saving 3 {k} 100 0 10000000 10000000 plan.pdf"));
        assert_eq!(ui.take_saved(), [(id, "plan.pdf".to_string())]);
        ui.file_kept(id, 2);
        assert_eq!(ui.loads.list[0].name, "plan (2).pdf");
        ui.act(Act::Downloads);
        ui.tick(5);
        ui.tick(9000);
        // (A question comes before what is only said.)
        ui.engine_says(&format!("ask 9 {k} 3 other.txt"));
        ui.act(Act::Note(false));
        assert_eq!(ui.take_messages(), ["answer 9 0"]);
        ui.act(Act::Note(true));
        assert_eq!(ui.take_file_asks(), [(FileAsk::Open, id, "plan (2).pdf".into()), (FileAsk::There, id, "plan (2).pdf".into())]);
        assert!(ui.web.notes.is_empty() && ui.keep() == 0);
        // Written down, and there again next time.
        let t = ui.take_loads().unwrap();
        let mut new = Ui::new("");
        new.load_loads(&t);
        assert_eq!((new.loads.list[0].name.as_str(), new.loads.list[0].percent, new.loads.list[0].size), ("plan (2).pdf", 100, 10_000_000));
        // Stopped with the cross: nothing more is said, and one never heard of isn't listed.
        ui.engine_says(&format!("saving 8 {k} 10 0 1 10 d.txt"));
        let d = ui.loads.list.iter().find(|l| l.n == Some(8)).unwrap().id;
        ui.act(Act::DropLoad(d));
        assert_eq!(ui.take_messages(), ["file 8 0"]);
        ui.engine_says(&format!("saving 8 {k} -1 0 1 10 -"));
        ui.engine_says(&format!("saving 7 {k} -1 0 0 0 -"));
        assert!(ui.web.notes.is_empty());
        assert_eq!((ui.loads.by_id(d).unwrap().percent, ui.loads.by_id(d).unwrap().name.as_str()), (-1, "d.txt"));
        assert!(ui.loads.list.iter().all(|l| l.name != "-"));
        ui.act(Act::DropLoad(d));
        ui.engine_says(&format!("saving 4 {k} 100 0 5 5 c.txt"));
        ui.tick(20_000);
        assert_eq!(ui.web.notes.len(), 1);
        ui.tick(30_000);
        assert!(ui.web.notes.is_empty());
        ui.loads.list.pop();
        // Another file with the engine's same number, later, is another.
        ui.engine_says(&format!("saving 3 {k} 5 0 5 100 b.txt"));
        assert_eq!(ui.loads.list.len(), 2);
    }

    #[test]
    fn one_that_stopped_can_be_asked_for_again() {
        let (mut ui, k) = start();
        ui.engine_says("from 1 https://a.org/x.zip");
        ui.engine_says(&format!("saving 1 {k} -1 0 5 100 x.zip"));
        let id = ui.loads.list[0].id;
        ui.act(Act::LoadAgain(id));
        assert_eq!(ui.take_messages(), [format!("get {k} https://a.org/x.zip")]);
        assert!(ui.loads.list.is_empty());
        // The engine ends: what it was saving stopped.
        ui.engine_says(&format!("saving 2 {k} 5 0 5 100 y.zip"));
        ui.engine_gone(crate::web::Engine::Stopped);
        assert_eq!((ui.loads.list[0].percent, ui.loads.list[0].n), (-1, None));
    }

    #[test]
    fn a_closed_tab_stays_open_out_of_sight_until_its_file_is_there() {
        let (mut ui, k) = start();
        ui.engine_says(&format!("saving 1 {k} 5 0 5 100 x.zip"));
        ui.model.open("");
        ui.act(Act::CloseTab(0));
        ui.draw(&mut alloc::vec![0; 1536 * 890]);
        ui.follow();
        assert_eq!(ui.take_messages(), [format!("go {k} about:blank"), format!("hide {k}")]);
        ui.follow();
        assert!(ui.take_messages().is_empty());
        ui.engine_says(&format!("saving 1 {k} 100 0 100 100 x.zip"));
        ui.follow();
        assert_eq!(ui.take_messages(), [format!("close {k}")]);
    }

    #[test]
    fn files_of_private_tabs_leave_the_list_with_them() {
        let (mut ui, _) = start();
        ui.model.open_private("https://p.org/");
        let p = ui.model.tab().key;
        ui.engine_says(&format!("saving 1 {p} 5 0 5 100 x.zip"));
        assert!(!ui.take_loads().is_some_and(|t| t.contains("x.zip")));
        assert!(matches!(ui.web.notes[..], [Note::Saving { .. }]));
        ui.engine_says(&format!("saving 1 {p} 100 0 100 100 x.zip"));
        ui.loads.save = true;
        assert!(!ui.take_loads().unwrap().contains("x.zip"));
    }
}
