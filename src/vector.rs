use crate::Icon;
use rune::{El, OwnedIcon};
use serde::Deserialize;
use std::{cell::RefCell, collections::HashMap, fmt::Write};

#[derive(Deserialize)]
struct Definition {
    svg: String,
    tracks: Vec<Vec<String>>,
    color: String,
    #[serde(default)]
    rotation: bool,
    layers: Option<Split>,
}

#[derive(Deserialize)]
struct Split {
    head: usize,
    before: usize,
    turn: usize,
    hub: Option<usize>,
}

struct Entry {
    definition: Definition,
    rotation: Option<Vec<f32>>,
    layers: Vec<Layer>,
    // A single icon often appears in several colors in the same view.
    // Keep independent resting and moving handles so they do not evict each other.
    poses: Poses,
}

type Poses = [Vec<(u32, u32, OwnedIcon)>; 2];
struct Layer {
    svg: String,
    motion: LayerMotion,
    poses: Poses,
}

enum LayerMotion {
    Still,
    Rotate,
    Scale(Vec<f32>),
    Morph,
}

fn sample(keys: &[f32], t: f32) -> f32 {
    let pos = t * (keys.len() - 1) as f32;
    let a = keys[pos.floor() as usize];
    a + (keys[pos.ceil() as usize] - a) * pos.fract()
}

thread_local! {
    static CACHE: RefCell<HashMap<usize, Entry>> = RefCell::default();
}

fn with_entry<T>(icon: Icon, f: impl FnOnce(&mut Entry) -> T) -> T {
    CACHE.with_borrow_mut(|cache| {
        // Only generated, static strings can enter this cache. Custom SVGs
        // belong to the caller, never to a global catalog or leaked allocation.
        let key = icon.source.as_ptr() as usize;
        if cache.len() >= 256 && !cache.contains_key(&key) {
            cache.clear();
        }
        f(cache.entry(key).or_insert_with(|| {
            let definition: Definition =
                serde_json::from_str(icon.source).expect("invalid generated Kubai data");
            Entry {
                rotation: definition.center_rotation(),
                layers: definition.split_layers(),
                definition,
                poses: Default::default(),
            }
        }))
    })
}

pub(super) fn animated(icon: Icon) -> bool {
    with_entry(icon, |entry| !entry.definition.tracks.is_empty())
}

pub(super) fn element(icon: Icon, size: f32, progress: f32) -> El {
    with_entry(icon, |entry| {
        let angle = entry
            .rotation
            .as_ref()
            .map(|keys| sample(keys, progress).to_radians());
        let def = &entry.definition;
        let rotate = |el: El| {
            if let Some(a) = angle {
                el.rotate(a).rotate_motion(rune::Anim::INSTANT)
            } else {
                el
            }
        };
        if !entry.layers.is_empty() {
            let mut group = rune::el().size(size, size);
            for layer in &mut entry.layers {
                let t = if matches!(layer.motion, LayerMotion::Morph) {
                    progress
                } else {
                    0.
                };
                let source = cached(icon, def, &layer.svg, t, &mut layer.poses);
                let part = rune::icon(source, size).absolute(0., 0.).a11y_hidden();
                group = group.child(match &layer.motion {
                    LayerMotion::Rotate => rotate(part),
                    LayerMotion::Scale(keys) => part
                        .scale(sample(keys, progress) / keys[0])
                        .scale_motion(rune::Anim::INSTANT),
                    _ => part,
                });
            }
            return group;
        }
        let t = if angle.is_some() { 0. } else { progress };
        rotate(rune::icon(
            cached(icon, def, &def.svg, t, &mut entry.poses),
            size,
        ))
    })
}

pub(super) fn render(icon: Icon, progress: f32) -> OwnedIcon {
    with_entry(icon, |entry| {
        let def = &entry.definition;
        cached(icon, def, &def.svg, progress, &mut entry.poses)
    })
}

fn cached(icon: Icon, def: &Definition, svg: &str, progress: f32, cache: &mut Poses) -> OwnedIcon {
    let color = icon.color.map(|c| c.hex());
    let rgb = u32::from_str_radix(&color.as_deref().unwrap_or(&def.color)[1..7], 16).unwrap();
    let t = if def.tracks.is_empty() { 0.0 } else { progress };
    let poses = &mut cache[usize::from(t != 0.)];
    if let Some(i) = poses.iter().position(|p| p.1 == rgb) {
        if poses[i].0 == t.to_bits() {
            return poses[i].2.clone();
        }
        poses.swap_remove(i);
    } else if poses.len() == 8 {
        poses.remove(0);
    }
    let vector = OwnedIcon::svg(icon.name, def.evaluate(svg, t, rgb));
    poses.push((t.to_bits(), rgb, vector.clone()));
    vector
}

impl Definition {
    fn split_layers(&self) -> Vec<Layer> {
        let Some(split) = &self.layers else {
            return Vec::new();
        };
        let (header, body) = self.svg.split_at(split.head);
        let (before, body) = body.strip_suffix("</svg>").unwrap().split_at(split.before);
        let (turn, after) = body.split_at(split.turn);
        let (after, hub) = after.split_at(split.hub.unwrap_or(after.len()));
        let mut layers = Vec::new();
        for (index, part) in [before, turn, after, hub].into_iter().enumerate() {
            if part.is_empty() {
                continue;
            }
            let motion = match index {
                1 => LayerMotion::Rotate,
                3 => {
                    LayerMotion::Scale(self.tracks[2].iter().map(|s| s.parse().unwrap()).collect())
                }
                _ if part.contains("${") => LayerMotion::Morph,
                _ => LayerMotion::Still,
            };
            layers.push(Layer {
                svg: format!("{header}{part}</svg>"),
                motion,
                poses: Default::default(),
            });
        }
        layers
    }
    // A single centered group can rotate in Rune's compositor without
    // rebuilding SVG or rasterizing a different path on every display tick.
    fn center_rotation(&self) -> Option<Vec<f32>> {
        if !self.rotation && self.layers.is_none() {
            return None;
        }
        let keys = self.tracks[0]
            .iter()
            .map(|s| s.parse().ok())
            .collect::<Option<Vec<f32>>>()?;
        (keys.first() == Some(&0.)).then_some(keys)
    }
    fn evaluate(&self, source: &str, progress: f32, color: u32) -> String {
        let mut svg = String::with_capacity(source.len());
        let mut tail = source;
        while let Some(i) = tail.find(['$', '@']) {
            svg.push_str(&tail[..i]);
            tail = &tail[i..];
            if let Some(track) = tail.strip_prefix("${") {
                let (index, rest) = track.split_once('}').unwrap();
                let keys = &self.tracks[index.parse::<usize>().unwrap()];
                let position = progress * (keys.len() - 1) as f32;
                let left = position.floor() as usize;
                let right = position.ceil() as usize;
                interpolate(&mut svg, &keys[left], &keys[right], position.fract());
                tail = rest;
            } else if let Some(mix) = tail.strip_prefix('@') {
                let (weights, rest) = mix.split_once('@').unwrap();
                paint(&mut svg, color, weights);
                tail = rest;
            } else {
                svg.push('$');
                tail = &tail[1..];
            }
        }
        svg.push_str(tail);
        svg
    }
}

// Numeric geometry tracks are continuous. SVG commands with different
// topology (or a discrete value like `none`) switch at the nearest key.
fn interpolate(out: &mut String, a: &str, b: &str, t: f32) {
    if t == 0. || a == b {
        out.push_str(a);
    } else if let (Ok(x), Ok(y)) = (a.parse::<f32>(), b.parse::<f32>()) {
        write!(out, "{:.4}", x + (y - x) * t).unwrap();
    } else {
        out.push_str(if t < 0.5 { a } else { b });
    }
}

// The compiler reduces nested sRGB mixes to two weights in thousandths.
fn paint(out: &mut String, color: u32, weights: &str) {
    let (accent, white) = if let Some((a, w)) = weights.split_once(',') {
        (a.parse::<u32>().unwrap(), w.parse::<u32>().unwrap())
    } else {
        let weight = weights.parse::<i32>().unwrap();
        match weight {
            0 => (1000, 0),
            n if n < 0 => (n.unsigned_abs(), 0),
            n => (n as u32, 1000 - n as u32),
        }
    };
    out.push('#');
    for shift in [16, 8, 0] {
        let channel = (color >> shift) & 255;
        let value = ((channel * accent + 255 * white + 500) / 1000).min(255);
        write!(out, "{value:02x}").unwrap();
    }
}
