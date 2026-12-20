//! Procedural models used by the demos.

use crate::math::*;
use crate::scene::*;
use std::f32::consts::PI;

pub const EMBLEM_TUBE: f32 = 0.13;
/// Where each unit's open end sits in its own frame; the next unit starts there.
const EMBLEM_TIP: V3 = [-0.3, -1.0, 0.0];

/// Inverse of the supplied shader's per-unit step
/// `p = (p - tip).zxy; p.z = -p.z`, taking unit k+1's frame back to unit k's.
fn emblem_step_back(q: V3) -> V3 {
    v_add([q[1], -q[2], q[0]], EMBLEM_TIP)
}

/// The emblem's tube centre-lines, ported from the supplied shader's `s()`:
/// six copies of `side()` (a full edge along -x, a full edge along -y, then
/// 0.7 back along +x), chained end to end. Each copy starts at the previous
/// one's open end, in a frame swizzled zxy and flipped in z; the sixth ends
/// where the first began, so the ribbon is closed. Centred on the origin.
pub fn emblem_paths() -> Vec<[V3; 4]> {
    let unit: [V3; 4] = [[0.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [-1.0, -1.0, 0.0], EMBLEM_TIP];
    let mut paths: Vec<[V3; 4]> = (0..6)
        .map(|k| {
            unit.map(|mut p| {
                for _ in 0..k {
                    p = emblem_step_back(p);
                }
                p
            })
        })
        .collect();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in paths.iter().flatten() {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let centre = v_scale(v_add(lo, hi), 0.5);
    for path in &mut paths {
        for p in path.iter_mut() {
            *p = v_sub(*p, centre);
        }
    }
    paths
}

/// The emblem mesh: the shader's three capsules per unit (radius 0.13) as
/// tubes, with a sphere at each unit's three corners. Every open end meets
/// the next unit's first sphere, so all joints come out rounded.
pub fn emblem(color: V3) -> MeshBuf {
    let mut m = MeshBuf::default();
    let r = EMBLEM_TUBE;
    for path in emblem_paths() {
        for k in 0..3 {
            sweep(&mut m, &[path[k], path[k + 1]], &|_| r, 1.0, 1.0, 24, false, color);
        }
        for &p in &path[..3] {
            let start = m.count();
            sphere(&mut m, 14, 24, color);
            m.transform(start, &mul(&translation(p), &scaling([r; 3])));
        }
    }
    m
}

/// The supplied shader's camera rotation `cam()` at time `t`, as a matrix:
/// two turns about y, the inner one taken in x/y-swapped coordinates (so a
/// turn about x), with a small wobble during the first half of each
/// 10-second cycle.
pub fn emblem_cam(t: f32) -> M4 {
    let ry = |a: f32, v: V3| [a.cos() * v[0] + a.sin() * v[2], v[1], a.cos() * v[2] - a.sin() * v[0]];
    let sw = |v: V3| [v[1], v[0], v[2]];
    let c = t.rem_euclid(10.0);
    let w = smoothstep(1.0, 2.5, c) - smoothstep(5.0, 5.5, c);
    let a1 = -PI * 0.25 + (t * 5.0).sin() * 0.1 * w;
    let a2 = PI * 0.19 + (t * 4.0).cos() * 0.1 * w;
    let cam = |v: V3| ry(a1, sw(ry(a2, sw(v))));
    let mut m = scaling([1.0; 3]);
    for (col, e) in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].into_iter().enumerate() {
        let v = cam(e);
        m[col * 4..col * 4 + 3].copy_from_slice(&v);
    }
    m
}

/// Object rotation that shows the emblem as the shader's camera does at
/// time `t`, from a camera looking along `view_back` (object towards eye):
/// R = ours * cam^T, so both views see the same view-space picture.
pub fn emblem_view(view_back: V3, t: f32) -> M4 {
    let back = v_norm(view_back);
    let right = v_norm(v_cross([0.0, 1.0, 0.0], back));
    let up = v_cross(back, right);
    let ours = [right, up, back];
    let cam = emblem_cam(t);
    let mut r = [0.0f32; 16];
    for c in 0..3 {
        for row in 0..3 {
            // (cam^T)[k][c] = cam[c][k], stored column-major as cam[c * 4 + k]
            r[c * 4 + row] = (0..3).map(|k| ours[k][row] * cam[c * 4 + k]).sum();
        }
    }
    r[15] = 1.0;
    r
}

/// A teapot built from a lathed body and lid, plus a swept spout and handle.
/// Sits on y = 0, about 2 units tall and 4 wide.
pub fn teapot(color: V3) -> MeshBuf {
    let mut m = MeshBuf::default();
    let body = spline2(
        &[
            [0.0, 0.0],
            [0.82, 0.0],
            [1.02, 0.07],
            [1.24, 0.34],
            [1.36, 0.72],
            [1.33, 1.0],
            [1.2, 1.24],
            [1.02, 1.38],
            [0.94, 1.42],
            [0.97, 1.46],
            [0.9, 1.47],
        ],
        6,
    );
    lathe(&mut m, &body, 48, color);
    let lid = spline2(
        &[
            [0.92, 1.45],
            [0.86, 1.52],
            [0.66, 1.62],
            [0.36, 1.69],
            [0.16, 1.72],
            [0.12, 1.8],
            [0.2, 1.88],
            [0.18, 1.96],
            [0.0, 1.99],
        ],
        5,
    );
    lathe(&mut m, &lid, 48, color);

    let spout: Vec<V3> = spline2(&[[0.95, 0.45], [1.5, 0.62], [1.8, 0.98], [1.98, 1.36], [2.2, 1.56]], 8)
        .iter()
        .map(|p| [p[0], p[1], 0.0])
        .collect();
    sweep(&mut m, &spout, &|u| 0.3 - 0.19 * u.powf(0.7) + 0.05 * smoothstep(0.85, 1.0, u), 1.0, 1.0, 18, false, color);

    let handle: Vec<V3> = spline2(&[[-1.12, 1.18], [-1.58, 1.26], [-1.88, 1.06], [-1.86, 0.7], [-1.6, 0.44], [-1.22, 0.34]], 8)
        .iter()
        .map(|p| [p[0], p[1], 0.0])
        .collect();
    sweep(&mut m, &handle, &|_| 0.1, 1.0, 0.7, 14, false, color);
    m
}

/// An original small jet, nose along +z, about 4.5 units long.
pub fn jet() -> MeshBuf {
    let mut m = MeshBuf::default();
    let white = [0.92, 0.93, 0.95];
    let grey = [0.70, 0.73, 0.78];
    let red = [0.82, 0.16, 0.16];
    let dark = [0.10, 0.16, 0.28];

    // Fuselage: lathe about y, then lay it along z.
    let start = m.count();
    let prof = spline2(&[[0.0, -2.1], [0.16, -2.02], [0.26, -1.6], [0.36, -0.6], [0.38, 0.4], [0.32, 1.4], [0.18, 2.1], [0.0, 2.4]], 6);
    lathe(&mut m, &prof, 20, white);
    m.transform(start, &axis_angle([1.0, 0.0, 0.0], 0.5 * PI));
    // axis_angle about x by +90 sends +y to +z.

    // Canopy
    let start = m.count();
    sphere(&mut m, 10, 16, dark);
    m.transform(start, &mul(&translation([0.0, 0.26, 1.05]), &scaling([0.22, 0.2, 0.6])));

    // Wings (swept), stabilisers and fin.
    let start = m.count();
    slab(&mut m, &[[0.3, 0.8], [2.5, -0.35], [2.5, -0.75], [0.3, -0.7]], 0.07, grey);
    slab(&mut m, &[[-0.3, 0.8], [-0.3, -0.7], [-2.5, -0.75], [-2.5, -0.35]], 0.07, grey);
    m.transform(start, &translation([0.0, -0.08, 0.0]));
    let start = m.count();
    slab(&mut m, &[[0.15, -1.3], [1.05, -1.85], [1.05, -2.05], [0.15, -1.95]], 0.05, grey);
    slab(&mut m, &[[-0.15, -1.3], [-0.15, -1.95], [-1.05, -2.05], [-1.05, -1.85]], 0.05, grey);
    m.transform(start, &translation([0.0, 0.05, 0.0]));
    let start = m.count();
    slab(&mut m, &[[0.2, -1.1], [1.15, -1.85], [1.15, -2.1], [0.2, -2.0]], 0.06, red);
    m.transform(start, &axis_angle([0.0, 0.0, 1.0], 0.5 * PI));
    // Wing-tip stripes
    for sx in [1.0f32, -1.0] {
        let start = m.count();
        cuboid(&mut m, [2.35, -0.06, -0.76], [2.52, 0.06, -0.34], red);
        if sx < 0.0 {
            m.transform(start, &scaling([-1.0, 1.0, 1.0]));
        }
        m.transform(start, &translation([0.0, -0.08, 0.0]));
    }
    m
}
