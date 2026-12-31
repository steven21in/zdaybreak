//! Zarus OS's browser, the part you see: tabs, address bar, start page, the Customise
//! and site panels, and its own on-screen keyboard. No operating system calls here: it
//! gets touches and keys, and draws into a picture, so it also runs on a PC
//! (`cargo test` and `cargo run --example preview`, with `--target` set to the PC's).
//!
//! Web pages are drawn by a separate engine program (apps/engine, Chromium); web.rs is
//! this side of the link to it.

#![cfg_attr(not(test), no_std)]

extern crate alloc;

#[path = "../shared/apps/common/src/browser_name.rs"]
mod name;
pub use name::NAME;

mod blocked;
pub mod bookmarks;
#[path = "../shared/apps/common/src/canvas.rs"]
pub mod canvas;
mod clock;
pub mod keys;
pub mod loads;
#[path = "../shared/apps/common/src/look.rs"]
pub mod look;
// The text box every part of Zarus OS uses.
#[path = "../shared/src/field.rs"]
pub mod field;
pub mod marks;
pub mod model;
pub mod menus;
mod offers;
mod page;
mod panels;
mod past;
mod seek;
pub mod ui;
pub mod web;
mod zoom;
