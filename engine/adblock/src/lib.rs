//! Which requests of a web page are for ads or trackers: Brave's `adblock` library with a
//! C interface: ADBLOCK.DLL, for guard.c.

use adblock::Engine;
use adblock::request::Request;
use std::ffi::{CStr, c_char};
use std::sync::OnceLock;

static LISTS: OnceLock<Engine> = OnceLock::new();

/// Read the lists' text (some 0.1 s; once, before pages open). 0: there was nothing to read.
///
/// # Safety
/// `text` must point to `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn adblock_start(text: *const u8, len: usize) -> i32 {
    // SAFETY: the caller's promise.
    let text = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text, len) });
    (!text.is_empty() && LISTS.set(Engine::new_with_list_text(text)).is_ok()) as i32
}

/// Give back what `adblock_hides` made.
///
/// # Safety
/// `p` and `len` must be from the same call of this library, and not given back before.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn adblock_free(p: *mut u8, len: usize) {
    // SAFETY: made by Box::into_raw from a slice of this length.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, len)) });
}

/// Is `url`, wanted by the page `page` as a `kind` ("script", "image", ...) with `method`
/// ("GET", ...), on the lists?
///
/// # Safety
/// All must be text that ends in 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn adblock_blocks(url: *const c_char, page: *const c_char, kind: *const c_char, method: *const c_char) -> i32 {
    // SAFETY: the caller's promise.
    let [url, page, kind, method] = [url, page, kind, method].map(|p| unsafe { CStr::from_ptr(p) }.to_str().unwrap_or(""));
    LISTS.get().is_some_and(|e| blocks(e, url, page, kind, method)) as i32
}

fn blocks(e: &Engine, url: &str, page: &str, kind: &str, method: &str) -> bool {
    Request::new(url, page, kind, method).is_ok_and(|r| e.check_network_request(&r).should_block())
}

/// A style sheet that hides what the lists name on the page `url` (empty places of ads);
/// null when there is nothing. Give it back with `adblock_free` (its length is in `len`).
///
/// # Safety
/// `url` must be text that ends in 0, `len` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn adblock_hides(url: *const c_char, len: *mut usize) -> *mut u8 {
    // SAFETY: the caller's promise.
    let url = unsafe { CStr::from_ptr(url) }.to_str().unwrap_or("");
    let css = LISTS.get().map(|e| hides(e, url)).unwrap_or_default();
    // SAFETY: the caller's promise.
    unsafe { *len = css.len() };
    if css.is_empty() { std::ptr::null_mut() } else { Box::into_raw(css.into_bytes().into_boxed_slice()).cast() }
}

fn hides(e: &Engine, url: &str) -> String {
    // One rule each: a selector Chromium doesn't know then only loses itself.
    let mut all: Vec<String> = e.url_cosmetic_resources(url).hide_selectors.into_iter().filter(|s| !s.contains(['{', '}'])).collect();
    all.sort();
    all.iter().map(|s| format!("{s}{{display:none!important}}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "[Adblock Plus 2.0]\n! Title: test\n||ads.example^\n||track.example^$third-party\n/banner/*$image\n@@||ads.example/ok^\nnews.example##.sponsor\n";

    #[test]
    fn requests_are_blocked_as_the_lists_say() {
        let e = Engine::new_with_list_text(TEXT);
        let page = "https://news.example/a";
        assert!(blocks(&e, "https://ads.example/x.js", page, "script", "GET"));
        assert!(blocks(&e, "https://sub.ads.example/x.js", page, "script", "GET"));
        assert!(!blocks(&e, "https://ads.example/ok/x.js", page, "script", "GET"), "an exception");
        assert!(blocks(&e, "https://track.example/p", page, "ping", "GET"));
        assert!(!blocks(&e, "https://track.example/p", "https://track.example/", "ping", "GET"), "its own page");
        assert!(blocks(&e, "https://news.example/banner/1.png", page, "image", "GET"));
        assert!(!blocks(&e, "https://news.example/banner/1.js", page, "script", "GET"));
        assert!(!blocks(&e, "not an address", page, "script", "GET"));
    }

    #[test]
    fn places_of_ads_are_hidden() {
        let e = Engine::new_with_list_text(TEXT);
        assert_eq!(hides(&e, "https://news.example/a"), ".sponsor{display:none!important}\n");
        assert_eq!(hides(&e, "https://other.example/"), "");
    }

    #[test]
    #[ignore = "needs the real lists: LISTS=FILE"]
    fn the_real_lists() {
        let text = std::fs::read_to_string(std::env::var("LISTS").unwrap()).unwrap();
        let t = std::time::Instant::now();
        let e = Engine::new_with_list_text(text);
        println!("read in {:?}", t.elapsed());
        let t = std::time::Instant::now();
        for i in 0..1000 {
            assert!(blocks(&e, &format!("https://securepubads.g.doubleclick.net/tag/js/gpt.js?{i}"), "https://news.example/", "script", "GET"));
            assert!(!blocks(&e, &format!("https://news.example/app.js?{i}"), "https://news.example/", "script", "GET"));
        }
        println!("{:?} a request, hides {} bytes on a page", t.elapsed() / 2000, hides(&e, "https://news.example/").len());
    }
}
