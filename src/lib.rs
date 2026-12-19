//! Kubai icons for Rune. Keep one [`Motion`] per window, poll it with your
//! application, and label the surrounding control, not its decorative image.

use rune::{El, Pixels, Tx, el};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::OnceLock,
    time::Duration,
};

pub const LICENSE: &str = include_str!("../LICENSE");
pub const LAST_FRAME: usize = 80;
const HOVER_SECONDS: f64 = 0.460 / 0.75;

/// A lightweight handle, with a separate lazy pixel cache per icon.
/// No global lookup table: unused symbols can be removed by the linker.
#[derive(Clone, Copy)]
pub struct Icon {
    frames: fn() -> &'static [Pixels],
    animated: bool,
}

impl Icon {
    pub fn render(self, size: f32) -> El {
        self.frame(size, 0)
    }

    /// Draw a pose directly, clamping to the final available frame.
    pub fn frame(self, size: f32, frame: usize) -> El {
        let frames = (self.frames)();
        el().size(size, size)
            .min_w(size)
            .pixels(&frames[frame.min(frames.len() - 1)])
            .a11y_hidden()
    }

    pub fn is_animated(self) -> bool {
        self.animated
    }
}

fn decode(bytes: &[u8], name: &str, animated: bool) -> Vec<Pixels> {
    let image = rune::image::png_rgba8(bytes).expect(name);
    let side = image.width();
    let count = if animated { LAST_FRAME + 1 } else { 1 };
    assert_eq!(image.height(), side * count as u32, "{name}");
    image
        .as_raw()
        .chunks_exact((side * side * 4) as usize)
        .map(|rgba| Pixels::from_rgba(side, side, rgba.to_vec()))
        .collect()
}

macro_rules! icons {
    ($($name:ident => ($file:literal, $animated:literal)),+ $(,)?) => {
        #[allow(non_upper_case_globals)]
        impl Icon {
            $(pub const $name: Self = Self {
                animated: $animated,
                frames: || {
                    static FRAMES: OnceLock<Vec<Pixels>> = OnceLock::new();
                    FRAMES.get_or_init(|| decode(include_bytes!(concat!("../assets/", $file, ".png")), $file, $animated))
                },
            };)+
        }
    };
}

include!("catalog.rs");

#[derive(Default)]
pub struct Motion {
    pub reduced: Cell<bool>,
    active: Rc<RefCell<HashMap<String, Transition>>>,
}

struct Transition {
    start: f64,
    from: f64,
    to: f64,
    frame: usize,
}

impl Transition {
    fn sample(&self, now: f64) -> f64 {
        let t = ((now - self.start) / HOVER_SECONDS).clamp(0.0, 1.0);
        // The artwork already contains the easing. Reverse at the same speed.
        self.from + (self.to - self.from).clamp(-t, t)
    }
}

impl Motion {
    /// Bind a custom control (including multiple icons) to one reversible hover.
    pub fn control(&self, key: &str, build: impl FnOnce(usize) -> El) -> El {
        if self.reduced.get() {
            return build(0);
        }
        let frame = self.active.borrow().get(key).map_or(0, |t| t.frame);
        let active = self.active.clone();
        let key = key.to_owned();
        build(frame).on_hover_change_any(move |inside, tx| {
            let start = tx.clock();
            let mut active = active.borrow_mut();
            let from = active.get(&key).map_or(0.0, |t| t.sample(start));
            active.insert(
                key.clone(),
                Transition {
                    start,
                    from,
                    to: if inside { 1.0 } else { 0.0 },
                    frame: (from * LAST_FRAME as f64).round() as usize,
                },
            );
            tx.request_poll();
        })
    }

    /// Returns whether the view needs redrawing. Settled icons do not wake Rune.
    pub fn poll(&self, tx: &mut Tx) -> bool {
        let mut active = self.active.borrow_mut();
        if self.reduced.get() {
            let changed = !active.is_empty();
            active.clear();
            return changed;
        }
        let now = tx.clock();
        let mut changed = false;
        active.retain(|_, t| {
            let frame = (t.sample(now) * LAST_FRAME as f64).round() as usize;
            changed |= frame != t.frame;
            t.frame = frame;
            if frame != (t.to as usize) * LAST_FRAME {
                tx.wake_after(Duration::ZERO);
            }
            frame != 0 || t.to != 0.0
        });
        changed
    }
}

pub trait IconExt: Sized {
    fn kubai(self, motion: &Motion, icon: Icon, size: f32) -> El;
    fn kubai_with(self, motion: &Motion, build: impl FnOnce(usize) -> El) -> El;
}

impl IconExt for El {
    fn kubai(self, motion: &Motion, icon: Icon, size: f32) -> El {
        if !icon.is_animated() {
            return self.child(icon.render(size));
        }
        self.kubai_with(motion, |f| icon.frame(size, f))
    }

    fn kubai_with(self, motion: &Motion, build: impl FnOnce(usize) -> El) -> El {
        let key = self
            .key_ref()
            .expect("animated controls need a key")
            .to_owned();
        motion.control(&key, |frame| self.child(build(frame)))
    }
}
