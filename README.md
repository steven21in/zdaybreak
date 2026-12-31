# Daybreak

The web browser of Zarus OS, a from-scratch operating system in Rust for the Microsoft Surface Go
(1st generation). The window is our own; Chromium draws the pages in a program beside it.

![Daybreak finding a word in its built-in page](docs/daybreak.png)

- **Blocks ads and trackers** with Brave's ad-blocking library and the EasyList lists
- **Rules for each site:** blocking, scripts, encrypted pages only, camera and microphone
- **Private tabs** with a store of their own, kept in memory only
- **Bookmarks, history, downloads**, find in page, saved names and passwords, and a reading view
- **Yours to arrange:** tabs on top or at the side, colours, light or dark

**Doesn't play:** H.264 video, AAC sound and many live streams, in zStore's version too. Both formats
are patented in some countries, and the ready-made Chromium it uses comes without them. Most of
YouTube's videos play, as VP9 or AV1.

Daybreak isn't made or endorsed by Brave, Google or Mozilla.

## What you can do with it

**Daybreak runs only on Zarus OS.** Its window is a Windows program file without Windows: it gets
its touches and files from calls that only Zarus OS has (`LzGui...`, listed in
`shared/apps/lzapp/src/calls.rs`). The engine is an ordinary Windows program, which Zarus OS runs
through Wine's libraries.
On any PC you can build both and run the window's tests, which cover everything but `src/main.rs`.

    cargo build --release                                         # target/x86_64-pc-windows-msvc/release/browser.exe
    cargo test --release --lib --target x86_64-unknown-linux-gnu  # on Linux
    cargo run --release --example preview --target x86_64-unknown-linux-gnu -- FOLDER   # pictures of the window

You need [rustup](https://rustup.rs), which fetches the right Rust by itself. No Visual Studio.

The engine is built on Linux, into `bin/`. It needs mingw-w64 (Ubuntu 24.04's
fits; 26.04's doesn't), curl and unzip, and downloads
Chromium's headers (CEF) from nuget.org:

    rustup target add x86_64-pc-windows-gnu
    sh engine/build.sh

## Where things are

| | |
|---|---|
| `src/lib.rs` | the list of the parts, with a line on each |
| `src/ui.rs`, `src/page.rs`, `src/panels.rs`, `src/menus.rs` | the window: layout, touches, keys, drawing |
| `src/web.rs` | the window's side of the link to the engine |
| `src/main.rs` | the calls to Zarus OS |
| `engine/engine.c` | the engine program, with the list of messages between the two at its top |
| `engine/guard.c`, `engine/adblock/` | what a page may do; ads and trackers |
| `engine/login.c`, `engine/reader.c` | names and passwords in pages; the reading view |
| `shared/apps/words/` | word suggestions and corrections |
| `shared/apps/lzapp/` | what Zarus OS and its apps agree on: calls, events, numbers and their version |
| `shared/` | files of other parts of the system that Daybreak uses |

Paths in comments such as `src/user/web.rs` or `apps/bin` mean the system's own repository.

## Licence

Apache License 2.0, see [LICENSE](LICENSE), but `engine/adblock/` is under the Mozilla Public
License 2.0. Fonts and libraries have licences of their own, see [NOTICE](NOTICE).
