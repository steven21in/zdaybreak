//! A video in full screen, seen closer: two fingers spreading (or Ctrl and the wheel) zoom
//! into it, one finger then drags it around. Chromium zooms pages by itself, but not while
//! something has the whole screen, so here the engine is told how to show the video.

use crate::ui::Ui;
use alloc::format;

const MOST: f32 = 6.0;

/// How the video is shown: its size (1: as the page has it), and how far its middle is from
/// the screen's, in pixels.
#[derive(Clone, Copy)]
struct Look {
    page: u32,
    size: f32,
    x: f32,
    y: f32,
}

type Finger = (u8, i32, i32);

/// Fingers that zoom or drag, not the page's any more.
#[derive(Default)]
pub struct Zoom {
    look: Option<Look>,
    fingers: [Option<Finger>; 2],
    /// Where the two were, how far apart, and the look then.
    from: Option<(f32, f32, f32, Look)>,
}

fn middle(a: Finger, b: Finger) -> (f32, f32, f32) {
    let (dx, dy) = ((a.1 - b.1) as f32, (a.2 - b.2) as f32);
    ((a.1 + b.1) as f32 / 2.0, (a.2 + b.2) as f32 / 2.0, crate::canvas::sqrt(dx * dx + dy * dy).max(1.0))
}

impl Ui {
    /// A finger came down in full screen. True: with the one already there it zooms.
    pub(crate) fn zoom_down(&mut self, f: Finger) -> bool {
        if self.zoom.fingers == [None; 2] {
            let one = self.web.fingers.first().copied();
            let Some(one) = one.filter(|_| self.full() && self.web.fingers.len() == 1) else { return false };
            self.page_finger(one.0, 3, None);
            self.zoom.fingers[0] = Some(one);
        }
        if let Some(free) = self.zoom.fingers.iter_mut().find(|g| g.is_none()) {
            *free = Some(f);
            self.zoom_start();
        }
        true
    }

    /// One finger drags the video, if that is bigger than the screen. (From the lower edge
    /// it is for the page: videos have their buttons and the line to seek by there.)
    pub(crate) fn zoom_drag(&mut self, from: (i32, i32), f: Finger) {
        if self.zoom.look.is_some() && from.1 < self.h - self.s(110) {
            self.page_finger(f.0, 3, None);
            self.zoom.fingers = [Some(f), None];
        }
    }

    /// The two fingers' places now are what their movement counts from.
    fn zoom_start(&mut self) {
        let page = self.model.tab().key;
        let look = self.zoom.look.unwrap_or(Look { page, size: 1.0, x: 0.0, y: 0.0 });
        self.zoom.from = match self.zoom.fingers {
            [Some(a), Some(b)] => {
                let (x, y, d) = middle(a, b);
                Some((x, y, d, look))
            }
            _ => None,
        };
    }

    /// Finger `id` moved. True: it is one of those.
    pub(crate) fn zoom_moved(&mut self, id: u8, x: i32, y: i32) -> bool {
        let Some(f) = self.zoom.fingers.iter_mut().flatten().find(|f| f.0 == id) else { return false };
        let old = core::mem::replace(f, (id, x, y));
        match (self.zoom.fingers, self.zoom.from) {
            ([Some(a), Some(b)], Some((x0, y0, d0, l))) => {
                let (x, y, d) = middle(a, b);
                self.zoom_to(l, l.size * d / d0, (x0, y0), (x, y));
            }
            _ => {
                if let Some(l) = self.zoom.look {
                    self.zoom_to(l, l.size, (old.1 as f32, old.2 as f32), (x as f32, y as f32));
                }
            }
        }
        true
    }

    /// Finger `id` left. True: it was one of those. (The other one drags on.)
    pub(crate) fn zoom_up(&mut self, id: u8) -> bool {
        let Some(f) = self.zoom.fingers.iter_mut().find(|f| f.is_some_and(|f| f.0 == id)) else { return false };
        *f = None;
        self.zoom.from = None;
        true
    }

    /// Ctrl and the wheel in full screen. False: it isn't, so they mean the text's size.
    pub fn zoom_wheel(&mut self, x: i32, y: i32, steps: i32) -> bool {
        if !self.full() {
            return false;
        }
        let page = self.model.tab().key;
        let l = self.zoom.look.unwrap_or(Look { page, size: 1.0, x: 0.0, y: 0.0 });
        let at = (x as f32, y as f32);
        let size = (0..steps.abs().min(8)).fold(l.size, |s, _| if steps > 0 { s * 1.15 } else { s / 1.15 });
        self.zoom_to(l, size, at, at);
        true
    }

    /// From look `l` to `size`, with what was at `a` on the screen now at `b`. The video
    /// always covers what it covered.
    fn zoom_to(&mut self, l: Look, size: f32, a: (f32, f32), b: (f32, f32)) {
        let (w, h) = (self.w as f32, self.h as f32);
        let size = if size < 1.04 { 1.0 } else { size.min(MOST) };
        let by = size / l.size;
        let place = |a: f32, b: f32, at: f32, full: f32| {
            let most = (size - 1.0) * full / 2.0;
            (b - full / 2.0 - (a - full / 2.0 - at) * by).clamp(-most, most)
        };
        let l = Look { size, x: place(a.0, b.0, l.x, w), y: place(a.1, b.1, l.y, h), ..l };
        self.zoom.look = Some(l).filter(|l| l.size > 1.0);
        self.zoom_tell(l);
    }

    fn zoom_tell(&mut self, l: Look) {
        let part = |v: f32, full: i32| (v * 10000.0 / full.max(1) as f32) as i32;
        let (x, y) = (part(l.x, self.w), part(l.y, self.h));
        self.web.say_last(&format!("look {} ", l.page), format!("{} {x} {y}", (l.size * 1000.0) as i32));
    }

    /// Full screen is over: the video is as the page wants it again.
    pub(crate) fn zoom_ends(&mut self) {
        if self.full() && self.zoom.look.is_none_or(|l| l.page == self.model.tab().key) {
            return;
        }
        self.zoom.fingers = [None; 2];
        self.zoom.from = None;
        if let Some(l) = self.zoom.look.take() {
            self.zoom_tell(Look { size: 1.0, x: 0.0, y: 0.0, ..l });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ui::Ui;
    use alloc::{format, string::String, vec::Vec};

    #[test]
    fn a_full_screen_video_is_zoomed_and_dragged() {
        let mut ui = Ui::new("");
        ui.resize(1000, 600, 60, 230, 1000);
        ui.engine_says("ready");
        ui.model.go("https://a.org/");
        let k = ui.model.tab().key;
        let mut px = alloc::vec![0; 600_000];
        let mut said = |ui: &mut Ui| -> Vec<String> {
            ui.draw(&mut px);
            ui.follow();
            ui.take_messages()
        };
        said(&mut ui);
        ui.engine_says(&format!("full {k} 1"));
        ui.engine_says(&format!("paint 0 {k} 0 0 10 10"));
        assert!(ui.full());
        said(&mut ui);
        // Two fingers around the middle: twice as big, still in the middle.
        for (id, x) in [(1, 400), (2, 600)] {
            ui.pointer(false, id);
            ui.down(x, 300, 0);
        }
        for (id, x) in [(1, 300), (2, 700)] {
            ui.pointer(false, id);
            ui.moved(x, 300, 0);
        }
        let m = said(&mut ui);
        assert_eq!(m[1..], [format!("touch {k} 0 400 300 1"), format!("touch {k} 3 400 300 1"), format!("look {k} 2000 0 0")]);
        for id in [1, 2] {
            ui.pointer(false, id);
            ui.up(0);
        }
        // One finger drags it, no further than its edge; from the lower edge it is the page's.
        ui.pointer(false, 1);
        ui.down(100, 300, 0);
        ui.moved(150, 300, 0);
        ui.moved(250, 300, 0);
        ui.moved(990, 300, 0);
        ui.up(0);
        let m = said(&mut ui);
        assert_eq!(m.last(), Some(&format!("look {k} 2000 5000 0")), "{m:?}");
        ui.down(100, 590, 0);
        ui.moved(300, 590, 0);
        ui.up(0);
        assert!(!said(&mut ui).iter().any(|m| m.starts_with("look")));
        // Out of full screen it is as before.
        ui.engine_says(&format!("full {k} 0"));
        assert!(said(&mut ui).contains(&format!("look {k} 1000 0 0")));
        assert!(!ui.zoom_wheel(5, 5, 1));
    }
}
