//! Procedural models used by the demos.

use crate::math::*;
use crate::scene::*;
use std::f32::consts::PI;

/// Points around a rounded rectangle of half-size a x b with corner radius
/// rc, in the plane spanned by unit vectors u and v.
fn rounded_rect(a: f32, b: f32, rc: f32, u: V3, v: V3) -> Vec<V3> {
    let mut pts2 = Vec::new();
    let corners = [(a - rc, b - rc, 0.0), (-(a - rc), b - rc, 0.5 * PI), (-(a - rc), -(b - rc), PI), (a - rc, -(b - rc), 1.5 * PI)];
    for (k, &(cx, cy, start)) in corners.iter().enumerate() {
        for s in 0..=12 {
            let th = start + s as f32 / 12.0 * 0.5 * PI;
            pts2.push([cx + rc * th.cos(), cy + rc * th.sin()]);
        }
        // straight run to the next corner's first point
        let last = *pts2.last().unwrap();
        let (nx, ny, ns) = corners[(k + 1) % 4];
        let next = [nx + rc * ns.cos(), ny + rc * ns.sin()];
        let len = ((next[0] - last[0]).powi(2) + (next[1] - last[1]).powi(2)).sqrt();
        let steps = (len / 0.08).ceil() as usize;
        for s in 1..steps {
            let t = s as f32 / steps as f32;
            pts2.push([last[0] + (next[0] - last[0]) * t, last[1] + (next[1] - last[1]) * t]);
        }
    }
    pts2.iter().map(|p| v_add(v_scale(u, p[0]), v_scale(v, p[1]))).collect()
}

/// An original emblem: three mutually perpendicular rounded golden
/// rectangles of tube, interlocked like Borromean rings.
pub fn emblem(colors: [V3; 3]) -> MeshBuf {
    let mut m = MeshBuf::default();
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let planes = [(x, y), (y, z), (z, x)];
    for (k, (u, v)) in planes.into_iter().enumerate() {
        let path = rounded_rect(1.0, 0.618, 0.3, u, v);
        sweep(&mut m, &path, &|_| 0.105, 1.0, 1.0, 20, true, colors[k]);
    }
    m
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
