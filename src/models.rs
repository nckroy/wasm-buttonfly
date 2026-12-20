//! Procedural models used by the demos.

use crate::math::*;
use crate::scene::*;
use std::f32::consts::PI;

/// POV-Ray `rotate <x, y, z>`: about X, then Y, then Z, by degrees.
fn pov_rotate(p: V3, deg: V3) -> V3 {
    let [mut x, mut y, mut z] = p;
    let (s, c) = deg[0].to_radians().sin_cos();
    (y, z) = (y * c - z * s, y * s + z * c);
    let (s, c) = deg[1].to_radians().sin_cos();
    (x, z) = (x * c + z * s, -x * s + z * c);
    let (s, c) = deg[2].to_radians().sin_cos();
    (x, y) = (x * c - y * s, x * s + y * c);
    [x, y, z]
}

pub const EMBLEM_TUBE: f32 = 0.13;
const EMBLEM_GAP: f32 = 0.70;

/// The emblem's tube centre-lines, ported from the supplied POV-Ray model:
/// six copies of a three-segment unit (a full edge along X, a full edge
/// along Y, then 70% of an edge back along X, which leaves the gap). Each
/// copy is translated to the cube centre, mirrored in z by (-1)^i and
/// rotated by the file's rotations. POV-Ray is left-handed, so z is flipped
/// at the end to keep the same handedness in WebGL.
pub fn emblem_paths() -> Vec<[V3; 4]> {
    let unit: [V3; 4] = [[0.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [-1.0, -1.0, 0.0], [-1.0 + EMBLEM_GAP, -1.0, 0.0]];
    (0..6)
        .map(|i| {
            unit.map(|p| {
                let mut p = v_add(p, [0.5, 0.5, 0.5]);
                p[2] *= if i % 2 == 0 { 1.0 } else { -1.0 };
                match i % 3 {
                    1 => p = pov_rotate(p, [-90.0, 0.0, -90.0]),
                    2 => p = pov_rotate(p, [90.0, 90.0, 0.0]),
                    _ => {}
                }
                [p[0], p[1], -p[2]]
            })
        })
        .collect()
}

/// The emblem mesh: a cylinder per segment and a sphere at every vertex and
/// open tip (the POV model's rounded joints and end caps), centred on the
/// origin in a unit cube.
pub fn emblem(color: V3) -> MeshBuf {
    let mut m = MeshBuf::default();
    let r = EMBLEM_TUBE;
    for path in emblem_paths() {
        for k in 0..3 {
            sweep(&mut m, &[path[k], path[k + 1]], &|_| r, 1.0, 1.0, 24, false, color);
        }
        for p in path {
            let start = m.count();
            sphere(&mut m, 14, 24, color);
            m.transform(start, &mul(&translation(p), &scaling([r; 3])));
        }
    }
    m
}

/// Rotation that shows the emblem the way the POV-Ray camera does (looking
/// down the cube diagonal, y up) from a camera looking along `view_back`
/// (the unit vector from the object towards the eye).
pub fn emblem_view(view_back: V3) -> M4 {
    let basis = |back: V3| {
        let right = v_norm(v_cross([0.0, 1.0, 0.0], back));
        let up = v_cross(back, right);
        [right, up, back]
    };
    // POV camera at <4.2, 4.2, 4.2>, which is (1, 1, -1) after the z flip.
    let pov = basis(v_norm([1.0, 1.0, -1.0]));
    let mine = basis(v_norm(view_back));
    // R = mine * pov^T : sends each POV camera axis to the matching axis here.
    let mut r = [0.0f32; 16];
    for c in 0..3 {
        for row in 0..3 {
            r[c * 4 + row] = (0..3).map(|k| mine[k][row] * pov[k][c]).sum();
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
