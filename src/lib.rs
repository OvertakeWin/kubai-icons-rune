//! Kubai artwork as native Rune vector icons. No runtime JavaScript, asset
//! directory or catalog registry. Keep one [`Motion`] per window.

mod vector;

use rune::{Color, El, OwnedIcon, RetainedRegion, SvgDiagnostic, Tx};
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
    source: &'static [u8],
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

    /// Supply an owned painter to allow isolated redraws. Borrowed implementations
    /// that cannot outlive the view keep the ordinary control path.
    fn retained_draw(&self, _size: f32) -> Option<Box<dyn Fn(f32) -> El>> {
        None
    }
}
impl Glyph for Icon {
    fn retained_draw(&self, size: f32) -> Option<Box<dyn Fn(f32) -> El>> {
        let icon = *self;
        Some(Box::new(move |t| icon.at(size, t)))
    }
    fn animated(&self) -> bool {
        self.is_animated()
    }
    fn draw(&self, size: f32, progress: f32) -> El {
        self.at(size, progress)
    }
}
impl Glyph for &CustomIcon {
    fn retained_draw(&self, size: f32) -> Option<Box<dyn Fn(f32) -> El>> {
        let icon = (*self).clone();
        Some(Box::new(move |t| icon.at(size, t)))
    }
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
    region: Option<Rc<RetainedRegion>>,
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
        self.bind(key.to_owned(), build(progress), None)
    }

    fn bind(&self, key: String, control: El, region: Option<Rc<RetainedRegion>>) -> El {
        let active = self.active.clone();
        control.on_hover_change_any(move |inside, tx| {
            let start = tx.clock();
            let mut active = active.borrow_mut();
            let from = active.get(&key).map_or(0., |t| t.sample(start));
            let mounted = region.as_ref().filter(|r| r.is_mounted());
            active.insert(
                key.clone(),
                Transition {
                    start,
                    from,
                    to: if inside { 1. } else { 0. },
                    progress: from as f32,
                    region: mounted.cloned(),
                },
            );
            if let Some(region) = mounted {
                tx.retained_only(region.token());
            }
            tx.request_poll();
        })
    }
    /// Return true when a full view rebuild is needed. Mounted icons enqueue
    /// their own isolated redraws even when this returns false.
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
            if let Some(region) = &t.region {
                let Some(token) = region.mount_token() else {
                    return false;
                };
                if progress != t.progress {
                    tx.invalidate_region(token);
                }
            } else {
                changed |= progress != t.progress;
            }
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
        if motion.reduced.get() || !icon.animated() {
            return self.child(icon.draw(size, 0.));
        }
        let Some(draw) = icon.retained_draw(size) else {
            return self.kubai_with(motion, |t| icon.draw(size, t));
        };
        let key = self
            .key_ref()
            .expect("animated controls need a key")
            .to_owned();
        let active = motion.active.clone();
        let region = active
            .borrow()
            .get(&key)
            .and_then(|t| t.region.clone())
            .unwrap_or_default();
        let paint_key = key.clone();
        let host = icon_region(&region, &key, size, move || {
            let t = active.borrow().get(&paint_key).map_or(0., |t| t.progress);
            draw(t)
        });
        motion.bind(key, self.child(host), Some(region))
    }
    fn kubai_with(self, motion: &Motion, build: impl FnOnce(f32) -> El) -> El {
        let key = self
            .key_ref()
            .expect("animated controls need a key")
            .to_owned();
        motion.control(&key, |t| self.child(build(t)))
    }
}

// Rune 044d71e has no state-erased equivalent of retained(). Keep Rune's
// mount, scope and generation bookkeeping, replacing only the fresh spec's
// typed builder before dispatch so the host never downcasts the app state.
fn icon_region(
    region: &RetainedRegion,
    key: &str,
    size: f32,
    draw: impl Fn() -> El + 'static,
) -> El {
    let mut host = region
        .view::<()>(format!("kubai:{key}"), |_, _| unreachable!())
        .size(size, size)
        .min_w(size)
        .a11y_hidden();
    let spec = host
        .cold_mut()
        .retained
        .as_mut()
        .expect("Rune retained host");
    Rc::get_mut(spec).expect("fresh Rune retained spec").builder =
        Rc::new(move |_, core| (draw(), core));
    host
}
