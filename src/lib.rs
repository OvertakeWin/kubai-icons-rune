//! Kubai artwork as native Rune vector icons. No runtime JavaScript, asset
//! directory or catalog registry. Keep one [`Motion`] per window.

mod vector;

use rune::{Color, El, OwnedIcon, SvgDiagnostic, Tx};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

pub const LICENSE: &str = include_str!("../LICENSE");
const HOVER_SECONDS: f64 = 0.460 / 0.75;

/// A single linkable icon definition. The constants on this type preserve
/// the original curated defaults; the style namespaces expose the full set.
#[derive(Clone, Copy)]
pub struct Icon {
    name: &'static str,
    source: &'static str,
    color: Option<Color>,
}

pub struct Layered;
pub struct Soft;
pub struct Duotone;
pub struct Line;
pub struct LineDuo;
pub struct Fill;
pub struct SolidTint;

macro_rules! icon {
    ($name:ident,$data:expr) => {
        #[allow(non_upper_case_globals)]
        pub const $name: Icon = Icon {
            name: stringify!($name),
            source: $data,
            color: None,
        };
    };
}
include!("catalog.rs");

impl Icon {
    /// Recompute the icon's derived tones with a new accent color.
    pub fn color(self, color: Color) -> Self {
        Self {
            color: Some(color),
            ..self
        }
    }
    pub fn render(self, size: f32) -> El {
        self.at(size, 0.)
    }
    /// Normalized, continuous hover progress. Rune chooses the pixel density.
    pub fn at(self, size: f32, progress: f32) -> El {
        vector::element(self, size, progress.clamp(0., 1.).max(0.))
            .min_w(size)
            .opacity(self.color.map_or(1., |c| c.a))
            .a11y_hidden()
    }
    pub fn vector(self, progress: f32) -> OwnedIcon {
        vector::render(
            self,
            if progress.is_finite() {
                progress.clamp(0., 1.)
            } else {
                0.
            },
        )
    }
    pub fn is_animated(self) -> bool {
        vector::animated(self)
    }

    /// Validate agent-supplied artwork before it reaches the renderer. Never
    /// treat external SVG as a trusted catalog template.
    pub fn custom(name: &str, svg: &str) -> Result<CustomIcon, SvgDiagnostic> {
        Ok(CustomIcon {
            source: OwnedIcon::from_restricted_svg(name, svg)?,
            color: Color::WHITE,
            hover: None,
        })
    }
}

#[derive(Clone, Copy)]
pub enum Hover {
    Lift,
    Tilt,
    Pulse,
}

#[derive(Clone)]
pub struct CustomIcon {
    source: OwnedIcon,
    color: Color,
    hover: Option<Hover>,
}
impl CustomIcon {
    pub fn color(self, color: Color) -> Self {
        Self { color, ..self }
    }
    pub fn hover(self, hover: Hover) -> Self {
        Self {
            hover: Some(hover),
            ..self
        }
    }
    pub fn render(&self, size: f32) -> El {
        self.at(size, 0.)
    }
    pub fn at(&self, size: f32, progress: f32) -> El {
        let el = rune::icon(self.source.clone(), size)
            .color(self.color)
            .min_w(size)
            .a11y_hidden();
        let wave = (std::f32::consts::PI * progress.clamp(0., 1.)).sin();
        match self.hover {
            None => el,
            Some(Hover::Tilt) => el.rotate(wave * 0.26),
            Some(Hover::Pulse) => el.scale(1. + wave * 0.1),
            Some(Hover::Lift) => el.transform_matrix([1., 0., 0., 1., 0., -size * wave * 0.08]),
        }
    }
}

/// A built-in or custom icon that can be attached to a keyed Rune element.
pub trait Glyph {
    fn animated(&self) -> bool;
    fn draw(&self, size: f32, progress: f32) -> El;
}
impl Glyph for Icon {
    fn animated(&self) -> bool {
        self.is_animated()
    }
    fn draw(&self, size: f32, progress: f32) -> El {
        self.at(size, progress)
    }
}
impl Glyph for &CustomIcon {
    fn animated(&self) -> bool {
        self.hover.is_some()
    }
    fn draw(&self, size: f32, progress: f32) -> El {
        self.at(size, progress)
    }
}

#[derive(Default)]
pub struct Motion {
    pub reduced: Cell<bool>,
    active: Rc<RefCell<HashMap<String, Transition>>>,
}

struct Transition {
    start: f64,
    from: f64,
    to: f64,
    progress: f32,
}
impl Transition {
    fn sample(&self, now: f64) -> f64 {
        let t = ((now - self.start) / HOVER_SECONDS).clamp(0., 1.);
        self.from + (self.to - self.from).clamp(-t, t)
    }
}

impl Motion {
    /// Bind a compound control to one reversible hover. The callback receives
    /// a progress fraction, not a frame index.
    pub fn control(&self, key: &str, build: impl FnOnce(f32) -> El) -> El {
        if self.reduced.get() {
            return build(0.);
        }
        let progress = self.active.borrow().get(key).map_or(0., |t| t.progress);
        let active = self.active.clone();
        let key = key.to_owned();
        build(progress).on_hover_change_any(move |inside, tx| {
            let start = tx.clock();
            let mut active = active.borrow_mut();
            let from = active.get(&key).map_or(0., |t| t.sample(start));
            active.insert(
                key.clone(),
                Transition {
                    start,
                    from,
                    to: if inside { 1. } else { 0. },
                    progress: from as f32,
                },
            );
            tx.request_poll();
        })
    }
    /// Request a redraw only while the visual state changes.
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
            let progress = t.sample(now) as f32;
            changed |= progress != t.progress;
            t.progress = progress;
            if progress != t.to as f32 {
                tx.wake_after(Duration::ZERO);
            }
            progress != 0. || t.to != 0.
        });
        changed
    }
}

pub trait IconExt: Sized {
    fn kubai(self, motion: &Motion, icon: impl Glyph, size: f32) -> El;
    fn kubai_with(self, motion: &Motion, build: impl FnOnce(f32) -> El) -> El;
}
impl IconExt for El {
    fn kubai(self, motion: &Motion, icon: impl Glyph, size: f32) -> El {
        if !icon.animated() {
            return self.child(icon.draw(size, 0.));
        }
        self.kubai_with(motion, |t| icon.draw(size, t))
    }
    fn kubai_with(self, motion: &Motion, build: impl FnOnce(f32) -> El) -> El {
        let key = self
            .key_ref()
            .expect("animated controls need a key")
            .to_owned();
        motion.control(&key, |t| self.child(build(t)))
    }
}
