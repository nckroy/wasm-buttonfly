//! Procedural texture maps. Surface maps are square and wrap on the mesh uvs;
//! environment maps are latitude-longitude (2:1) and are looked up by
//! reflection vector, which makes things look chrome-plated.

use crate::math::smoothstep;
use crate::scene::{fbm, noise};

pub struct Tex {
    pub name: &'static str,
    /// Latitude-longitude environment map, looked up by reflection vector.
    pub env: bool,
    /// Live mirror: the host renders the real scene into a cube map around
    /// the object every frame. No bitmap.
    pub live: bool,
}

pub const TEXTURES: [Tex; 11] = [
    Tex { name: "Checker", env: false, live: false },
    Tex { name: "Marble", env: false, live: false },
    Tex { name: "Wood", env: false, live: false },
    Tex { name: "Brick", env: false, live: false },
    Tex { name: "Blueprint", env: false, live: false },
    Tex { name: "Chrome", env: false, live: true },
    Tex { name: "Sky", env: true, live: false },
    Tex { name: "Studio", env: true, live: false },
    Tex { name: "Sunset", env: true, live: false },
    Tex { name: "Candy stripes", env: true, live: false },
    Tex { name: "Gold", env: true, live: false },
];

/// The sky map, also drawn as the backdrop that live chrome reflects.
pub const SKY: usize = 6;

pub fn is_live(id: usize) -> bool {
    TEXTURES.get(id).is_some_and(|t| t.live)
}

pub fn is_env(id: usize) -> bool {
    TEXTURES.get(id).is_some_and(|t| t.env)
}

pub fn size(id: usize) -> (usize, usize) {
    if is_env(id) {
        (512, 256)
    } else {
        (256, 256)
    }
}

type C = [f32; 3];

fn mix(a: C, b: C, t: f32) -> C {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Tileable fbm: blend four offset copies so the map wraps seamlessly.
fn tile_fbm(u: f32, v: f32, scale: f32, oct: u32, seed: u32) -> f32 {
    let f = |x: f32, y: f32| fbm(x * scale, y * scale, oct, seed);
    let a = f(u, v);
    let b = f(u - 1.0, v);
    let c = f(u, v - 1.0);
    let d = f(u - 1.0, v - 1.0);
    let top = a * (1.0 - u) + b * u;
    let bot = c * (1.0 - u) + d * u;
    top * (1.0 - v) + bot * v
}

fn surface(id: usize, u: f32, v: f32) -> C {
    match id {
        0 => {
            let k = ((u * 8.0).floor() + (v * 8.0).floor()) as i32 & 1;
            if k == 0 { [0.93, 0.92, 0.88] } else { [0.78, 0.12, 0.14] }
        }
        1 => {
            let t = tile_fbm(u, v, 5.0, 5, 11);
            let vein = ((u + v) * 6.0 * std::f32::consts::PI + t * 14.0).sin().abs().powf(0.35);
            mix([0.30, 0.32, 0.38], [0.94, 0.93, 0.90], vein)
        }
        2 => {
            let t = tile_fbm(u, v, 4.0, 4, 23);
            let (x, y) = (u - 0.5, (v - 0.5) * 0.25);
            let ring = ((x * x + y * y).sqrt() * 40.0 + t * 6.0).fract();
            let g = smoothstep(0.0, 0.25, ring) * (1.0 - smoothstep(0.6, 1.0, ring));
            mix([0.45, 0.25, 0.10], [0.80, 0.56, 0.30], g * 0.8 + noise(u * 200.0, v * 6.0, 3) * 0.2)
        }
        3 => {
            let rows = 8.0;
            let row = (v * rows).floor();
            let bu = u * 4.0 + if row as i32 % 2 == 1 { 0.5 } else { 0.0 };
            let (fu, fv) = (bu.fract(), (v * rows).fract());
            let mortar = fu < 0.04 || fv < 0.08;
            if mortar {
                [0.78, 0.76, 0.70]
            } else {
                let n = noise(bu.floor() * 3.1 + row, row * 1.7, 5) * 0.25 + tile_fbm(u, v, 16.0, 3, 9) * 0.2;
                mix([0.55, 0.18, 0.12], [0.78, 0.36, 0.24], n * 2.0)
            }
        }
        _ => {
            let line = |x: f32, n: f32, w: f32| ((x * n).fract() < w) as i32 as f32;
            let g = line(u, 16.0, 0.04).max(line(v, 16.0, 0.04)) * 0.5 + line(u, 4.0, 0.012).max(line(v, 4.0, 0.012)) * 0.5;
            mix([0.08, 0.22, 0.55], [0.75, 0.86, 1.0], g)
        }
    }
}

/// Environment colour for a direction given as longitude u and latitude v
/// (v = 0 straight up, 1 straight down).
fn env(id: usize, u: f32, v: f32) -> C {
    let up = 1.0 - 2.0 * v; // +1 zenith .. -1 nadir
    let lon = u * 2.0 * std::f32::consts::PI;
    match id {
        6 => {
            if up > 0.0 {
                let sky = mix([0.75, 0.85, 0.98], [0.18, 0.38, 0.80], up.powf(0.6));
                let cloud = smoothstep(0.55, 0.8, fbm(lon * 2.0, up * 8.0, 4, 7)) * (1.0 - up);
                let sun = (-((lon - 1.0).powi(2) + (up - 0.45).powi(2)) * 300.0).exp();
                mix(sky, [1.0, 1.0, 1.0], (cloud + sun).min(1.0))
            } else {
                let d = -up;
                let x = lon.cos() / d.max(0.05);
                let z = lon.sin() / d.max(0.05);
                let k = ((x * 0.6).floor() + (z * 0.6).floor()) as i32 & 1;
                let ground = if k == 0 { [0.25, 0.30, 0.22] } else { [0.45, 0.48, 0.40] };
                mix([0.70, 0.75, 0.80], ground, smoothstep(0.0, 0.25, d))
            }
        }
        7 => {
            let mut c = mix([0.05, 0.05, 0.07], [0.20, 0.20, 0.24], (up * 0.5 + 0.5).powi(2));
            // softbox strips
            for (l0, h0, w, b) in [(0.6, 0.55, 0.25, 1.6), (2.9, 0.25, 0.35, 1.1), (4.7, 0.7, 0.18, 1.4)] {
                let dl = ((lon - l0 + 3.0 * std::f32::consts::PI).rem_euclid(2.0 * std::f32::consts::PI)) - std::f32::consts::PI;
                let s = smoothstep(w, w * 0.6, dl.abs()) * smoothstep(0.22, 0.12, (up - h0).abs());
                c = mix(c, [b, b, b * 1.02], s.min(1.0));
            }
            let floor = smoothstep(-0.05, -0.3, up);
            mix(c, [0.10, 0.10, 0.12], floor)
        }
        8 => {
            if up > -0.02 {
                let h = up.max(0.0);
                let c = mix([1.0, 0.55, 0.20], [0.30, 0.15, 0.45], h.powf(0.5));
                let sun = (-((lon - 3.4).powi(2) * 2.0 + (up - 0.06).powi(2) * 60.0) * 25.0).exp();
                mix(c, [1.0, 0.92, 0.6], sun.min(1.0))
            } else {
                let d = -up;
                let sh = noise(lon * 30.0, d * 80.0, 4) * 0.3;
                mix([0.55, 0.25, 0.20], [0.06, 0.04, 0.10], (d * 3.0 + sh).min(1.0))
            }
        }
        9 => {
            let band = ((up * 6.0 + (lon * 2.0).sin() * 0.15).fract() * 4.0) as usize;
            let cols = [[0.95, 0.25, 0.30], [0.98, 0.95, 0.92], [0.20, 0.55, 0.95], [0.98, 0.85, 0.20]];
            cols[band.min(3)]
        }
        _ => {
            let base = mix([0.35, 0.20, 0.04], [1.0, 0.86, 0.45], (up * 0.5 + 0.5).powf(1.5));
            let glint = smoothstep(0.85, 1.0, fbm(lon * 3.0, up * 3.0, 3, 17));
            mix(base, [1.0, 0.97, 0.85], glint)
        }
    }
}

pub fn build(id: usize) -> Vec<u8> {
    let (w, h) = size(id);
    let mut out = Vec::with_capacity(w * h * 4);
    let env_map = is_env(id);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let c = if env_map { env(id, u, v) } else { surface(id, u, v) };
            for ch in c {
                out.push((ch.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
            out.push(255);
        }
    }
    out
}
