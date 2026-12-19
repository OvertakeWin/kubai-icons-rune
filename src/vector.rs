use crate::Icon;
use rune::{El, OwnedIcon};
use std::{cell::RefCell, collections::HashMap, fmt::Write};

// Only the checked-in generator produces KBI data. Custom icons take Rune's
// restricted SVG route and cannot enter this decoder or the static cache.
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        self.0
            .split_off(..N)
            .expect("truncated icon")
            .try_into()
            .unwrap()
    }
    fn len(&mut self) -> usize {
        u16::from_le_bytes(self.bytes()) as usize
    }
    fn text(&mut self) -> String {
        let n = self.len();
        std::str::from_utf8(self.0.split_off(..n).unwrap())
            .unwrap()
            .to_owned()
    }
    fn number(&mut self) -> f32 {
        f32::from_le_bytes(self.bytes())
    }
    fn track(&mut self) -> Track {
        let flags = self.len();
        let count = flags & 0x7fff;
        if flags & 0x8000 == 0 {
            Track::Numbers((0..count).map(|_| self.number()).collect())
        } else {
            Track::Discrete((0..count).map(|_| self.text()).collect())
        }
    }
    fn layer(&mut self) -> Layer {
        let image = Image::new(self.text());
        let keys = (0..self.len())
            .map(|_| std::array::from_fn(|_| self.number()))
            .collect();
        let count = self.len();
        let mask = (count != 0).then(|| Cutout {
            center: [self.number(), self.number()],
            radii: (0..count).map(|_| self.number()).collect(),
        });
        Layer { image, keys, mask }
    }
}

enum Track {
    Numbers(Vec<f32>),
    Discrete(Vec<String>),
}
struct Entry {
    color: u32,
    tracks: Vec<Track>,
    full: Image,
    layers: Vec<Layer>,
}
impl Entry {
    fn decode(source: &[u8]) -> Self {
        let data =
            rune_deflate::decompress_raw_limit(source.strip_prefix(b"KBI1").unwrap(), 1024 * 1024)
                .expect("invalid Kubai data");
        let mut r = Reader(&data);
        let [red, green, blue] = r.bytes();
        let color = u32::from_be_bytes([0, red, green, blue]);
        let full = Image::new(r.text());
        let tracks = (0..r.len()).map(|_| r.track()).collect();
        let layers = (0..r.len()).map(|_| r.layer()).collect();
        assert!(r.0.is_empty());
        Self {
            color,
            full,
            tracks,
            layers,
        }
    }
}

struct Layer {
    image: Image,
    keys: Vec<[f32; 5]>,
    mask: Option<Cutout>,
}
struct Cutout {
    center: [f32; 2],
    radii: Vec<f32>,
}
impl Layer {
    fn draw(&mut self, name: &str, size: f32, t: f32, color: u32, tracks: &[Track]) -> El {
        let mut part = rune::icon(self.image.at(name, t, color, tracks), size).a11y_hidden();
        if !self.keys.is_empty() {
            let p = t * (self.keys.len() - 1) as f32;
            let a = self.keys[p.floor() as usize];
            let b = self.keys[p.ceil() as usize];
            let [x, y, angle, scale, alpha] =
                std::array::from_fn(|i| a[i] + (b[i] - a[i]) * p.fract());
            if angle != 0. || scale != 1. || x != 0. || y != 0. {
                let (sin, cos) = angle.sin_cos();
                part = part.transform_matrix([
                    scale * cos,
                    scale * sin,
                    -scale * sin,
                    scale * cos,
                    x * size,
                    y * size,
                ]);
            }
            if alpha != 1. {
                part = part.layer_opacity(alpha.clamp(0., 1.));
            }
        }
        part
    }
}

thread_local! {static CACHE:RefCell<HashMap<usize,Entry>>=RefCell::default();}
fn with_entry<T>(icon: Icon, f: impl FnOnce(&mut Entry) -> T) -> T {
    CACHE.with_borrow_mut(|cache| {
        let key = icon.source.as_ptr() as usize;
        if cache.len() >= 256 && !cache.contains_key(&key) {
            cache.clear();
        }
        f(cache
            .entry(key)
            .or_insert_with(|| Entry::decode(icon.source)))
    })
}
fn rgb(icon: Icon, default: u32) -> u32 {
    icon.color.map_or(default, |c| {
        u32::from_str_radix(&c.hex()[1..7], 16).unwrap()
    })
}
pub(super) fn animated(icon: Icon) -> bool {
    with_entry(icon, |e| !e.tracks.is_empty())
}
pub(super) fn render(icon: Icon, t: f32) -> OwnedIcon {
    with_entry(icon, |e| {
        e.full.at(icon.name, t, rgb(icon, e.color), &e.tracks)
    })
}
pub(super) fn element(icon: Icon, size: f32, t: f32) -> El {
    with_entry(icon, |e| {
        let color = rgb(icon, e.color);
        match e.layers.as_mut_slice() {
            [] => rune::icon(e.full.at(icon.name, t, color, &e.tracks), size),
            [layer] => layer.draw(icon.name, size, t, color, &e.tracks),
            layers => {
                let group = || rune::el().size(size, size);
                let mut stack = group();
                for layer in layers {
                    stack = stack.child(
                        layer
                            .draw(icon.name, size, t, color, &e.tracks)
                            .absolute(0., 0.),
                    );
                    if let Some(mask) = &layer.mask {
                        let p = t * (mask.radii.len() - 1) as f32;
                        let r = mask.radii[p.floor() as usize];
                        let radius = size * (r + (mask.radii[p.ceil() as usize] - r) * p.fract());
                        let base =
                            stack.cutout_circle(mask.center.map(|v| v * size), radius, radius);
                        stack = group().child(base.absolute(0., 0.));
                    }
                }
                stack
            }
        }
    })
}

// Compile substitutions once. The hot path never parses XML attributes,
// color formulas, numeric keys or JSON. Rune rasterizes only changed vectors.
enum Part {
    Literal(std::ops::Range<usize>),
    Motion(usize),
    Paint(u32, u32),
}
struct Image {
    source: String,
    parts: Vec<Part>,
    moving: bool,
    poses: [Vec<(u32, u32, OwnedIcon)>; 2],
}
impl Image {
    fn new(source: String) -> Self {
        let mut parts = Vec::new();
        let mut start = 0;
        let mut moving = false;
        while let Some(i) = source[start..].find(['@', '$']) {
            let i = start + i;
            if i > start {
                parts.push(Part::Literal(start..i));
            }
            if source[i..].starts_with("${") {
                let end = i + source[i..].find('}').unwrap();
                parts.push(Part::Motion(source[i + 2..end].parse().unwrap()));
                moving = true;
                start = end + 1;
            } else if source.as_bytes()[i] == b'@' {
                let end = i + 1 + source[i + 1..].find('@').unwrap();
                let weights = &source[i + 1..end];
                let (a, b) = if let Some((a, b)) = weights.split_once(',') {
                    (a.parse().unwrap(), b.parse().unwrap())
                } else {
                    match weights.parse::<i32>().unwrap() {
                        0 => (1000, 0),
                        n if n < 0 => (n.unsigned_abs(), 0),
                        n => (n as u32, 1000 - n as u32),
                    }
                };
                parts.push(Part::Paint(a, b));
                start = end + 1;
            } else {
                parts.push(Part::Literal(i..i + 1));
                start = i + 1;
            }
        }
        parts.push(Part::Literal(start..source.len()));
        Self {
            source,
            parts,
            moving,
            poses: Default::default(),
        }
    }
    fn at(&mut self, name: &str, progress: f32, color: u32, tracks: &[Track]) -> OwnedIcon {
        let t = if self.moving { progress } else { 0. };
        let poses = &mut self.poses[usize::from(t != 0.)];
        if let Some(i) = poses.iter().position(|p| p.1 == color) {
            if poses[i].0 == t.to_bits() {
                return poses[i].2.clone();
            }
            poses.swap_remove(i);
        } else if poses.len() == 8 {
            poses.remove(0);
        }
        let mut svg = String::with_capacity(self.source.len() + 32);
        for part in &self.parts {
            match part {
                Part::Literal(range) => svg.push_str(&self.source[range.clone()]),
                Part::Motion(i) => match &tracks[*i] {
                    Track::Numbers(keys) => {
                        let p = t * (keys.len() - 1) as f32;
                        let a = keys[p.floor() as usize];
                        let b = keys[p.ceil() as usize];
                        if a == b || p.fract() == 0. {
                            write!(svg, "{a}").unwrap();
                        } else {
                            write!(svg, "{:.4}", a + (b - a) * p.fract()).unwrap();
                        }
                    }
                    Track::Discrete(keys) => {
                        svg.push_str(&keys[(t * (keys.len() - 1) as f32).round() as usize])
                    }
                },
                Part::Paint(a, b) => {
                    svg.push('#');
                    for shift in [16, 8, 0] {
                        let value =
                            ((((color >> shift) & 255) * a + 255 * b + 500) / 1000).min(255);
                        write!(svg, "{value:02x}").unwrap();
                    }
                }
            }
        }
        let vector = OwnedIcon::svg(name, svg);
        poses.push((t.to_bits(), color, vector.clone()));
        vector
    }
}
