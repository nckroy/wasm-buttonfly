//! The button: a slab with chamfered (bevelled) edges on front and back.
//!
//! Vertex layout, 9 floats: position xyz, normal xyz, uv, kind.
//! kind 0 = front face (carries the label), 1 = back face, 2 = bevel or side.

pub const HW: f32 = 1.0; // half width
pub const HH: f32 = 0.5; // half height
pub const BV: f32 = 0.075; // bevel size
pub const HT: f32 = 0.095; // half thickness
pub const FLOATS_PER_VERTEX: usize = 9;

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn push(out: &mut Vec<f32>, p: V3, n: V3, uv: [f32; 2], kind: f32) {
    out.extend_from_slice(&[p[0], p[1], p[2], n[0], n[1], n[2], uv[0], uv[1], kind]);
}

/// Emit a flat-shaded quad a-b-c-d with an outward normal (the slab is convex
/// and centred on the origin, so "outward" means pointing away from it).
fn quad(out: &mut Vec<f32>, q: [V3; 4], uv: [[f32; 2]; 4], kind: f32) {
    let mut n = cross(sub(q[1], q[0]), sub(q[3], q[0]));
    let centre = [
        (q[0][0] + q[1][0] + q[2][0] + q[3][0]) * 0.25,
        (q[0][1] + q[1][1] + q[2][1] + q[3][1]) * 0.25,
        (q[0][2] + q[1][2] + q[2][2] + q[3][2]) * 0.25,
    ];
    if dot(n, centre) < 0.0 {
        n = [-n[0], -n[1], -n[2]];
    }
    let len = dot(n, n).sqrt().max(1e-9);
    let n = [n[0] / len, n[1] / len, n[2] / len];
    for &i in &[0usize, 1, 2, 0, 2, 3] {
        push(out, q[i], n, uv[i], kind);
    }
}

fn rect(hw: f32, hh: f32, z: f32) -> [V3; 4] {
    [[-hw, -hh, z], [hw, -hh, z], [hw, hh, z], [-hw, hh, z]]
}

pub fn build() -> Vec<f32> {
    let mut out = Vec::new();
    let (iw, ih) = (HW - BV, HH - BV);
    let zf = HT; // front face plane
    let ze = HT - BV; // where the bevel meets the side wall
    let front_in = rect(iw, ih, zf);
    let front_out = rect(HW, HH, ze);
    let back_out = rect(HW, HH, -ze);
    let back_in = rect(iw, ih, -zf);
    let no_uv = [[0.0; 2]; 4];

    // Front face: v = 0 at the top so canvas rows map straight in.
    quad(&mut out, front_in, [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]], 0.0);
    // Back face (blank).
    quad(&mut out, back_in, no_uv, 1.0);

    for i in 0..4 {
        let j = (i + 1) % 4;
        quad(&mut out, [front_in[i], front_in[j], front_out[j], front_out[i]], no_uv, 2.0);
        quad(&mut out, [front_out[i], front_out[j], back_out[j], back_out[i]], no_uv, 2.0);
        quad(&mut out, [back_out[i], back_out[j], back_in[j], back_in[i]], no_uv, 2.0);
    }
    out
}
