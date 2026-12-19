use crate::Icon;
use rune::OwnedIcon;
use serde::Deserialize;
use std::{cell::RefCell, collections::HashMap, fmt::Write};

#[derive(Deserialize)]
struct Definition {
    svg: String,
    tracks: Vec<Vec<String>>,
    color: String,
}

struct Entry {
    definition: Definition,
    // Hold one resting and one moving vector, not a timeline of textures.
    poses: [Option<(u32, u32, OwnedIcon)>; 2],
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
        f(cache.entry(key).or_insert_with(|| Entry {
            definition: serde_json::from_str(icon.source).expect("invalid generated Kubai data"),
            poses: [None, None],
        }))
    })
}

pub(super) fn animated(icon: Icon) -> bool {
    with_entry(icon, |entry| !entry.definition.tracks.is_empty())
}

pub(super) fn render(icon: Icon, progress: f32) -> OwnedIcon {
    with_entry(icon, |entry| {
        let def = &entry.definition;
        let color = icon.color.map(|c| c.hex());
        let rgb = u32::from_str_radix(&color.as_deref().unwrap_or(&def.color)[1..7], 16).unwrap();
        let t = if def.tracks.is_empty() { 0.0 } else { progress };
        let pose = &mut entry.poses[usize::from(t != 0.)];
        if let Some((prev, accent, vector)) = pose
            && *prev == t.to_bits()
            && *accent == rgb
        {
            return vector.clone();
        }
        let vector = OwnedIcon::svg(icon.name, def.evaluate(t, rgb));
        *pose = Some((t.to_bits(), rgb, vector.clone()));
        vector
    })
}

impl Definition {
    fn evaluate(&self, progress: f32, color: u32) -> String {
        let mut svg = String::with_capacity(self.svg.len());
        let mut tail = self.svg.as_str();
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
