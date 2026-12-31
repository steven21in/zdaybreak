//! browser.exe: Zarus OS's side of the browser (see lib.rs for what it draws and does).
//! A window from the desktop (lzgui, src/user/gui.rs), whose title bar it draws itself,
//! its touches and keys, the clock, and the file that keeps tabs and choices.
//!
//! Build: cargo build --release   (in this folder), then copy
//! target/x86_64-pc-windows-msvc/release/browser.exe to apps/bin/browser.exe

#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use browser_ui::bookmarks::Ask;
use browser_ui::loads::FileAsk;
use browser_ui::ui::{Act, Key, Set, Ui};
use browser_ui::web::{Engine, Picture};
use core::ffi::c_void;
use core::ptr::{null, null_mut};

type Handle = *mut c_void;
use lzapp::calls::*;
use lzapp::gui::*;

lzapp::program!();

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn VirtualAlloc(addr: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut u8;
    fn GetTickCount64() -> u64;
    fn GetSystemTimeAsFileTime(t: *mut u64);
    fn GetTimeZoneInformation(z: *mut [i32; 43]) -> u32;
    fn CreateFileW(name: *const u16, access: u32, share: u32, sec: *const c_void, how: u32, flags: u32, like: Handle) -> Handle;
    fn GetFileSize(h: Handle, high: *mut u32) -> u32;
    fn ReadFile(h: Handle, buf: *mut u8, len: u32, got: *mut u32, ov: *mut c_void) -> i32;
    fn WriteFile(h: Handle, buf: *const u8, len: u32, put: *mut u32, ov: *mut c_void) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn GetStdHandle(which: u32) -> Handle;
    fn ExitProcess(code: u32) -> !;
}

// ---- What Rust needs without a C library ------------------------------------------------

struct Heap(linked_list_allocator::LockedHeap);
const ARENA: usize = 48 << 20;

unsafe impl core::alloc::GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        let mut h = self.0.lock();
        if h.size() == 0 {
            // MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE
            let p = unsafe { VirtualAlloc(null_mut(), ARENA, 0x3000, 4) };
            if p.is_null() {
                return p;
            }
            unsafe { h.init(p, ARENA) };
        }
        h.allocate_first_fit(layout).map_or(null_mut(), |p| p.as_ptr())
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: core::alloc::Layout) {
        unsafe { self.0.lock().deallocate(core::ptr::NonNull::new_unchecked(ptr), layout) };
    }
}

#[global_allocator]
static HEAP: Heap = Heap(linked_list_allocator::LockedHeap::empty());

fn say(t: &str) {
    let mut n = 0;
    unsafe { WriteFile(GetStdHandle(-12i32 as u32), t.as_ptr(), t.len() as u32, &mut n, null_mut()) };
}

#[panic_handler]
fn panic(i: &core::panic::PanicInfo) -> ! {
    say(&format!("browser: {i}\n"));
    unsafe { ExitProcess(255) }
}

#[unsafe(no_mangle)]
pub static _fltused: i32 = 0;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn memcpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    unsafe { core::arch::asm!("rep movsb", inout("rcx") n => _, inout("rdi") d => _, inout("rsi") s => _, options(nostack, preserves_flags)) };
    d
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn memmove(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    unsafe {
        if (d as usize).wrapping_sub(s as usize) >= n {
            return memcpy(d, s, n);
        }
        // Overlapping, the target later: from the end.
        let (d8, s8) = (d.cast::<u8>(), s.cast::<u8>());
        let mut i = n;
        while i > 0 {
            i -= 1;
            d8.add(i).write_volatile(s8.add(i).read_volatile());
        }
    }
    d
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn memset(d: *mut c_void, c: i32, n: usize) -> *mut c_void {
    unsafe { core::arch::asm!("rep stosb", inout("rcx") n => _, inout("rdi") d => _, in("al") c as u8, options(nostack, preserves_flags)) };
    d
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let (a, b) = (a.cast::<u8>(), b.cast::<u8>());
    for i in 0..n {
        let (x, y) = unsafe { (a.add(i).read_volatile(), b.add(i).read_volatile()) };
        if x != y {
            return x as i32 - y as i32;
        }
    }
    0
}

// Big stack frames ask for this first (size in rax, to be kept). Zarus OS maps a
// program's whole stack at the start, so there is nothing to grow.
core::arch::global_asm!(".globl __chkstk", "__chkstk:", "ret");

/// Named by the unwind tables in Rust's own libraries; a panic ends the program instead.
#[unsafe(no_mangle)]
pub extern "C" fn __CxxFrameHandler3() -> i32 {
    unsafe { ExitProcess(255) }
}

// ---- The file that keeps tabs and choices -------------------------------------------------

/// In the browser's own private folder (every program's C:\ is one).
const FILE: &str = "C:\\BROWSER.INI";
/// The bookmarks, written to each in turn: a power cut spoils only the older one.
const MARKS: [&str; 2] = ["C:\\MARKS-A.TXT", "C:\\MARKS-B.TXT"];
/// History, the same way; and the list of what was saved.
const PAST: [&str; 2] = ["C:\\HISTORY-A.TXT", "C:\\HISTORY-B.TXT"];
const LOADS: &str = "C:\\SAVED.TXT";
/// The largest file of bookmarks that is brought in (they carry the sites' icons too).
const HTML_MAX: usize = 8 << 20;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const CREATE_ALWAYS: u32 = 2;
const OPEN_EXISTING: u32 = 3;

fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}

fn open(file: &str, access: u32, how: u32) -> Option<Handle> {
    let h = unsafe { CreateFileW(wide(file).as_ptr(), access, 0, null(), how, 0x80, null_mut()) };
    (h as isize != -1 && !h.is_null()).then_some(h)
}

fn load(file: &str) -> String {
    let Some(h) = open(file, GENERIC_READ, OPEN_EXISTING) else { return String::new() };
    let size = unsafe { GetFileSize(h, null_mut()) }.min(8 << 20) as usize;
    let mut b = alloc::vec![0u8; size];
    let mut got = 0;
    unsafe {
        ReadFile(h, b.as_mut_ptr(), size as u32, &mut got, null_mut());
        CloseHandle(h);
    }
    b.truncate(got as usize);
    String::from_utf8(b).unwrap_or_default()
}

fn save(file: &str, t: &str) -> bool {
    let Some(h) = open(file, GENERIC_WRITE, CREATE_ALWAYS) else {
        say(&format!("browser: can't save {file}\n"));
        return false;
    };
    let mut put = 0;
    let ok = unsafe { WriteFile(h, t.as_ptr(), t.len() as u32, &mut put, null_mut()) } != 0 && put as usize == t.len();
    unsafe { CloseHandle(h) };
    if !ok {
        say(&format!("browser: can't save {file}\n"));
    }
    ok
}

// ---- The window -------------------------------------------------------------------------------

/// Seconds since 1601 by the clock on the wall.
fn clock() -> u64 {
    let mut t = 0u64;
    unsafe { GetSystemTimeAsFileTime(&mut t) };
    // (Minutes to GMT, and what summer time adds: a TIME_ZONE_INFORMATION's first and last.)
    let mut z = [0i32; 43];
    let summer = unsafe { GetTimeZoneInformation(&mut z) } == 2;
    (t / 10_000_000).wrapping_add_signed(-60 * (z[0] + if summer { z[42] } else { 0 }) as i64)
}

/// The screen's DPI the design's sizes are for (Settings' standard text size).
const DESIGN_DPI: i64 = 144;
const FRAME_MS: u32 = 12;

struct Window {
    id: u64,
    px: *mut u32,
    w: i32,
    h: i32,
    ui: Ui,
    /// The engine runs, as far as we know.
    engine: bool,
    message: Vec<u8>,
    /// The desktop was asked for the whole screen.
    full: bool,
    /// The icons' names, as the desktop has them.
    tips: String,
    /// Where words are typed, as the desktop has it.
    spot: String,
    /// What the desktop said last about the person's words (LzWords 1).
    words: u64,
}

impl Window {
    /// Ask the desktop about sizes, the clock and the keyboard; draw what changed.
    fn refresh(&mut self) {
        if self.full != self.ui.full() {
            self.full = !self.full;
            unsafe { LzGuiFull(self.id, self.full as u64) };
        }
        let scale = unsafe { LzGuiDpi() } as i64 * 1000 / DESIGN_DPI;
        let (x0, x1) = self.ui.strip_used;
        let bar = unsafe { LzGuiStrip(self.id, 1, x0, x1) };
        let rows = match bar as u32 as i32 {
            0 => (60 * scale / 1000) as i32,
            n => n,
        };
        self.ui.resize(self.w, self.h, rows, (bar >> 32) as i32, scale as i32);
        self.ui.set_clock(clock());
        self.ui.set_system_dark(unsafe { LzGuiLook() } >> 24 & 1 == 0);
        // SAFETY: what LzGuiFont returns.
        if unsafe { browser_ui::canvas::lend_font(LzGuiFont()) } {
            self.ui.redraw();
        }
        self.ui.set_keyboard(unsafe { LzGuiKeyboard() } != 0);
        self.lend_words();
        let spot = self.ui.spot();
        if spot != self.spot {
            let line = format!("{} {}", self.id, spot.trim_start_matches("spot ").trim_end_matches('\n'));
            // SAFETY: the kernel reads the line.
            unsafe { LzWords(4, line.as_ptr() as u64, line.len() as u64) };
            self.spot = spot;
        }
        if !self.ui.dirty() {
            return;
        }
        // SAFETY: the window's own pixels, w x h of them, mapped until it is destroyed.
        let new = self.ui.draw(unsafe { core::slice::from_raw_parts_mut(self.px, (self.w * self.h) as usize) });
        unsafe {
            if self.ui.strip_used != (x0, x1) {
                LzGuiStrip(self.id, 1, self.ui.strip_used.0, self.ui.strip_used.1);
            }
            match new {
                // Only a part of a page: straight to the screen, for smooth scrolling.
                Some(r) => LzGuiPresentPart(self.id, r.x as u64 | (r.y as u64) << 32, r.w as u64 | (r.h as u64) << 32),
                None => LzGuiPresent(self.id),
            };
        }
        let tips = self.ui.tips();
        if tips != self.tips {
            unsafe { LzGuiTips(self.id, tips.as_ptr(), tips.len() as u64) };
            self.tips = tips;
        }
    }

    /// Words for the keys on the screen, once a page's text field can use them.
    fn lend_words(&mut self) {
        if !self.ui.may_help() {
            return;
        }
        // SAFETY: the kernel puts the list there once, its length before it, for as long as
        // we run; and it writes no more than there is room for.
        unsafe {
            if !self.ui.has_words() {
                let at = LzWords(0, 0, 0) as *const u64;
                if at.is_null() {
                    return;
                }
                self.ui.lend_words(core::slice::from_raw_parts(at.add(1).cast(), at.read() as usize));
            }
            let now = LzWords(1, 0, 0);
            if now != self.words {
                self.words = now;
                let mut v = alloc::vec![0u8; 256 << 10];
                let n = LzWords(2, v.as_mut_ptr() as u64, v.len() as u64) as usize;
                v.truncate(n);
                self.ui.set_words(now as u8, &String::from_utf8_lossy(&v));
            }
        }
    }

    /// Start the engine if it is wanted, hear what it says, tell it what changed.
    fn talk(&mut self) {
        if self.ui.take_start() {
            match unsafe { LzWebStart() } {
                0 => self.ui.engine_gone(Engine::Missing),
                1 => {
                    self.engine = true;
                    let screen = unsafe { LzGuiScreen() };
                    for (k, p) in self.ui.web.pictures.iter_mut().enumerate() {
                        let px = unsafe { LzWebPixels(k as u64) };
                        *p = (!px.is_null()).then_some(Picture { px, stride: screen as u32 as i32, lines: (screen >> 32) as i32 });
                    }
                }
                // The last one is still ending: soon.
                _ => self.ui.start_engine(),
            }
        }
        while self.engine {
            let n = unsafe { LzWebNext(self.message.as_mut_ptr(), self.message.len() as u64, 0) };
            if n == 0 {
                break;
            }
            if n == u64::MAX {
                self.engine = false;
                self.ui.engine_gone(Engine::Stopped);
                break;
            }
            self.ui.engine_says(&String::from_utf8_lossy(&self.message[..(n as usize).min(self.message.len())]));
        }
        for (id, name) in self.ui.take_saved() {
            let k = unsafe { LzWebKeep(name.as_ptr(), name.len() as u64) };
            if k == 0 {
                say("browser: a saved file couldn't be moved to Downloads\n");
            }
            self.ui.file_kept(id, k as u32);
        }
        for (ask, id, name) in self.ui.take_file_asks() {
            let op = match ask {
                FileAsk::There => 0,
                FileAsk::Open => 1,
                FileAsk::Show => 2,
            };
            let there = unsafe { LzWebFile(op, name.as_ptr(), name.len() as u64) } != 0;
            self.ui.file_there(id, there);
        }
    }

    fn tell(&mut self) {
        self.ui.follow();
        for m in self.ui.take_messages() {
            unsafe { LzWebSend(m.as_ptr(), m.len() as u64) };
        }
    }

    /// Files with bookmarks, from other browsers or for them.
    fn fetch(&mut self, ask: Ask) {
        let call = |op, b: &mut [u8], name: usize| unsafe { LzWebMarks(op, b.as_mut_ptr(), b.len() as u64, name as u64) } as usize;
        match ask {
            Ask::List => {
                let mut b = alloc::vec![0; 64 << 10];
                let n = call(0, &mut b, 0).min(b.len());
                self.ui.set_files(&String::from_utf8_lossy(&b[..n]));
            }
            Ask::Read(name) => {
                let mut b = alloc::vec![0; HTML_MAX];
                b[..name.len()].copy_from_slice(name.as_bytes());
                let n = call(1, &mut b, name.len()).min(b.len());
                self.ui.bring_in((n > 0).then(|| String::from_utf8_lossy(&b[..n])).as_deref());
            }
            Ask::Write(text) => {
                let k = call(2, &mut text.into_bytes(), 0);
                let name = if k == 1 { String::from("Bookmarks.html") } else { format!("Bookmarks ({k}).html") };
                self.ui.saved_as((k > 0).then_some(&name));
            }
        }
    }

    /// False: the window was closed.
    fn event(&mut self, e: &Event, now: u64) -> bool {
        let ui = &mut self.ui;
        match e.kind {
            EV_DOWN | EV_MOVE | EV_UP => {
                // (Its key: 1 the mouse, 2 a lift that doesn't count, 4 the right button, from bit 8 which finger.)
                ui.pointer(e.key & 1 != 0, (e.key >> 8) as u8);
                match e.kind {
                    EV_DOWN if e.key & 4 != 0 && ui.page_right(e.x, e.y) => {}
                    EV_DOWN => ui.down(e.x, e.y, now),
                    EV_MOVE => ui.moved(e.x, e.y, now),
                    _ if e.key & 2 != 0 => ui.dropped(),
                    _ => ui.up(now),
                }
            }
            // (x: Ctrl and Shift, as in field.rs. To its USB code.)
            EV_KEYDOWN if e.x != 0 || matches!(e.key, 0x21..=0x24 | 0x2D | 0x2E) => {
                let code = match e.key {
                    0x21..=0x28 => [0x4B, 0x4E, 0x4D, 0x4A, 0x50, 0x52, 0x4F, 0x51][e.key as usize - 0x21],
                    0x2D => 0x49,
                    0x2E => 0x4C,
                    0x08 => 0x2A,
                    // Ctrl+Shift+Z.
                    0x5A if e.x == 3 => 0x1D,
                    0x41..=0x59 if e.x == 3 => {
                        ui.key(Key::CtrlShift(e.key as u8 as char));
                        return true;
                    }
                    _ => return true,
                };
                ui.key(Key::Edit(e.x as u8, code));
            }
            EV_KEYDOWN => match e.key {
                0x25 => ui.key(Key::Left),
                0x26 => ui.key(Key::Up),
                0x27 => ui.key(Key::Right),
                0x28 => ui.key(Key::Down),
                _ => {}
            },
            EV_CHAR => match char::from_u32(e.ch) {
                Some('\r') => ui.key(Key::Enter),
                // (Ctrl+H is the same character.)
                Some('\u{8}') if e.x & 1 != 0 => ui.key(Key::Ctrl('H')),
                Some('\u{8}') => ui.key(Key::Backspace),
                Some('\u{1b}') => ui.key(Key::Escape),
                Some('\t') => ui.key(Key::Char('\t')),
                Some('\u{1}'..='\u{1a}') if e.x & 2 != 0 => {}
                // Ctrl+V: the desktop lends the text.
                Some('\u{16}') => {
                    let mut b: Vec<u8> = alloc::vec![0; 60_000];
                    let n = unsafe { LzWebFile(4, b.as_mut_ptr(), b.len() as u64) } as usize;
                    b.truncate(n);
                    ui.pasted(&String::from_utf8_lossy(&b));
                }
                Some(c @ '\u{1}'..='\u{1a}') => ui.key(Key::Ctrl((c as u8 + 64) as char)),
                Some(c) if !c.is_control() => ui.key(Key::Char(c)),
                _ => {}
            },
            EV_CLOSE => return false,
            EV_SIZE => {
                if e.x > 0 && e.y > 0 && unsafe { LzGuiResize(self.id, e.x as u32, e.y as u32) } != 0 {
                    (self.w, self.h) = (e.x, e.y);
                    ui.redraw();
                }
            }
            // Escape's twin: the desktop's own ways out of full screen.
            EV_FULL_ENDS => {
                self.full = false;
                ui.leave_full();
            }
            EV_HOVER => ui.hover(e.x, e.y),
            // Two fingers sideways on a touchpad.
            EV_WHEEL if e.ch == 2 => ui.pan(e.x, e.y, e.key as i32, now),
            // Ctrl and the wheel: closer to a video in full screen, or this site's text size.
            EV_WHEEL if e.ch != 0 && ui.zoom_wheel(e.x, e.y, e.key as i32) => {}
            EV_WHEEL if e.ch != 0 => ui.act(Act::Set(Set::Zoom(if e.key as i32 > 0 { 10 } else { -10 }))),
            EV_WHEEL => ui.wheel(e.x, e.y, e.key as i32),
            _ => {}
        }
        true
    }
}

fn run() {
    let screen = unsafe { LzGuiScreen() };
    let (w, h) = ((screen as u32 * 4 / 5) as i32, ((screen >> 32) as u32 * 3 / 4) as i32);
    let id = unsafe { LzGuiCreate(w as u32, h as u32, wide(browser_ui::NAME).as_ptr()) };
    let px = unsafe { LzGuiBuffer(id) };
    if px.is_null() {
        return say("browser: no window\n");
    }
    let mut win = Window { id, px, w, h, ui: Ui::new(&load(FILE)), engine: false, message: alloc::vec![0; 64 << 10], full: false, tips: String::new(), spot: String::new(), words: 0 };
    win.ui.load_marks([&load(MARKS[0]), &load(MARKS[1])]);
    win.ui.load_past([&load(PAST[0]), &load(PAST[1])]);
    win.ui.load_loads(&load(LOADS));
    // SAFETY: the kernel reads and writes no more than the buffer.
    win.ui.set_vault(|op, b, len| unsafe { LzVault(op, b.as_mut_ptr(), len as u64, b.len() as u64) });
    win.refresh();
    unsafe { LzGuiShow(id, 1, 1) };
    let mut wait = 0;
    let mut kept = 0;
    loop {
        let mut e = Event::default();
        let mut open = true;
        let got = unsafe { LzGuiEvent(&mut e, wait) } != 0;
        let now = unsafe { GetTickCount64() };
        if got {
            open = win.event(&e, now);
            // Everything that came meanwhile, then one picture of it all.
            while open && unsafe { LzGuiEvent(&mut e, 0) } != 0 {
                open = win.event(&e, now);
            }
        }
        let moving = win.ui.tick(now);
        if let Some(t) = win.ui.take_copied() {
            unsafe { LzGuiCopy(t.as_ptr(), t.len() as u64) };
        }
        if win.ui.take_paste() {
            unsafe { LzWebFile(3, core::ptr::null(), 0) };
        }
        if !open {
            win.ui.stop_typing();
        }
        if let Some((k, t)) = win.ui.take_marks() {
            if !save(MARKS[k], &t) {
                win.ui.marks_not_saved();
            }
        }
        while let Some((k, t)) = win.ui.take_past((open && !win.ui.quit).then_some(now)) {
            save(PAST[k], &t);
        }
        if let Some(t) = win.ui.take_loads() {
            save(LOADS, &t);
        }
        if let Some(t) = win.ui.take_save() {
            save(FILE, &t);
        }
        if !open || win.ui.quit {
            return;
        }
        if let Some(a) = win.ui.take_ask() {
            win.fetch(a);
        }
        win.talk();
        win.refresh();
        win.tell();
        let keep = win.ui.keep();
        if core::mem::replace(&mut kept, keep) != keep {
            unsafe { LzGuiKeep(keep as u64) };
        }
        // Nothing moves: only the clock, the text size and the keyboard can change.
        wait = if moving { FRAME_MS } else { 1000 };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn start() -> ! {
    run();
    unsafe { ExitProcess(0) }
}
