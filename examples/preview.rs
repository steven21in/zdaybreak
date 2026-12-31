//! Draws the browser on a PC into PPM pictures, to look at a change without Zarus OS:
//! `cargo run --release --example preview --target x86_64-unknown-linux-gnu -- OUT_DIR`

use browser_ui::model::{Layout, SAMPLE};
use browser_ui::ui::{Act, Key, Set, Ui, Writing};
use std::io::Write;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let shot = |name: &str, f: &dyn Fn(&mut Ui)| {
        let (w, h) = (1536, 890);
        let mut ui = Ui::new("");
        ui.resize(w, h, 60, 230, 1000);
        ui.hour = 19;
        ui.date = "Wednesday 23 December".into();
        f(&mut ui);
        let mut px = vec![0u32; (w * h) as usize];
        let t = std::time::Instant::now();
        ui.draw(&mut px);
        println!("{name}: {:?}", t.elapsed());
        let mut b = format!("P6 {w} {h} 255\n").into_bytes();
        px.iter().for_each(|p| b.extend_from_slice(&p.to_be_bytes()[1..]));
        std::fs::File::create(format!("{out}/{name}.ppm")).unwrap().write_all(&b).unwrap();
    };
    let tabs = |ui: &mut Ui| {
        for u in [SAMPLE, "https://doc.rust-lang.org/book/", "https://weather.example/"] {
            ui.model.open(u);
        }
    };
    let marks = |ui: &mut Ui| {
        let m = &mut ui.model.marks;
        let news = m.add(0, "News", "");
        for (n, u) in [("The Daily", "https://daily.example/"), ("World news", "https://world.example/today"), ("Science", "https://science.example/")] {
            m.add(news, n, u);
        }
        let work = m.add(0, "Work", "");
        m.add(work, "Projects", "");
        for (n, u) in [("Rust handbook", "https://doc.rust-lang.org/book/"), ("Mail", "https://mail.example/"), ("Weather", "https://weather.example/")] {
            m.add(0, n, u);
        }
    };
    shot("start", &|ui| {
        tabs(ui);
        marks(ui);
        ui.act(Act::Tab(0));
    });
    shot("star", &|ui| {
        marks(ui);
        ui.model.go("https://trails.example/ridge");
        ui.keyboard = true;
        ui.act(Act::Mark);
    });
    shot("star-keys", &|ui| {
        marks(ui);
        ui.act(Act::Set(Set::Look(0)));
        ui.model.go("https://trails.example/ridge");
        ui.act(Act::Mark);
        ui.act(Act::Pick);
        ui.act(Act::Write(Writing::Folder));
    });
    shot("folder", &|ui| {
        marks(ui);
        ui.act(Act::Tab(0));
        ui.draw(&mut vec![0u32; 1536 * 890]);
        ui.act(Act::Folder(2));
    });
    shot("marks", &|ui| {
        marks(ui);
        ui.model.go(SAMPLE);
        ui.act(Act::Marks(0));
    });
    shot("edit", &|ui| {
        marks(ui);
        ui.model.go(SAMPLE);
        ui.act(Act::Edit(8));
    });
    shot("tools", &|ui| {
        marks(ui);
        ui.model.go(SAMPLE);
        ui.act(Act::MarkTools);
        ui.set_files("bookmarks_30_12_2026.html\n");
    });
    shot("menu", &|ui| {
        tabs(ui);
        marks(ui);
        ui.keyboard = true;
        ui.act(Act::Tab(1));
        ui.act(Act::Find(true));
        "ridge".chars().for_each(|c| ui.key(Key::Char(c)));
        ui.act(Act::Menu);
    });
    shot("find-light", &|ui| {
        tabs(ui);
        ui.act(Act::Set(Set::Look(0)));
        ui.act(Act::Tab(1));
        ui.act(Act::Find(true));
        "ridge".chars().for_each(|c| ui.key(Key::Char(c)));
    });
    shot("private", &|ui| {
        tabs(ui);
        marks(ui);
        ui.keyboard = true;
        ui.act(Act::NewPrivate);
    });
    // (As from the engine and its files.)
    let now = 155_591 * 86_400 + 14 * 3600;
    let past = format!(
        "LZHISTORY1 4\n{} https://doc.rust-lang.org/book/\tThe Rust Programming Language\n{} https://weather.example/week\tThe week's weather\n{} https://trails.example/ridge\tA weekend on the ridge trail\n{} https://news.example/\t\nEND\n",
        now - 90_000, now - 86_400, now - 4000, now - 60
    );
    shot("history", &|ui| {
        marks(ui);
        ui.set_clock(now);
        ui.load_past([&past, ""]);
        ui.model.go(SAMPLE);
        ui.act(Act::History);
    });
    shot("clear", &|ui| {
        ui.set_clock(now);
        ui.load_past([&past, ""]);
        ui.model.go(SAMPLE);
        ui.act(Act::ClearPage);
        ui.act(Act::Clear(0));
    });
    shot("downloads", &|ui| {
        ui.set_clock(now);
        ui.load_loads(&format!("LZFILES1\n{} 100 820000 https://a.example/m.pdf\tMap of the ridge.pdf\n{} -1 0 https://a.example/s.zip\tPhotos from the weekend.zip\n{} 100 4100 https://a.example/g\tGear list.txt\n", now - 90_000, now - 500, now - 90));
        ui.model.go(SAMPLE);
        ui.engine_says("from 1 https://videos.example/w.mp4");
        ui.engine_says("saving 1 1 62 0 62000000 100000000 Walk.mp4");
        ui.act(Act::Downloads);
        ui.file_there(3, false);
    });
    shot("page", &|ui| {
        tabs(ui);
        ui.act(Act::Tab(1));
        ui.act(Act::Tune);
    });
    shot("side", &|ui| {
        tabs(ui);
        ui.model.tabs[3].pinned = true;
        ui.act(Act::Tab(1));
        ui.act(Act::Set(Set::Layout(Layout::Side)));
        ui.act(Act::Shield);
    });
    shot("typing", &|ui| {
        tabs(ui);
        ui.act(Act::Set(Set::Look(0)));
        ui.act(Act::Address);
        "zarus".chars().for_each(|c| ui.act(Act::Key(c)));
    });
    shot("bottom", &|ui| {
        tabs(ui);
        ui.act(Act::Set(Set::Layout(Layout::Bottom)));
        ui.act(Act::Split);
        ui.act(Act::Set(Set::Accent(1)));
    });
    // What was blocked: the pop-up, the list, and the switch.
    let blocked = |ui: &mut Ui| {
        ui.engine_says("ready");
        ui.model.go("https://news.example/");
        let k = ui.model.tab().key;
        ui.draw(&mut vec![0u32; 1536 * 890]);
        ui.follow();
        for m in ["blocked K 0", "stopped K 5 script securepubads.g.doubleclick.net", "stopped K 2 image ads.example", "stopped K 3 script google-analytics.com", "stopped K 1 xhr google-analytics.com", "stopped K 1 ping t.example", "blocked K 12"] {
            ui.engine_says(&m.replace('K', &k.to_string()));
        }
    };
    shot("popup", &|ui| blocked(ui));
    shot("blocked", &|ui| {
        blocked(ui);
        ui.act(Act::Blocked(true));
    });
    shot("site", &|ui| {
        blocked(ui);
        ui.act(Act::Set(Set::Look(0)));
        ui.act(Act::Shield);
    });
    // Saved passwords: a pretend keeper (src/vault.rs), in different states.
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static STATE: AtomicU64 = AtomicU64::new(0);
    fn keeper(op: u64, b: &mut [u8], _: usize) -> u64 {
        let t = match op {
            0 => return STATE.load(Relaxed),
            6 => "1 https://mail.example\tada.walker@mail.example\t9\n2 https://www.trails.example\tadawalker\t9\n3 https://daily.example\tada.walker@mail.example\t9\n4 https://shop.example\t\t9\n",
            7 => "1 https://mail.example\tada.walker@mail.example\t9\n5 https://mail.example\twork@mail.example\t9\n",
            8 => "seven green lanterns",
            _ => return if op == 16 { 0 } else { 1 },
        };
        b[..t.len()].copy_from_slice(t.as_bytes());
        t.len() as u64
    }
    let vault = |ui: &mut Ui, state: u64, light: bool| {
        STATE.store(state, Relaxed);
        ui.set_vault(keeper);
        ui.keyboard = true;
        if light {
            ui.act(Act::Set(Set::Look(0)));
        }
        ui.model.go("https://mail.example/");
        ui.engine_says("ready");
        ui.draw(&mut vec![0u32; 1536 * 890]);
        ui.follow();
        ui.model.tab().key
    };
    shot("keys-offer", &|ui| {
        let k = vault(ui, 64 + 8 + 16, true);
        ui.engine_says(&format!("signed {k} https://mail.example ada.walker@mail.example\u{2028}x"));
    });
    shot("keys-new", &|ui| {
        let k = vault(ui, 64 + 8 + 16, true);
        ui.engine_says(&format!("signed {k} https://mail.example ada.walker@mail.example\u{2028}x"));
        ui.act(Act::KeepLogin(2));
        ui.key(Key::Char('a'));
        ui.act(Act::UnlockGo);
        ui.key(Key::Char('a'));
        ui.act(Act::UnlockGo);
    });
    shot("keys-fill", &|ui| {
        let k = vault(ui, 64 + 8 + 16 + 3, true);
        ui.engine_says(&format!("login {k} 1 400 200 420 56 https://mail.example"));
    });
    shot("keys-you", &|ui| {
        let k = vault(ui, 64 + 8 + 16 + 3, false);
        ui.engine_says(&format!("login {k} 1 400 200 420 56 https://mail.example"));
        STATE.store(64 + 8 + 16 + 3 + 128, Relaxed);
        ui.act(Act::FillIn(1));
        "123".chars().for_each(|c| ui.key(Key::Char(c)));
    });
    shot("keys-panel", &|ui| {
        vault(ui, 64 + 8 + 16 + 7, false);
        ui.act(Act::Keys);
        ui.act(Act::KeyRow(2));
        ui.act(Act::ShowKey);
        ui.act(Act::CopyKey(false));
    });
    shot("keys-locked", &|ui| {
        vault(ui, 64 + 8 + 1, true);
        ui.keyboard = false;
        ui.act(Act::Keys);
    });
    shot("keys-master", &|ui| {
        vault(ui, 64 + 8 + 16 + 7, true);
        ui.act(Act::NewMaster);
    });
    shot("startpanel", &|ui| {
        ui.act(Act::Tune);
        ui.act(Act::Page(2));
    });
}
