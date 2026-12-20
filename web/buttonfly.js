// buttonfly host: loads the wasm core, owns WebGL 2, label textures, the demo
// scene renderer and the HTML overlays. Everything that moves is decided
// inside buttonfly.wasm.
{
  const $ = id => document.getElementById(id);
  const canvas = $('c');
  const STRIDE = 36, FPV = 9, TEX_W = 512, TEX_H = 236;
  const SFPV = 11, ITEM = 29, CUBE = 256;
  const STORE = 'buttonfly.menu';
  const DEMOS = ['emblem', 'teapot', 'reflections', 'flight', 'ripple', 'bounce'];
  const HINTS = [
    'Drag to spin the emblem yourself; it keeps the spin you give it.',
    'Drag to turn the teapot. Pick a texture map below.',
    'Drag to orbit. Chrome mirrors the live scene; the reflection maps are painted environments.',
    'Hold and drag to fly: left and right bank, up and down climb. Arrow keys work too.',
    'Click or drag on the water to make waves.',
    'Click to kick the balls. Drag to orbit.',
  ];

  // Lighting for the buttons. The background is shaded exactly like a face
  // seen head-on, so a button that fills the screen hands over seamlessly.
  const norm = v => { const l = Math.hypot(...v); return v.map(x => x / l); };
  const L1 = norm([0.32, 0.5, 0.8]), L2 = norm([-0.55, -0.35, 0.75]);
  const AMB = 0.3, K1 = 0.62, K2 = 0.14;
  const FACE = AMB + K1 * L1[2] + K2 * L2[2];

  const VS = `#version 300 es
  layout(location=0) in vec3 aPos;
  layout(location=1) in vec3 aNrm;
  layout(location=2) in vec2 aUV;
  layout(location=3) in float aKind;
  uniform mat4 uVP, uModel, uNormal;
  out vec3 vN, vW; out vec2 vUV; out float vKind;
  void main(){
    vec4 w = uModel * vec4(aPos, 1.0);
    vW = w.xyz; vN = mat3(uNormal) * aNrm; vUV = aUV; vKind = aKind;
    gl_Position = uVP * w;
  }`;
  const FS = `#version 300 es
  precision highp float; precision highp sampler2DArray;
  in vec3 vN, vW; in vec2 vUV; in float vKind;
  uniform vec3 uColor, uL1, uL2; uniform float uLayer, uAmb, uK1, uK2;
  uniform sampler2DArray uTex;
  out vec4 o;
  void main(){
    vec3 n = normalize(vN);
    float d = uAmb + uK1 * max(dot(n, uL1), 0.0) + uK2 * max(dot(n, uL2), 0.0);
    vec3 base = uColor;
    if (vKind < 0.5) { vec4 t = texture(uTex, vec3(vUV, uLayer)); base = base * (1.0 - t.a) + t.rgb; }
    vec3 c = base * d;
    if (vKind > 1.5) { vec3 h = normalize(uL1 + normalize(-vW)); c += 0.38 * pow(max(dot(n, h), 0.0), 28.0); }
    o = vec4(c, 1.0);
  }`;

  // Demo scenes: lit vertex-coloured meshes with optional surface maps,
  // latitude-longitude reflection maps, live cube-map chrome and a sky.
  const SVS = `#version 300 es
  layout(location=0) in vec3 aPos;
  layout(location=1) in vec3 aNrm;
  layout(location=2) in vec3 aCol;
  layout(location=3) in vec2 aUV;
  uniform mat4 uVP, uModel;
  out vec3 vN, vW, vC; out vec2 vUV;
  void main(){
    vec4 w = uModel * vec4(aPos, 1.0);
    vW = w.xyz; vN = mat3(uModel) * aNrm; vC = aCol; vUV = aUV;
    gl_Position = uVP * w;
  }`;
  const SFS = `#version 300 es
  precision highp float;
  in vec3 vN, vW, vC; in vec2 vUV;
  uniform vec4 uTint; uniform float uSpec, uShin, uUnlit, uMode, uReflect, uFog;
  uniform vec3 uEye, uLight, uFogColor;
  uniform sampler2D uTex; uniform samplerCube uCube;
  out vec4 o;
  const float PI = 3.14159265;
  vec2 latlong(vec3 d){ return vec2(atan(d.x, -d.z) / (2.0 * PI) + 0.5, acos(clamp(d.y, -1.0, 1.0)) / PI); }
  void main(){
    if (uMode > 3.5) { o = vec4(textureLod(uTex, latlong(normalize(vW)), 0.0).rgb, 1.0); return; }
    vec3 n = normalize(vN);
    vec3 V = normalize(uEye - vW);
    vec3 base = vC * uTint.rgb;
    if (uMode > 0.5 && uMode < 1.5) base *= texture(uTex, vUV * vec2(2.0, 1.0)).rgb;
    vec3 c = base;
    if (uUnlit < 0.5) c *= 0.26 + 0.74 * max(dot(n, uLight), 0.0) + 0.1 * max(-n.y, 0.0);
    vec3 R = reflect(-V, n);
    if (uMode > 1.5 && uMode < 2.5) c = mix(c, textureLod(uTex, latlong(R), 0.0).rgb * uTint.rgb, uReflect);
    if (uMode > 2.5) c = mix(c, texture(uCube, R).rgb * uTint.rgb, uReflect);
    if (uUnlit < 0.5) c += uSpec * pow(max(dot(n, normalize(uLight + V)), 0.0), uShin);
    float f = exp(-pow(length(vW - uEye) * uFog, 2.0));
    o = vec4(mix(uFogColor, c, f), uTint.a);
  }`;

  let X, gl, prog, sprog, U = {}, S = {}, btnVao, tex, nVerts = 0, lastKey = '', lastHover = -2, lastDemo = -2;
  const meshes = [], texCache = [], cubes = [];
  let dummyCube;
  const state = { menu: null }; // null = the built-in default

  const mem = () => X.memory.buffer;
  // Views onto wasm memory. Take the pointer first: a call that allocates
  // can grow (and so detach) the memory buffer.
  const f32 = (ptr, n) => new Float32Array(mem(), ptr, n);
  const u8 = (ptr, n) => new Uint8Array(mem(), ptr, n);
  const u16 = (ptr, n) => new Uint16Array(mem(), ptr, n);
  const readStr = len => new TextDecoder().decode(u8(X.str_ptr(), len).slice());
  const label = id => readStr(X.node_label(id));
  const action = id => readStr(X.node_action(id));
  const flat = s => s.replace(/\n/g, ' ');

  function program(vs, fs, names, out) {
    const sh = (type, src) => {
      const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      return s;
    };
    const p = gl.createProgram();
    gl.attachShader(p, sh(gl.VERTEX_SHADER, vs));
    gl.attachShader(p, sh(gl.FRAGMENT_SHADER, fs));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    for (const n of names) out[n] = gl.getUniformLocation(p, n);
    return p;
  }

  function compile() {
    prog = program(VS, FS, ['uVP', 'uModel', 'uNormal', 'uColor', 'uLayer', 'uTex', 'uL1', 'uL2', 'uAmb', 'uK1', 'uK2'], U);
    gl.useProgram(prog);
    gl.uniform3fv(U.uL1, L1); gl.uniform3fv(U.uL2, L2);
    gl.uniform1f(U.uAmb, AMB); gl.uniform1f(U.uK1, K1); gl.uniform1f(U.uK2, K2);
    gl.uniform1i(U.uTex, 2);

    sprog = program(SVS, SFS, ['uVP', 'uModel', 'uTint', 'uSpec', 'uShin', 'uUnlit', 'uMode', 'uReflect', 'uFog', 'uEye', 'uLight', 'uFogColor', 'uTex', 'uCube'], S);
    gl.useProgram(sprog);
    gl.uniform1i(S.uTex, 0); gl.uniform1i(S.uCube, 1);

    nVerts = X.mesh_vertices();
    const data = f32(X.mesh_ptr(), nVerts * FPV).slice();
    btnVao = gl.createVertexArray();
    gl.bindVertexArray(btnVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    const attr = (loc, size, off) => {
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, size, gl.FLOAT, false, FPV * 4, off * 4);
    };
    attr(0, 3, 0); attr(1, 3, 3); attr(2, 2, 6); attr(3, 1, 8);
    gl.enable(gl.DEPTH_TEST);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);

    dummyCube = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_CUBE_MAP, dummyCube);
    for (let f = 0; f < 6; f++)
      gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + f, 0, gl.RGBA8, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([0, 0, 0, 255]));
  }

  // One texture-array layer per menu node, holding its embossed label.
  function buildLabels() {
    const n = X.node_count();
    const cv = document.createElement('canvas');
    cv.width = TEX_W; cv.height = TEX_H;
    const g = cv.getContext('2d');
    if (tex) gl.deleteTexture(tex);
    tex = gl.createTexture();
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, tex);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texImage3D(gl.TEXTURE_2D_ARRAY, 0, gl.RGBA8, TEX_W, TEX_H, n, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    const family = '"Helvetica Neue", Helvetica, Arial, sans-serif';
    for (let id = 0; id < n; id++) {
      g.clearRect(0, 0, TEX_W, TEX_H);
      const lines = label(id).split('\n');
      const [r, gg, b] = [0, 1, 2].map(c => X.node_color(id, c));
      const dark = 0.2126 * r + 0.7152 * gg + 0.0722 * b > 0.52;
      let fs = 104;
      g.font = `700 ${fs}px ${family}`;
      const widest = Math.max(1, ...lines.map(l => g.measureText(l).width));
      fs = Math.min(fs, fs * (TEX_W * 0.84) / widest, (TEX_H * 0.8) / (lines.length * 1.08));
      g.font = `700 ${fs}px ${family}`;
      g.textAlign = 'center'; g.textBaseline = 'middle';
      const lh = fs * 1.08, y0 = TEX_H / 2 - (lines.length - 1) * lh / 2 + fs * 0.04;
      const pass = (dx, dy, style) => {
        g.fillStyle = style;
        lines.forEach((l, i) => g.fillText(l, TEX_W / 2 + dx, y0 + i * lh + dy));
      };
      const sh = Math.max(2, fs * 0.04);
      if (dark) { pass(sh * 0.6, sh * 0.6, 'rgba(255,255,255,.45)'); pass(0, 0, '#16181e'); }
      else { pass(sh, sh, 'rgba(0,0,0,.5)'); pass(0, 0, '#fff'); }
      gl.texSubImage3D(gl.TEXTURE_2D_ARRAY, 0, 0, 0, id, TEX_W, TEX_H, 1, gl.RGBA, gl.UNSIGNED_BYTE, cv);
    }
    gl.generateMipmap(gl.TEXTURE_2D_ARRAY);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    const an = gl.getExtension('EXT_texture_filter_anisotropic');
    if (an) gl.texParameterf(gl.TEXTURE_2D_ARRAY, an.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(8, gl.getParameter(an.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
  }

  // Returns null, or {line, msg} if the menu file has an error.
  function loadMenu(text) {
    const bytes = new TextEncoder().encode(text);
    const p = X.alloc(bytes.length);
    u8(p, bytes.length).set(bytes);
    const r = X.load_menu(p, bytes.length);
    X.dealloc(p, bytes.length);
    if (r !== 0) return { line: r, msg: readStr(X.error_len()) };
    buildLabels();
    lastKey = ''; lastHover = -2;
    return null;
  }

  // ------------------------------------------------------------ demo scenes

  function syncMeshes() {
    const n = X.scene_mesh_count();
    for (let i = 0; i < n; i++) {
      const v = X.scene_mesh_version(i);
      let m = meshes[i];
      if (m && m.version === v) continue;
      if (!m) {
        m = meshes[i] = { vao: gl.createVertexArray(), vbo: gl.createBuffer(), ibo: gl.createBuffer() };
        gl.bindVertexArray(m.vao);
        gl.bindBuffer(gl.ARRAY_BUFFER, m.vbo);
        const attr = (loc, size, off) => {
          gl.enableVertexAttribArray(loc);
          gl.vertexAttribPointer(loc, size, gl.FLOAT, false, SFPV * 4, off * 4);
        };
        attr(0, 3, 0); attr(1, 3, 3); attr(2, 3, 6); attr(3, 2, 9);
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, m.ibo);
      }
      m.version = v;
      gl.bindVertexArray(m.vao);
      const vlen = X.scene_mesh_vlen(i), ilen = X.scene_mesh_ilen(i);
      gl.bindBuffer(gl.ARRAY_BUFFER, m.vbo);
      gl.bufferData(gl.ARRAY_BUFFER, f32(X.scene_mesh_vptr(i), vlen), gl.DYNAMIC_DRAW);
      const iv = X.scene_mesh_iversion(i);
      if (iv !== m.iversion) {
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, u16(X.scene_mesh_iptr(i), ilen), gl.STATIC_DRAW);
        m.iversion = iv;
      }
      m.vcount = vlen / SFPV; m.ilen = ilen;
    }
    gl.bindVertexArray(null);
  }

  function texture2d(id) {
    if (texCache[id]) return texCache[id];
    const w = X.tex_width(id), h = X.tex_height(id);
    const bytes = u8(X.tex_build(id), w * h * 4);
    const t = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, X.tex_kind(id) ? gl.CLAMP_TO_EDGE : gl.REPEAT);
    return (texCache[id] = t);
  }

  function cube(p) {
    if (cubes[p]) return cubes[p];
    const c = { tex: gl.createTexture(), fbo: gl.createFramebuffer(), depth: gl.createRenderbuffer() };
    gl.bindTexture(gl.TEXTURE_CUBE_MAP, c.tex);
    for (let f = 0; f < 6; f++)
      gl.texImage2D(gl.TEXTURE_CUBE_MAP_POSITIVE_X + f, 0, gl.RGBA8, CUBE, CUBE, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_CUBE_MAP, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_CUBE_MAP, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_CUBE_MAP, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.bindRenderbuffer(gl.RENDERBUFFER, c.depth);
    gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, CUBE, CUBE);
    gl.bindFramebuffer(gl.FRAMEBUFFER, c.fbo);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, c.depth);
    return (cubes[p] = c);
  }

  // Draw the demo's item list from one viewpoint, leaving out the items that
  // reflect probe `skip` (they cannot see themselves).
  function drawItems(vp, eye, skip, items, n, params) {
    gl.uniformMatrix4fv(S.uVP, false, vp);
    gl.uniform3fv(S.uEye, eye);
    gl.uniform3f(S.uLight, params[7], params[8], params[9]);
    gl.uniform3f(S.uFogColor, params[0], params[1], params[2]);
    gl.uniform1f(S.uFog, params[6]);
    for (let k = 0; k < n; k++) {
      const o = k * ITEM;
      const probe = items[o + 12];
      if (skip >= 0 && probe === skip) continue;
      const m = meshes[items[o]];
      if (!m) continue;
      const alpha = items[o + 8];
      if (alpha < 1) { gl.enable(gl.BLEND); gl.depthMask(false); } else { gl.disable(gl.BLEND); gl.depthMask(true); }
      const mode = items[o + 9];
      gl.uniform1f(S.uSpec, items[o + 2]);
      gl.uniform1f(S.uShin, items[o + 3]);
      gl.uniform1f(S.uUnlit, items[o + 4]);
      gl.uniform4f(S.uTint, items[o + 5], items[o + 6], items[o + 7], alpha);
      gl.uniform1f(S.uMode, mode);
      gl.uniform1f(S.uReflect, items[o + 11]);
      gl.uniformMatrix4fv(S.uModel, false, items.subarray(o + 13, o + 29));
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, items[o + 10] >= 0 && mode !== 3 ? texture2d(items[o + 10]) : null);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_CUBE_MAP, probe >= 0 && probe !== skip ? cube(probe).tex : dummyCube);
      gl.bindVertexArray(m.vao);
      const prim = items[o + 1] ? gl.LINES : gl.TRIANGLES;
      if (m.ilen) gl.drawElements(prim, m.ilen, gl.UNSIGNED_SHORT, 0);
      else gl.drawArrays(prim, 0, m.vcount);
    }
    gl.disable(gl.BLEND); gl.depthMask(true);
    gl.bindVertexArray(null);
  }

  function drawScene() {
    syncMeshes();
    gl.useProgram(sprog);
    const n = X.scene_item_count();
    const items = f32(X.scene_items(), n * ITEM).slice();
    const params = Array.from({ length: 10 }, (_, k) => X.scene_param(k));
    // Live chrome: render the scene around each probe into its cube map.
    const probes = X.probe_count();
    for (let p = 0; p < probes; p++) {
      const c = cube(p);
      const at = [0, 1, 2].map(k => X.probe_pos(p, k));
      gl.bindFramebuffer(gl.FRAMEBUFFER, c.fbo);
      gl.viewport(0, 0, CUBE, CUBE);
      for (let f = 0; f < 6; f++) {
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_CUBE_MAP_POSITIVE_X + f, c.tex, 0);
        gl.clearColor(params[0], params[1], params[2], 1);
        gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
        const vp = f32(X.probe_vp(p, f), 16).slice();
        drawItems(vp, at, p, items, n, params);
      }
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
    gl.clearColor(params[0], params[1], params[2], 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    drawItems(f32(X.scene_vp(), 16).slice(), params.slice(3, 6), -1, items, n, params);
  }

  function drawButtons(n) {
    gl.useProgram(prog);
    gl.bindVertexArray(btnVao);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, tex);
    const bg = [0, 1, 2].map(c => X.background(c) * FACE);
    gl.clearColor(bg[0], bg[1], bg[2], 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.uniformMatrix4fv(U.uVP, false, f32(X.view_proj(), 16));
    const f = f32(X.instances(), n * STRIDE);
    for (let i = 0; i < n; i++) {
      const o = i * STRIDE;
      gl.uniformMatrix4fv(U.uModel, false, f.subarray(o, o + 16));
      gl.uniformMatrix4fv(U.uNormal, false, f.subarray(o + 16, o + 32));
      gl.uniform3fv(U.uColor, f.subarray(o + 32, o + 35));
      gl.uniform1f(U.uLayer, f[o + 35]);
      gl.drawArrays(gl.TRIANGLES, 0, nVerts);
    }
    gl.bindVertexArray(null);
  }

  // ------------------------------------------------------------ frame loop
  let w = 0, h = 0, last = performance.now();
  function resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const cw = Math.round(canvas.clientWidth * dpr), ch = Math.round(canvas.clientHeight * dpr);
    if (cw !== w || ch !== h) {
      w = canvas.width = cw; h = canvas.height = ch;
      X.resize(w, h);
    }
    gl.viewport(0, 0, w, h);
  }

  let backs = 0; // queued "go back" steps, from a breadcrumb click
  function tick(now) {
    const dt = (now - last) / 1000; last = now;
    resize();
    if (backs > 0 && X.can_back()) { backs--; X.go_back(); }
    const n = X.frame(dt);
    if (X.scene_active()) drawScene(); else drawButtons(n);
    const fade = X.fade();
    const cover = $('fade');
    if (fade > 0.001) {
      const bg = [0, 1, 2].map(c => Math.round(Math.min(1, X.background(c) * FACE) * 255));
      cover.style.background = `rgb(${bg})`;
      cover.style.opacity = fade;
      cover.hidden = false;
    } else cover.hidden = true;
    const a = X.take_action();
    if (a >= 0) run(a);
    ui();
    requestAnimationFrame(tick);
  }

  // ------------------------------------------------------------ overlays
  const texbar = $('texbar');
  function buildTexbar() {
    const groups = [['None', [-1]], ['Surface', []], ['Reflection', []], ['Mirror', []]];
    for (let i = 0; i < X.tex_count(); i++) groups[1 + X.tex_kind(i)][1].push(i);
    const row = $('texbtns');
    row.textContent = '';
    for (const [title, ids] of groups) {
      if (title !== 'None') { const s = document.createElement('span'); s.textContent = title; row.append(s); }
      for (const id of ids) {
        const b = document.createElement('button');
        b.className = 'btn';
        b.textContent = id < 0 ? 'Plain' : readStr(X.tex_name(id));
        b.dataset.tex = id;
        b.onclick = () => { X.set_texture(id); state.tex = id; syncTexbar(); canvas.focus(); };
        row.append(b);
      }
    }
  }
  function syncTexbar() {
    const t = X.texture();
    for (const b of texbar.querySelectorAll('button')) b.setAttribute('aria-pressed', String(+b.dataset.tex === t));
  }

  function ui() {
    const cur = X.current_node(), hov = X.hover_node(), demo = X.demo_node();
    const key = cur + ':' + demo;
    if (key !== lastKey) {
      lastKey = key;
      const path = [];
      for (let id = cur; id >= 0; id = X.node_parent(id)) path.unshift(id);
      if (demo >= 0) path.push(demo);
      const nav = $('crumbs');
      nav.textContent = '';
      path.forEach((id, i) => {
        if (i) { const s = document.createElement('span'); s.textContent = '›'; nav.append(s); }
        const up = path.length - 1 - i;
        const el = document.createElement(up ? 'button' : 'b');
        el.textContent = flat(label(id));
        if (up) el.onclick = () => { if (id === 0 && demo < 0) X.go_top(); else backs = up; canvas.focus(); };
        nav.append(el);
      });
      const atRoot = cur === 0 && demo < 0;
      $('back').disabled = atRoot;
      $('pop').querySelector('[data-do=back]').disabled = atRoot;
      $('pop').querySelector('[data-do=top]').disabled = atRoot;
    }
    const kind = X.demo_kind();
    if (kind !== lastDemo) {
      lastDemo = kind;
      const hint = $('hint');
      if (kind >= 0) {
        hint.textContent = HINTS[kind] + ' Esc, Back or right-click returns.';
        hint.classList.remove('gone');
        texbar.hidden = !X.demo_textured();
        if (!texbar.hidden) syncTexbar();
        canvas.style.cursor = 'grab';
        $('live').textContent = flat(label(demo));
      } else {
        hint.classList.add('gone');
        texbar.hidden = true;
        lastHover = -2;
      }
    }
    if (kind < 0 && hov !== lastHover) {
      lastHover = hov;
      canvas.style.cursor = hov >= 0 ? 'pointer' : 'default';
      if (hov >= 0) $('live').textContent = flat(label(hov));
    }
  }

  const ndc = e => {
    const r = canvas.getBoundingClientRect();
    return [((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2];
  };
  const hideHint = () => { if (X.demo_kind() < 0) $('hint').classList.add('gone'); };

  function note(title, body, buttons) {
    $('note-t').textContent = title;
    $('note-b').textContent = '';
    if (typeof body === 'string') $('note-b').textContent = body; else $('note-b').append(body);
    const row = $('note-r');
    row.textContent = '';
    for (const b of buttons) {
      const el = document.createElement(b.href ? 'a' : 'button');
      el.className = 'btn';
      el.textContent = b.text;
      if (b.href) { el.href = b.href; el.target = '_blank'; el.rel = 'noopener'; }
      el.onclick = () => { closeNote(); b.run?.(); };
      row.append(el);
    }
    $('note').hidden = false;
    row.lastElementChild.focus();
  }
  function closeNote() { $('note').hidden = true; canvas.focus(); }
  $('note').addEventListener('pointerdown', e => { if (e.target === $('note')) closeNote(); });

  function about() {
    note('About buttonfly',
      'Flying 3D button menus, after the buttonfly demo that shipped on Silicon Graphics workstations. ' +
      'An unofficial tribute, not affiliated with SGI. The emblem is modelled on SGI\'s cube logo, a trademark of its owner; the other models, textures and demos are original.\n\n' +
      'Pick a button and it flips over and flies forward until it fills the screen; its sub-buttons, or a demo, are behind it. ' +
      'Click the background, right-click or press Esc to fly back.\n\n' +
      'The menu tree, layout, picking, animation, demo physics, models and texture maps run in Rust compiled to WebAssembly; WebGL 2 draws them.',
      [{ text: 'OK' }]);
  }

  function run(id) {
    const act = action(id).trim();
    const sp = act.search(/\s/);
    const cmd = (sp < 0 ? act : act.slice(0, sp)).toLowerCase();
    const arg = sp < 0 ? '' : act.slice(sp + 1).trim();
    const title = flat(label(id));
    if (!cmd) return;
    if (cmd === 'url') {
      const ok = /^https?:\/\//i.test(arg);
      if (!ok) return note(title, `This button's url isn't a web address:\n${arg}`, [{ text: 'OK' }]);
      const p = document.createElement('div');
      p.append('Opens in a new tab:\n');
      const a = document.createElement('a');
      a.href = arg; a.target = '_blank'; a.rel = 'noopener'; a.textContent = arg;
      p.append(a);
      note(title, p, [{ text: 'Cancel' }, { text: 'Open', href: arg }]);
    } else if (cmd === 'msg') note(title, arg.replace(/\\n/g, '\n'), [{ text: 'OK' }]);
    else if (cmd === 'edit') openEditor();
    else if (cmd === 'about') about();
    else if (cmd === 'back') X.go_back();
    else if (cmd === 'top') X.go_top();
    else if (cmd === 'demo') note(title, `There's no demo called "${arg}". Try ${DEMOS.join(', ')}.`, [{ text: 'OK' }]);
    else note(title, `Unknown action "${cmd}". Use url, msg, demo, edit, about, back or top.`, [{ text: 'OK' }]);
  }

  // Popup menu
  const pop = $('pop');
  function openPop(x, y) {
    pop.hidden = false;
    const r = pop.getBoundingClientRect();
    pop.style.left = Math.max(4, Math.min(x, innerWidth - r.width - 4)) + 'px';
    pop.style.top = Math.max(4, Math.min(y, innerHeight - r.height - 4)) + 'px';
    pop.querySelector('button:not(:disabled)')?.focus();
  }
  const closePop = () => { if (!pop.hidden) { pop.hidden = true; canvas.focus(); } };
  pop.addEventListener('click', e => {
    const d = e.target.closest('[data-do]')?.dataset.do;
    if (!d) return;
    closePop();
    ({ back: () => X.go_back(), top: () => X.go_top(), edit: openEditor, about })[d]();
  });
  pop.addEventListener('keydown', e => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const items = [...pop.querySelectorAll('button:not(:disabled)')];
    const i = items.indexOf(document.activeElement);
    items[(i + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length].focus();
  });
  addEventListener('pointerdown', e => { if (!pop.hidden && !pop.contains(e.target)) closePop(); }, true);
  $('menu').onclick = e => {
    if (!pop.hidden) return closePop();
    const r = e.currentTarget.getBoundingClientRect();
    openPop(r.right - 190, r.bottom + 6);
  };
  $('back').onclick = () => { X.go_back(); canvas.focus(); };

  // Editor
  const src = $('menu-src');
  const defaultMenu = () => $('default-menu').textContent.replace(/^\n/, '');
  function openEditor() {
    src.value = state.menu ?? defaultMenu();
    $('ed-err').textContent = '';
    $('ed').hidden = false;
    src.focus();
  }
  function apply(text) {
    const err = loadMenu(text);
    if (err) {
      $('ed-err').textContent = `Line ${err.line}: ${err.msg}`;
      const lines = text.split('\n');
      const start = lines.slice(0, err.line - 1).join('\n').length + (err.line > 1 ? 1 : 0);
      src.focus(); src.setSelectionRange(start, start + (lines[err.line - 1] || '').length);
      return false;
    }
    state.menu = text === defaultMenu() ? null : text;
    try { state.menu ? localStorage.setItem(STORE, state.menu) : localStorage.removeItem(STORE); } catch {}
    $('ed-err').textContent = 'Applied.';
    return true;
  }
  $('ed-apply').onclick = () => apply(src.value);
  $('ed-reset').onclick = () => { src.value = defaultMenu(); apply(src.value); };
  $('ed-close').onclick = () => { $('ed').hidden = true; canvas.focus(); };
  $('ed-file').onchange = async e => {
    const f = e.target.files[0];
    if (!f) return;
    src.value = await f.text();
    e.target.value = '';
    apply(src.value);
  };
  src.addEventListener('keydown', e => {
    if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') { e.preventDefault(); apply(src.value); }
    if (e.key === 'Tab') { e.preventDefault(); src.setRangeText('  ', src.selectionStart, src.selectionEnd, 'end'); }
  });

  // ------------------------------------------------------------ input
  canvas.addEventListener('pointermove', e => X.pointer_move(...ndc(e)));
  canvas.addEventListener('pointerleave', () => X.pointer_leave());
  canvas.addEventListener('pointerdown', e => {
    if (e.button !== 0) return;
    canvas.focus();
    try { canvas.setPointerCapture(e.pointerId); } catch {}
    if (X.scene_active()) canvas.style.cursor = 'grabbing';
    X.pointer_down(...ndc(e));
    hideHint();
  });
  const release = () => { X.pointer_up(); if (X.scene_active()) canvas.style.cursor = 'grab'; };
  canvas.addEventListener('pointerup', release);
  canvas.addEventListener('pointercancel', release);
  canvas.addEventListener('contextmenu', e => { e.preventDefault(); openPop(e.clientX, e.clientY); });

  const KEYS = { ArrowLeft: 0, ArrowRight: 1, ArrowUp: 2, ArrowDown: 3, Enter: 4, ' ': 4, Escape: 5, Backspace: 5, Home: 6 };
  addEventListener('keydown', e => {
    if (!$('note').hidden) { if (e.key === 'Escape') closeNote(); return; }
    if (!pop.hidden) { if (e.key === 'Escape') closePop(); return; }
    if (!$('ed').hidden) { if (e.key === 'Escape') $('ed-close').click(); return; }
    if (e.key === 'Escape' && X.scene_active()) { e.preventDefault(); X.key(5); return; }
    if (e.target.closest?.('button,a,input,textarea')) return;
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if ((e.key === 't' || e.key === 'T') && X.demo_textured()) {
      const ids = [...texbar.querySelectorAll('button')].map(b => +b.dataset.tex); // bar order
      const next = ids[(ids.indexOf(X.texture()) + (e.shiftKey ? ids.length - 1 : 1)) % ids.length];
      X.set_texture(next); state.tex = next; syncTexbar();
      return;
    }
    if (e.key in KEYS) {
      e.preventDefault();
      X.key(KEYS[e.key]);
      if (KEYS[e.key] === 4) hideHint();
    }
  });

  // ------------------------------------------------------------ boot
  async function start(saved) {
    gl = canvas.getContext('webgl2', { antialias: true, alpha: false });
    if (!gl || typeof WebAssembly !== 'object') { $('nogl').hidden = false; return; }
    const bytes = await (await fetch('buttonfly.wasm')).arrayBuffer();
    X = (await WebAssembly.instantiate(bytes, {})).instance.exports;
    compile();
    const reduce = matchMedia('(prefers-reduced-motion: reduce)');
    const speed = () => X.set_speed(reduce.matches ? 3 : 1);
    speed(); reduce.addEventListener?.('change', speed);
    let text = saved?.menu ?? null;
    if (text == null) try { text = localStorage.getItem(STORE); } catch {}
    if (text != null && !loadMenu(text)) state.menu = text;
    else loadMenu(defaultMenu());
    buildTexbar();
    window.claude?.hot?.snapshot?.(() => ({ menu: state.menu }));
    canvas.focus();
    setTimeout(hideHint, 9000);
    requestAnimationFrame(t => { last = t; tick(t); });
  }
  const hot = window.claude?.hot;
  const boot = d => start(d).catch(err => { console.error(err); $('nogl').hidden = false; $('nogl').firstElementChild.textContent = 'buttonfly failed to start: ' + err.message; });
  hot?.ready ? hot.ready(boot) : boot(hot?.data ?? {});
}
