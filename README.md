# buttonfly (WebAssembly)

**Live:** https://nckroy.github.io/wasm-buttonfly/

A take on **buttonfly**, the flying 3D button menu from SGI IRIX workstations,
running in the browser.

Pick a button and it flips over and flies forward until it fills the screen;
its sub-buttons then fly out of it. Right-click (popup menu), Esc, Backspace
or the Back button flies back out. Arrow keys + Enter navigate, Home goes to
the top.

Click the empty background to fly back one level, like the original.

## Demos

The *Demos* button opens six demos that live behind their buttons: the
button flips forward, fills the screen, and the demo fades in. Apart from
the emblem's geometry, they are original work in the spirit of 1990s
workstation demos, not copies of SGI's.

- **Emblem** – a tube-cube emblem over a mirror floor. Its geometry
  and finish are ported from a supplied ray-marching shader: six
  copies of a three-segment tube unit (radius 0.13, rounded joints), each
  starting where the last one ends, forming one closed ribbon; a pure
  mirror finish. It rests end-on, looking straight down the cube's
  diagonal with one set of edges vertical. Drag to spin it yourself.
- **Teapot** – a procedurally modelled teapot (lathed body and lid, swept
  spout and handle; not Newell's original patch data). Drag to turn.
- **Reflections** – chrome sphere, torus and teapot over a mirror floor.
  Drag to orbit.
- **Flight** – an original low-poly jet over endless fractal terrain with
  water and fog. Drag (or arrow keys) to bank and climb.
- **Ripple** – a wave-equation pool; click or drag to make waves.
- **Bounce** – colliding spheres in a box; click to kick, drag to orbit.

Emblem, Teapot and Reflections take **texture maps** from the picker bar
(or press T): surface maps (checker, marble, wood, brick, blueprint),
painted reflection maps (sky, studio, sunset, candy stripes, gold) and
**Chrome**, a true mirror finish. For Chrome, the core places a reflection
probe at each object and the host renders the live scene into a cube map
from there every frame, so chrome objects mirror the floor, the sky and each
other (inter-reflections build up one frame at a time).

All textures are generated procedurally in the wasm core.

## How it's split

- `src/` – Rust compiled to `wasm32-unknown-unknown`, no dependencies and no
  wasm-bindgen. It owns the menu parser, grid layout, picking, the animation
  state machine and the bevelled button mesh, and writes per-button model and
  normal matrices into linear memory each frame.
  - `menu.rs` parser, `mesh.rs` button geometry, `math.rs` matrices,
    `lib.rs` state machine and exports, `demos.rs` the demos, `models.rs`
    emblem/teapot/jet, `scene.rs` meshes, draw list and probes,
    `textures.rs` procedural texture maps.
- `web/buttonfly.js` – WebGL 2 host: uploads the mesh, renders each label into
  a texture-array layer, draws one call per button, and runs the HTML overlays
  (breadcrumbs, popup menu, dialogs, menu editor).
- `web/index.html` – page, styles and the default menu.

The background is shaded exactly like a button face seen head-on, so a button
that fills the screen hands over to the background with no visible seam.

## Menu file

```
background 0.10 0.13 0.32        # root background (0..1 or 0..255)
color 0.8 0.2 0.2                # colour for following buttons at this level
"Label\nSecond line"  msg Hello  # a button and its action
"Submenu" {                      # sub-buttons in braces
  "Child"  url https://example.com
}
```

Actions: `url`, `msg`, `demo <emblem|teapot|reflections|flight|ripple|bounce>`,
`edit`, `about`, `back`, `top`. Edit it live with
*Edit menu…*; edits are kept in localStorage.

## Build and run

```
rustup target add wasm32-unknown-unknown
./build.sh                       # builds and copies web/buttonfly.wasm
python3 -m http.server -d web    # then open http://localhost:8000
cargo test --lib                 # parser tests
```

## Deploying

GitHub Pages serves the `gh-pages` branch, which holds the contents of
`web/`. After `./build.sh`, commit, then:

```
git subtree push --prefix web origin gh-pages
```

## License

Copyright 2026 Nicole Roy. Licensed under the Apache License, Version 2.0;
see [LICENSE](LICENSE).

buttonfly was a demo on Silicon Graphics IRIX workstations; this project is
an unofficial tribute and is not affiliated with or endorsed by SGI or its
successors. The emblem is modelled on SGI's cube logo, which is a trademark
of its owner. The other models, the textures and the demos are original.
