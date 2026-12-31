//! The bookmarks: pages and folders, each in a folder (0: the bookmarks bar). They have a
//! file of their own, and go to and come from other browsers as the HTML file that all of
//! them write.

use crate::model::{host, title_of};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: u32,
    pub parent: u32,
    /// Empty for a folder.
    pub url: String,
    /// Empty: named by its address.
    pub name: String,
}

impl Mark {
    pub fn is_folder(&self) -> bool {
        self.url.is_empty()
    }
    pub fn title(&self) -> String {
        if self.name.is_empty() { title_of(&self.url) } else { self.name.clone() }
    }
}

/// All of them; those of one folder stand in the order they are shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    list: Vec<Mark>,
    last: u32,
}

const HEAD: &str = "LZMARKS1 ";

/// One line: what would break the file's lines apart is left out.
fn plain(t: &str) -> String {
    t.split(char::is_control).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ").trim().to_string()
}

impl Marks {
    pub fn get(&self, id: u32) -> Option<&Mark> {
        self.list.iter().find(|m| m.id == id)
    }

    /// The pages in it, wherever they are.
    pub fn count(&self) -> usize {
        self.list.iter().filter(|m| !m.is_folder()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn at(&self, url: &str) -> Option<u32> {
        self.list.iter().find(|m| !url.is_empty() && m.url == url).map(|m| m.id)
    }

    /// What is in folder `p`: its folders, then its pages.
    pub fn inside(&self, p: u32) -> Vec<Mark> {
        let part = |f: bool| self.list.iter().filter(move |m| m.parent == p && m.is_folder() == f).cloned();
        part(true).chain(part(false)).collect()
    }

    /// Every folder, as a tree: how deep, which.
    pub fn folders(&self) -> Vec<(i32, Mark)> {
        let mut out = Vec::new();
        self.tree(0, 0, &mut out);
        out
    }

    fn tree(&self, p: u32, deep: i32, out: &mut Vec<(i32, Mark)>) {
        for m in self.list.iter().filter(|m| m.parent == p && m.is_folder()) {
            out.push((deep, m.clone()));
            self.tree(m.id, deep + 1, out);
        }
    }

    pub fn folder_name(&self, id: u32) -> String {
        self.get(id).map_or(String::from("Bookmarks bar"), Mark::title)
    }

    /// Is `id` the folder `top`, or somewhere in it?
    pub fn within(&self, mut id: u32, top: u32) -> bool {
        while id != top {
            match self.get(id) {
                Some(m) => id = m.parent,
                None => return false,
            }
        }
        true
    }

    /// A page, or a folder (no address), at the end of folder `parent`.
    pub fn add(&mut self, parent: u32, name: &str, url: &str) -> u32 {
        let parent = if self.get(parent).is_some_and(Mark::is_folder) { parent } else { 0 };
        self.last += 1;
        let name = plain(name).chars().take(200).collect();
        self.list.push(Mark { id: self.last, parent, url: plain(url), name });
        self.last
    }

    pub fn rename(&mut self, id: u32, name: &str) {
        let name = plain(name);
        if let Some(m) = self.list.iter_mut().find(|m| m.id == id && !name.is_empty()) {
            m.name = name;
        }
    }

    pub fn set_url(&mut self, id: u32, url: &str) {
        let url = plain(url);
        if let Some(m) = self.list.iter_mut().find(|m| m.id == id && !m.is_folder() && !url.is_empty()) {
            m.url = url;
        }
    }

    /// With all that is in it.
    pub fn remove(&mut self, id: u32) {
        let gone: Vec<u32> = self.list.iter().map(|m| m.id).filter(|m| self.within(*m, id)).collect();
        self.list.retain(|m| !gone.contains(&m.id));
    }

    /// To the end of folder `to` (not into itself).
    pub fn put_in(&mut self, id: u32, to: u32) {
        if (to != 0 && !self.get(to).is_some_and(Mark::is_folder)) || self.within(to, id) {
            return;
        }
        if let Some(i) = self.list.iter().position(|m| m.id == id) {
            let mut m = self.list.remove(i);
            m.parent = to;
            self.list.push(m);
        }
    }

    /// Where `other` is, which moves aside (both in the same folder).
    pub fn swap_to(&mut self, id: u32, other: u32) {
        let at = |id| self.list.iter().position(|m| m.id == id);
        if let (Some(a), Some(b)) = (at(id), at(other)) {
            let m = self.list.remove(a);
            self.list.insert(b, m);
        }
    }

    /// Those with every word of `q` in their name or address.
    pub fn find(&self, q: &str) -> Vec<Mark> {
        let q = q.to_lowercase();
        let has = |m: &&Mark| {
            let t = format!("{} {}", m.title(), m.url).to_lowercase();
            q.split_whitespace().all(|w| t.contains(w))
        };
        self.list.iter().filter(has).cloned().collect()
    }

    // ---- Their file ------------------------------------------------------------------------

    /// `turn`: counts the times it was written. The end is marked, so a file that was cut
    /// short is known.
    pub fn save(&self, turn: u32) -> String {
        let mut o = format!("{HEAD}{turn}\n");
        for m in &self.list {
            o.push_str(&format!("{} {} {}\t{}\n", m.id, m.parent, if m.is_folder() { "-" } else { &m.url }, m.name));
        }
        o.push_str("END\n");
        o
    }

    /// The bookmarks and their `turn`; None: no such file, or not all of it.
    pub fn load(text: &str) -> Option<(Marks, u32)> {
        let (head, rest) = text.split_once('\n')?;
        let turn = head.strip_prefix(HEAD)?.parse().ok()?;
        let rest = rest.strip_suffix("END\n")?;
        let mut all = Marks::default();
        for (first, name) in rest.lines().filter_map(|l| l.split_once('\t')) {
            let mut w = first.splitn(3, ' ');
            let (Some(Ok(id)), Some(Ok(parent)), Some(url)) = (w.next().map(str::parse), w.next().map(str::parse), w.next()) else { continue };
            if id != 0 && all.get(id).is_none() {
                all.last = all.last.max(id);
                all.list.push(Mark { id, parent, url: if url == "-" { String::new() } else { url.to_string() }, name: name.to_string() });
            }
        }
        // Whatever is in no folder, or in a ring of them, goes to the bar.
        for i in 0..all.list.len() {
            let (mut at, mut steps) = (all.list[i].parent, 0);
            while at != 0 && steps <= all.list.len() {
                at = all.get(at).filter(|m| m.is_folder()).map_or(u32::MAX, |m| m.parent);
                steps += if at == u32::MAX { all.list.len() + 1 } else { 1 };
            }
            if at != 0 {
                all.list[i].parent = 0;
            }
        }
        Some((all, turn))
    }

    // ---- Other browsers --------------------------------------------------------------------

    pub fn to_html(&self) -> String {
        let mut o = String::from("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n    <DT><H3 PERSONAL_TOOLBAR_FOLDER=\"true\">Bookmarks bar</H3>\n");
        self.html_of(0, 1, &mut o);
        o.push_str("</DL><p>\n");
        o
    }

    fn html_of(&self, p: u32, deep: usize, o: &mut String) {
        let gap = "    ".repeat(deep);
        o.push_str(&format!("{gap}<DL><p>\n"));
        for m in self.inside(p) {
            let name = escape(&m.title());
            if m.is_folder() {
                o.push_str(&format!("{gap}    <DT><H3>{name}</H3>\n"));
                self.html_of(m.id, deep + 1, o);
            } else {
                o.push_str(&format!("{gap}    <DT><A HREF=\"{}\">{name}</A>\n", escape(&m.url)));
            }
        }
        o.push_str(&format!("{gap}</DL><p>\n"));
    }

    /// Bring in what such a file holds: into a folder "Imported", or onto the bar if there
    /// are no bookmarks yet. Returns how many pages, and that folder.
    pub fn bring_in(&mut self, html: &str) -> (usize, u32) {
        let mut new = Marks { list: Vec::new(), last: self.last };
        let top = if self.is_empty() { 0 } else { new.add(0, "Imported", "") };
        // The folder each open <DL> belongs to; and the one its <H3> named just before.
        let (mut open, mut next, mut n) = (Vec::new(), top, 0);
        let mut rest = html;
        while let Some(i) = rest.find('<') {
            rest = &rest[i + 1..];
            let Some(end) = tag_end(rest) else { break };
            let (tag, after) = (&rest[..end], &rest[end + 1..]);
            rest = after;
            let name = tag.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or("");
            let parent = open.last().copied().unwrap_or(top);
            if name.eq_ignore_ascii_case("DL") {
                open.push(next);
            } else if name.eq_ignore_ascii_case("/DL") {
                open.pop();
                next = open.last().copied().unwrap_or(top);
            } else if name.eq_ignore_ascii_case("H3") {
                let bar = attribute(tag, "PERSONAL_TOOLBAR_FOLDER").is_some_and(|v| v.eq_ignore_ascii_case("true"));
                next = if bar { parent } else { new.add(parent, &unescape(until(after, "</H3")), "") };
            } else if name.eq_ignore_ascii_case("A") {
                // (No scripts, and no pages of the other browser's own.)
                let url = attribute(tag, "HREF").map(unescape).unwrap_or_default();
                if url.starts_with("https://") || url.starts_with("http://") {
                    let title = unescape(until(after, "</A"));
                    new.add(parent, if title == url { "" } else { &title }, &url);
                    n += 1;
                }
            }
        }
        if n > 0 {
            self.last = new.last;
            self.list.append(&mut new.list);
        }
        (n, top)
    }
}

/// Where the tag at the start of `t` ends: its '>', but not one in quotes.
fn tag_end(t: &str) -> Option<usize> {
    let mut quoted = false;
    t.bytes().position(|c| {
        quoted ^= c == b'"';
        c == b'>' && !quoted
    })
}

fn until<'a>(t: &'a str, end: &str) -> &'a str {
    let at = t.as_bytes().windows(end.len()).position(|w| w.eq_ignore_ascii_case(end.as_bytes()));
    &t[..at.unwrap_or(0)]
}

/// The value of `name="value"` in a tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(i) = rest.find("=\"") {
        let key = rest[..i].rsplit(|c: char| c.is_whitespace()).next().unwrap_or("");
        let value = &rest[i + 2..];
        let end = value.find('"')?;
        if key.eq_ignore_ascii_case(name) {
            return Some(&value[..end]);
        }
        rest = &value[end + 1..];
    }
    None
}

fn escape(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unescape(t: &str) -> String {
    let (mut out, mut rest) = (String::new(), t);
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let known = rest.find(';').filter(|e| *e < 10).and_then(|e| {
            let c = match &rest[..e] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                n => {
                    let n = n.strip_prefix('#')?;
                    let n = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?;
                    char::from_u32(n)?
                }
            };
            Some((c, e))
        });
        match known {
            Some((c, e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    plain(&out)
}

/// What stands under a bookmark's name.
pub fn under(url: &str) -> String {
    let h = host(url);
    url.split_once("://").and_then(|(_, r)| r.split_once('/')).filter(|(_, p)| !p.is_empty()).map_or(h.to_string(), |(_, p)| format!("{h}/{p}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> (Marks, u32, u32) {
        let mut m = Marks::default();
        m.add(0, "News", "https://news.org/");
        let work = m.add(0, "Work", "");
        let deep = m.add(work, "R & D", "");
        m.add(deep, "A \"b\" <c>", "https://a.org/?x=1&y=2");
        m.add(0, "", "https://plain.org/");
        (m, work, deep)
    }

    #[test]
    fn folders_first_moves_and_removes() {
        let (mut m, work, deep) = some();
        let names = |m: &Marks, p| m.inside(p).iter().map(Mark::title).collect::<Vec<_>>();
        assert_eq!(names(&m, 0), ["Work", "News", "plain.org"]);
        let (news, plain) = (m.at("https://news.org/").unwrap(), m.at("https://plain.org/").unwrap());
        m.swap_to(plain, news);
        assert_eq!(names(&m, 0), ["Work", "plain.org", "News"]);
        m.swap_to(plain, news);
        assert_eq!(names(&m, 0), ["Work", "News", "plain.org"]);
        // Never into itself, or into a page.
        m.put_in(work, deep);
        m.put_in(work, news);
        assert_eq!(m.get(work).unwrap().parent, 0);
        m.put_in(news, deep);
        assert_eq!(names(&m, deep), ["A \"b\" <c>", "News"]);
        assert_eq!(m.folders().iter().map(|f| f.0).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(m.find("a.org B").len(), 1);
        m.remove(work);
        assert_eq!((m.count(), names(&m, 0)), (1, ["plain.org".to_string()].to_vec()));
    }

    #[test]
    fn the_file_comes_back_and_a_broken_one_does_no_harm() {
        let (m, _, _) = some();
        let t = m.save(7);
        assert_eq!(Marks::load(&t), Some((m, 7)));
        for cut in 0..t.len() - 1 {
            assert_eq!(Marks::load(&t[..cut]), None, "cut at {cut}");
        }
        // A ring, a folder that isn't there, a page as a folder.
        let (m, _) = Marks::load("LZMARKS1 1\n1 2 -\ta\n2 1 -\tb\n3 9 https://c.org/\tc\n4 3 https://d.org/\td\nx\n5 y z\tq\nEND\n").unwrap();
        assert_eq!(m.list.len(), 4);
        assert_eq!(m.folders().len(), 2);
        assert_eq!(m.inside(0).len() + m.inside(1).len() + m.inside(2).len(), 4);
        m.list.iter().for_each(|k| assert!(m.within(k.id, 0)));
    }

    #[test]
    fn to_another_browser_and_back() {
        let (m, _, _) = some();
        let mut n = Marks::default();
        assert_eq!(n.bring_in(&m.to_html()), (3, 0));
        assert_eq!(n.to_html(), m.to_html());
        assert_eq!(n.at("https://a.org/?x=1&y=2").and_then(|i| n.get(i)).unwrap().name, "A \"b\" <c>");
        // As Chrome and Firefox write it; into a folder, as there are some already.
        let html = "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<H1>Bookmarks</H1>\n<DL><p>\n<DT><H3 ADD_DATE=\"1\" PERSONAL_TOOLBAR_FOLDER=\"true\">Bookmarks</H3>\n<DL><p>\n<DT><A HREF=\"https://x.org/\" ICON=\"data:image/png;base64,AA>=\">X &#39;s caf\u{e9}</A>\n<DT><H3>Sub</H3>\n<DL><p>\n<DT><A HREF=\"javascript:alert(1)\">bad</A>\n<DT><a href=\"http://y.org/a\">Y</a>\n</DL><p>\n<DT><A HREF=\"https://z.org/\">Z</A>\n</DL><p>\n</DL><p>\n";
        let (count, top) = n.bring_in(html);
        assert_eq!(count, 3);
        assert_eq!(n.inside(top).iter().map(Mark::title).collect::<Vec<_>>(), ["Sub", "X 's caf\u{e9}", "Z"]);
        assert_eq!(n.inside(n.inside(top)[0].id)[0].url, "http://y.org/a");
        let before = n.clone();
        for odd in ["", "<", "<A HREF=\"", "</DL></DL><H3>", "<DL><H3>x<A HREF=\"https:", "&&&;<a>"] {
            assert_eq!(n.bring_in(odd).0, 0);
        }
        assert_eq!(n, before);
    }
}
