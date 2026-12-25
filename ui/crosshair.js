"use strict";
/* 크로스헤어 만들기. 결과는 정사각형 그림이고, 한 칸이 게임 화면의 한 픽셀이 된다. */
const SIZES = [32, 64, 128];
const sideOf = (rgba) => Math.sqrt(atob(rgba).length / 4) || 64;
const SHAPE = { dot: true, cross: true, circle: false, length: 8, gap: 4, thickness: 2, radius: 12, dotSize: 2, outline: 1, rotate: 0, color: "#4dff88", outlineColor: "#000000" };
const PRESETS = { "점": { cross: false, circle: false, dot: true, dotSize: 4 }, "십자": { cross: true, circle: false, dot: false }, "원": { cross: false, circle: true, dot: false }, "십자+점": { cross: true, circle: false, dot: true } };
/* 프리셋 그림. #은 고른 색, 나머지 글자는 정해진 색, 점은 빈칸. 검은 외곽선은 자동으로 두른다. */
const ART_COLORS = { b: "#e0b073", g: "#5fc46a", r: "#e8476f", y: "#ffc64a", o: "#7fae3a", w: "#ffffff", k: "#101010" };
const ART = {
  "크리퍼": { color: "#5fc46a", size: 3, art: "########|#kk##kk#|#kk##kk#|###kk###|##kkkk##|##kkkk##|##k##k##|########" },
  "하트": { color: "#ff4d6d", art: "..##....##..|.####..####.|############|############|############|.##########.|..########..|...######...|....####....|.....##....." },
  "빈 하트": { color: "#ff4d6d", art: "..##....##..|.#..#..#..#.|#....##....#|#..........#|#..........#|.#........#.|..#......#..|...#....#...|....#..#....|.....##....." },
  "별": { color: "#ffd84d", art: ".....##.....|.....##.....|....####....|############|.##########.|..########..|..########..|.####..####.|.##......##." },
  "웃는 얼굴": { color: "#ffe14d", art: "..########..|.##########.|###kk##kk###|###kk##kk###|############|##k######k##|###k####k###|####kkkk####|.##########.|..########.." },
  "해골": { color: "#f2f2f2", art: "..########..|.##########.|##kk####kk##|##kk####kk##|#####kk#####|.##########.|..########..|..##.##.##..|..##.##.##.." },
  "샌드비치": { color: "#e0b073", art: ".....rr.....|.....ww.....|...bbbbbb...|.bbbbbbbbbb.|bbbbbbbbbbbb|gggggggggggg|rrrrrrrrrrrr|yy.yyyy.yyyy|bbbbbbbbbbbb|.bbbbbbbbbb." },
  "다이아": { color: "#5ce1ff", art: "....##....|...#..#...|..#....#..|.#......#.|#........#|#........#|.#......#.|..#....#..|...#..#...|....##...." },
  "X": { color: "#4dff88", art: "##......##|###....###|.###..###.|..#....#..|..........|..........|..#....#..|.###..###.|###....###|##......##" },
  "T자": { color: "#4dff88", art: "..............|..............|..............|..............|..............|......##......|#####.##.#####|#####.##.#####|......##......|..............|......##......|......##......|......##......|......##......" },
  "괄호": { color: "#4dff88", art: "###....###|#........#|#........#|..........|....##....|....##....|..........|#........#|#........#|###....###" },
  "꺾쇠": { color: "#ff9a3d", art: "............|............|............|............|............|.....##.....|....####....|...##..##...|..##....##..|.##......##.|##........##" },
  "네 점": { color: "#ff5f8f", art: "....##....|....##....|..........|..........|##......##|##......##|..........|..........|....##....|....##...." },
};
const KEYS = [...Array.from({ length: 12 }, (_, i) => `F${i + 1}`), ..."ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789", "MOUSE4", "MOUSE5", "INS", "DEL", "HOME", "END", "PGUP", "PGDN", "CAPSLOCK"];
const WEAPONS = {
  "스카웃": { scattergun: "스캐터건", handgun_scout_primary: "숏스탑", soda_popper: "탄산 음료건", pep_brawler_blaster: "베이비 페이스", pistol_scout: "권총", handgun_scout_secondary: "윙어·예쁜 권총", cleaver: "날아다니는 단두대", bat: "방망이" },
  "솔저": { rocketlauncher: "로켓 발사기", rocketlauncher_directhit: "직격포", rocketlauncher_airstrike: "공중 폭격", particle_cannon: "소 도축기 5000", shotgun_soldier: "산탄총", raygun: "정의의 들소", shovel: "야전삽" },
  "파이로": { flamethrower: "화염방사기", rocketlauncher_fireball: "용의 격노", shotgun_pyro: "산탄총", flaregun: "조명탄 발사기", flaregun_revenge: "인간융해기", fireaxe: "소방 도끼" },
  "데모맨": { grenadelauncher: "유탄 발사기", cannon: "통제 불능 대포", pipebomblauncher: "점착 폭탄", bottle: "병", sword: "아이랜더" },
  "헤비": { minigun: "미니건", shotgun_hwg: "산탄총", fists: "주먹" },
  "엔지니어": { shotgun_primary: "산탄총", sentry_revenge: "개척자의 정의", shotgun_building_rescue: "구조대원", drg_pomson: "폼슨 6000", pistol: "권총", wrench: "렌치" },
  "메딕": { syringegun_medic: "주사기 총", crossbow: "십자군의 쇠뇌", medigun: "메디 건", bonesaw: "뼈톱" },
  "스나이퍼": { sniperrifle: "저격소총", sniperrifle_decap: "저격소총 (바자)", sniperrifle_classic: "클래식", compound_bow: "헌츠맨", smg: "기관단총", charged_smg: "청소부의 카빈", club: "쿠크리" },
  "스파이": { revolver: "리볼버", knife: "칼" },
};

const Crosshairs = {
  zoom: 1, vx: 0, vy: 0,
  /** 크기를 바꾼 그림 → 원본과 단계 */
  bases: new Map(),
  store: null, saved: "", cur: null, undo: [], tool: "pen", ink: "#4dff88", brush: 1, mx: true, my: true, light: false, found: null,
  px: document.createElement("canvas"),

  async load() {
    if (this.store || !S.settings.tf2_path) return;
    try { this.store = await invoke("crosshairs"); } catch { this.store = { list: [], enabled: false, default: null, weapons: {} }; }
    this.store.keys ??= { apply: "F8", next: "F9" };
    this.taken = await invoke("keys_taken").catch(() => ({})) ?? {};
    this.saved = JSON.stringify(this.store);
  },
  url(c) {
    const k = document.createElement("canvas"), N = (k.width = k.height = sideOf(c.rgba));
    k.getContext("2d").putImageData(new ImageData(Uint8ClampedArray.from(atob(c.rgba), (x) => x.charCodeAt(0)), N, N), 0, 0);
    return k.toDataURL();
  },
  current() { const c = this.store?.enabled && this.store.list.find((c) => c.id === this.store.default); return c ? { url: this.url(c), side: sideOf(c.rgba) } : null; },
  get n() { return this.px.width; },
  async open() {
    if (!S.settings.tf2_path) return void $("#cross-view").replaceChildren(el("p", { className: "empty", textContent: "설정에서 Team Fortress 2 폴더를 먼저 정해주세요." }));
    await this.load();
    if (!this.cur) this.store.list[0] ? this.pick(this.store.list[0]) : this.create();
    this.render();
  },
  spec() { return JSON.parse(this.cur.spec); },
  pick(c) { this.cur = c; this.undo = []; this.bases.clear(); this.look(1); this.paintFrom(c.rgba); },
  paintFrom(b64) { const N = sideOf(b64); this.px.width = this.px.height = N; this.px.getContext("2d").putImageData(new ImageData(Uint8ClampedArray.from(atob(b64), (x) => x.charCodeAt(0)), N, N), 0, 0); },
  create(name = "새 크로스헤어", side = 64) {
    const c = { id: Date.now().toString(36) + Math.random().toString(36).slice(2, 6), name, spec: JSON.stringify({ mode: "shape", ...SHAPE }), rgba: "" };
    this.store.list.push(c); this.cur = c; this.undo = []; this.look(1);
    this.px.width = this.px.height = side;
    this.drawShape();
    this.store.default ??= c.id;
  },
  commit() {
    const N = this.n, d = this.px.getContext("2d").getImageData(0, 0, N, N).data;
    let s = ""; for (const v of d) s += String.fromCharCode(v);
    this.cur.rgba = btoa(s);
  },
  mark() { this.undo.push(JSON.stringify([this.cur.spec, this.cur.rgba])); if (this.undo.length > 60) this.undo.shift(); },
  back() { const u = this.undo.pop(); if (u) { [this.cur.spec, this.cur.rgba] = JSON.parse(u); this.paintFrom(this.cur.rgba); this.render(); } },

  drawShape() {
    const s = this.spec(), c = this.px, N = c.width; c.width = N;
    const g = c.getContext("2d");
    g.translate(N / 2, N / 2); g.rotate((s.rotate * Math.PI) / 180);
    const layer = (color, o) => {
      g.fillStyle = g.strokeStyle = color;
      if (s.circle) { g.lineWidth = s.thickness + o * 2; g.beginPath(); g.arc(0, 0, s.radius, 0, 7); g.stroke(); }
      const t = s.thickness, lo = Math.floor(t / 2);
      if (s.cross) for (let i = 0; i < 4; i++) {
        // 두께가 홀수여도 네 팔이 어긋나지 않게 방향마다 직접 그린다
        const a = s.gap, L = s.length;
        const r = [[a, -lo, L, t], [-a - L, -lo, L, t], [-lo, a, t, L], [-lo, -a - L, t, L]][i];
        g.fillRect(r[0] - o, r[1] - o, r[2] + o * 2, r[3] + o * 2);
      }
      if (s.dot) { const d = s.dotSize, h = Math.floor(d / 2); if (d > 4) { g.beginPath(); g.arc(0, 0, d / 2 + o, 0, 7); g.fill(); } else g.fillRect(-h - o, -h - o, d + o * 2, d + o * 2); }
    };
    if (s.outline) layer(s.outlineColor, s.outline);
    layer(s.color, 0);
    g.setTransform(1, 0, 0, 1, 0, 0);
    this.commit();
  },
  setMode(mode) { this.mark(); this.cur.spec = JSON.stringify({ ...SHAPE, ...this.spec(), mode }); if (mode === "shape") this.drawShape(); this.render(); },

  /** 보기만 확대한다. (cx, cy)는 화면에서 그대로 있을 자리(0~1). */
  look(zoom, cx = 0.5, cy = 0.5) {
    const N = this.n, x = this.vx + (cx * N) / this.zoom, y = this.vy + (cy * N) / this.zoom;
    this.zoom = Math.max(1, Math.min(8, zoom));
    this.vx = x - (cx * N) / this.zoom; this.vy = y - (cy * N) / this.zoom;
    this.clamp();
  },
  clamp() { const max = this.n - this.n / this.zoom; this.vx = Math.max(0, Math.min(max, this.vx)); this.vy = Math.max(0, Math.min(max, this.vy)); },
  board() {
    const c = $("#xcanvas"); if (!c) return;
    const N = this.n, P = 1024, k = (P * this.zoom) / N; c.width = c.height = P;
    const X = (i) => Math.round((i - this.vx) * k), Y = (i) => Math.round((i - this.vy) * k);
    const g = c.getContext("2d"); g.imageSmoothingEnabled = false;
    g.fillStyle = this.light ? "#a9b4bd" : "#23282f"; g.fillRect(0, 0, P, P);
    g.drawImage(this.px, X(0), Y(0), N * k, N * k);
    if (this.spec().mode === "pixels") {
      g.fillStyle = this.light ? "#0000002a" : "#ffffff1c";
      if (k >= 12) for (let i = 1; i < N; i++) { g.fillRect(X(i), 0, 1, P); g.fillRect(0, Y(i), P, 1); }
      g.fillStyle = "#ff5f8faa"; g.fillRect(X(N / 2) - 1, 0, 2, P); g.fillRect(0, Y(N / 2) - 1, P, 2);
    }
    const o = $("#zoom-now"); if (o) o.textContent = `${Math.round(this.zoom * 100)}%`;
  },
  wheel(ev) {
    ev.preventDefault();
    const r = ev.currentTarget.getBoundingClientRect();
    this.look(this.zoom * (ev.deltaY < 0 ? 1.25 : 0.8), (ev.clientX - r.left) / r.width, (ev.clientY - r.top) / r.height);
    this.board();
  },
  /** 오른쪽이나 가운데 버튼으로 끌면 확대한 화면을 옮긴다. */
  pan(ev) {
    ev.preventDefault();
    const w = $("#xcanvas").getBoundingClientRect().width, from = [ev.clientX, ev.clientY, this.vx, this.vy], u = this.n / this.zoom / w;
    const move = (e) => { this.vx = from[2] - (e.clientX - from[0]) * u; this.vy = from[3] - (e.clientY - from[1]) * u; this.clamp(); this.board(); };
    const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); };
    addEventListener("pointermove", move); addEventListener("pointerup", up);
  },
  stroke(ev) {
    if (ev.button) return this.pan(ev);
    if (this.spec().mode !== "pixels") return;
    ev.preventDefault(); this.mark();
    const c = $("#xcanvas"), g = this.px.getContext("2d"), N = this.n;
    const dab = (ev) => {
      const r = c.getBoundingClientRect(), o = Math.floor((this.brush - 1) / 2), u = N / this.zoom;
      const x = Math.floor(this.vx + ((ev.clientX - r.left) / r.width) * u) - o, y = Math.floor(this.vy + ((ev.clientY - r.top) / r.height) * u) - o, b = this.brush;
      const xs = this.mx ? [x, N - x - b] : [x], ys = this.my ? [y, N - y - b] : [y];
      g.fillStyle = this.ink;
      for (const X of xs) for (const Y of ys) this.tool === "pen" ? g.fillRect(X, Y, b, b) : g.clearRect(X, Y, b, b);
    };
    let last = ev;
    const move = (ev) => {
      const n = Math.max(1, Math.ceil(Math.hypot(ev.clientX - last.clientX, ev.clientY - last.clientY) / 2));
      for (let i = 1; i <= n; i++) dab({ clientX: last.clientX + ((ev.clientX - last.clientX) * i) / n, clientY: last.clientY + ((ev.clientY - last.clientY) * i) / n });
      last = ev; this.board();
    };
    const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); this.commit(); this.render(); };
    dab(ev); this.board();
    addEventListener("pointermove", move); addEventListener("pointerup", up);
  },
  /** 캔버스 칸 수를 바꾼다. 그림은 가운데에 그대로 두고, 넘치는 부분은 잘린다. */
  setSide(n) {
    if (n === this.n) return;
    this.mark();
    const old = document.createElement("canvas"), N = this.n; old.width = old.height = N; old.getContext("2d").drawImage(this.px, 0, 0);
    this.px.width = this.px.height = n;
    this.zoom = 1; this.vx = this.vy = 0;
    if (this.spec().mode === "shape") this.drawShape();
    else { this.px.getContext("2d").drawImage(old, (n - N) / 2, (n - N) / 2); this.commit(); }
    this.render();
  },
  /** 프리셋 한 칸을 k픽셀로 그리고 외곽선을 두른다. */
  drawArt({ art, color }, canvas, k) {
    const rows = art.split("|"), g = canvas.getContext("2d"), N = canvas.width;
    const x0 = Math.round((N - rows[0].length * k) / 2), y0 = Math.round((N - rows.length * k) / 2);
    const each = (f) => rows.forEach((r, y) => [...r].forEach((c, x) => { if (c !== ".") f(c, x0 + x * k, y0 + y * k); }));
    g.fillStyle = "#000"; each((_, x, y) => g.fillRect(x - 1, y - 1, k + 2, k + 2));
    each((c, x, y) => { g.fillStyle = ART_COLORS[c] ?? color; g.fillRect(x, y, k, k); });
  },
  presets() {
    const d = $("#dialog"), list = d.querySelector(".choices");
    const done = ask({ title: "프리셋에서 시작하기", text: "고르면 새 크로스헤어로 추가됩니다. 색과 모양은 마음대로 고칠 수 있습니다.", cancel: "닫기" });
    list.classList.add("grid");
    list.append(...Object.entries(ART).map(([name, a]) => {
      const c = el("canvas", { width: 32, height: 32 }); this.drawArt(a, c, a.size ?? 2);
      return el("button", { className: "preset", onclick: () => {
        d.close();
        this.create(name); this.px.getContext("2d").clearRect(0, 0, this.n, this.n);
        this.drawArt(a, this.px, a.size ?? 2); this.ink = a.color;
        this.cur.spec = JSON.stringify({ ...SHAPE, mode: "pixels" });
        this.commit(); this.render();
      } }, c, name);
    }));
    return done.finally(() => list.classList.remove("grid"));
  },
  copy() {
    const c = { ...this.cur, id: Date.now().toString(36) + Math.random().toString(36).slice(2, 6), name: `${this.cur.name} 복사본`.slice(0, 40) };
    this.store.list.push(c); this.pick(c); this.render();
  },
  /** 그림을 캔버스에 맞춰 넣고 그리기로 바꾼다. */
  async bring(url, name) {
    const img = new Image();
    try { img.src = url; await img.decode(); } catch { return void ask({ title: "이미지를 읽지 못했습니다", text: "PNG 파일인지 확인해 주세요.", ok: "확인", cancel: null }); }
    // 큰 그림은 큰 캔버스에 넣어 세밀함을 살린다
    this.create(name, SIZES.find((n) => n >= Math.max(img.width, img.height)) ?? 64);
    const N = this.n, g = this.px.getContext("2d"), k = Math.min(1, N / Math.max(img.width, img.height));
    g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, N, N);
    g.drawImage(img, (N - img.width * k) / 2, (N - img.height * k) / 2, img.width * k, img.height * k);
    this.cur.spec = JSON.stringify({ ...SHAPE, mode: "pixels" });
    this.commit(); this.render();
  },
  /** 한 단계 키우거나 줄인다. 반복해도 흐려지지 않게 늘 처음 그림에서 계산하고,
      잘려 나간 부분도 다시 줄이면 돌아온다. 다른 편집을 하면 그때가 새 원본이다. */
  resize(step) {
    const N = this.n, was = this.bases.get(this.cur.rgba) ?? { rgba: this.cur.rgba, step: 0 }, to = Math.max(-15, Math.min(15, was.step + step));
    if (to === was.step) return;
    this.mark();
    const src = Uint8ClampedArray.from(atob(was.rgba), (c) => c.charCodeAt(0)), k = 1.1 ** to, g = this.px.getContext("2d");
    if (to === 0) g.putImageData(new ImageData(src, N, N), 0, 0);
    else if (src.some((v, i) => i % 4 === 3 && v > 0 && v < 255)) {
      // 가장자리가 부드러운 그림은 부드럽게
      const old = document.createElement("canvas"); old.width = old.height = N; old.getContext("2d").putImageData(new ImageData(src, N, N), 0, 0);
      g.clearRect(0, 0, N, N); g.drawImage(old, (N - N * k) / 2, (N - N * k) / 2, N * k, N * k);
    } else {
      // 픽셀 그림은 칸 그대로 또렷하게
      const out = new ImageData(N, N), at = (i) => Math.floor(N / 2 + (i + 0.5 - N / 2) / k);
      for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
        const X = at(x), Y = at(y);
        if (X >= 0 && Y >= 0 && X < N && Y < N) for (let c = 0; c < 4; c++) out.data[(y * N + x) * 4 + c] = src[(Y * N + X) * 4 + c];
      }
      g.putImageData(out, 0, 0);
    }
    this.commit();
    this.bases.set(this.cur.rgba, { rgba: was.rgba, step: to });
    this.render();
  },
/** 검은 외곽선은 남기고 나머지만 물들인다. 전부 검으면 전부 물들인다. */
  tint() {
    this.mark();
    const N = this.n, g = this.px.getContext("2d"), im = g.getImageData(0, 0, N, N), d = im.data, c = unhex(this.ink);
    const dark = (i) => Math.max(d[i], d[i + 1], d[i + 2]) < 40;
    let any = false;
    for (let i = 0; i < d.length; i += 4) any ||= d[i + 3] > 0 && !dark(i);
    for (let i = 0; i < d.length; i += 4) if (d[i + 3] && !(any && dark(i))) [d[i], d[i + 1], d[i + 2]] = c;
    g.putImageData(im, 0, 0); this.commit(); this.render();
  },

  render() {
    if (Editor.mode !== "cross" || !this.cur) return;
    const st = this.store, s = this.spec(), dirty = JSON.stringify(st) !== this.saved;
    $("#undo").disabled = !this.undo.length; $("#edit-save").disabled = S.busy || !dirty; $("#edit-save").textContent = dirty ? "저장" : "저장됨";
    const btn = (textContent, onclick, on) => { const b = el("button", { className: "quiet", textContent, onclick }); if (on != null) b.setAttribute("aria-pressed", !!on); return b; };
    const scroll = document.querySelector(".side")?.scrollTop ?? 0, open = document.querySelector("#per-weapon")?.open;

    const mine = el("div", { className: "mine" }, el("b", { textContent: "내 크로스헤어" }),
      ...st.list.map((c) => { const b = el("button", { className: "xh", onclick: () => { this.pick(c); this.render(); } }, el("img", { src: this.url(c), alt: "" }), el("span", {}, c.name, c.id === st.default ? el("small", { textContent: "기본" }) : null)); b.setAttribute("aria-pressed", c === this.cur); return b; }),
      el("button", { className: "quiet wide", textContent: "+ 새로 만들기", onclick: () => { this.create(); this.render(); } }),
      el("button", { className: "quiet wide", style: "margin-top:6px", textContent: "프리셋", onclick: () => this.presets() }));

    const canvas = el("canvas", { id: "xcanvas", onpointerdown: (e) => this.stroke(e), oncontextmenu: (e) => e.preventDefault() });
    canvas.addEventListener("wheel", (e) => this.wheel(e), { passive: false });
    const zoomBy = (k) => () => { this.look(this.zoom * k); this.board(); };
    const view = el("div", { className: "tools2" }, el("span", { className: "dim small", textContent: "캔버스" }), ...SIZES.map((n) => btn(`${n}`, () => this.setSide(n), this.n === n)),
      btn("−", zoomBy(0.8)), el("output", { id: "zoom-now", className: "zoom" }), btn("+", zoomBy(1.25)), btn("전체 보기", () => { this.look(1); this.board(); }));
    view.children[4].setAttribute("aria-label", "축소"); view.children[6].setAttribute("aria-label", "확대");
    const board = el("div", { className: "board" },
      el("div", { className: "tools2" }, btn("슬라이더", () => this.setMode("shape"), s.mode === "shape"), btn("직접 그리기", () => this.setMode("pixels"), s.mode === "pixels"), btn("불러오기", () => this.finder()), btn("배경 바꾸기", () => { this.light = !this.light; this.board(); })),
      canvas, view,
      s.mode === "pixels" ? el("div", { className: "tools2" }, btn("펜", () => { this.tool = "pen"; this.render(); }, this.tool === "pen"), btn("지우개", () => { this.tool = "eraser"; this.render(); }, this.tool === "eraser"),
        btn("좌우 대칭", () => { this.mx = !this.mx; this.render(); }, this.mx), btn("상하 대칭", () => { this.my = !this.my; this.render(); }, this.my)) : null);

    const slider = (label, k, min, max) => { const o = el("output", { textContent: s[k] }), i = el("input", { type: "range", min, max, value: s[k], onpointerdown: () => this.mark(), oninput: (e) => { o.textContent = e.target.value; this.cur.spec = JSON.stringify({ ...this.spec(), [k]: Number(e.target.value) }); this.drawShape(); this.board(); this.touch(); } }); i.setAttribute("aria-label", label); return el("div", { className: "field" }, el("label", {}, label, o), i); };
    const col = (label, value, set) => el("label", {}, el("input", { type: "color", value, onclick: () => this.mark(), oninput: (e) => set(e.target.value) }), label);
    const setS = (k) => (v) => { this.cur.spec = JSON.stringify({ ...this.spec(), [k]: v }); this.drawShape(); this.board(); this.touch(); };
    const form = s.mode === "shape" ? [
      el("div", { className: "tools2", style: "justify-content:flex-start;margin-top:14px" }, ...Object.entries(PRESETS).map(([n, p]) => btn(n, () => { this.mark(); this.cur.spec = JSON.stringify({ ...this.spec(), ...p }); this.drawShape(); this.render(); }, s.cross === p.cross && s.circle === p.circle && s.dot === p.dot))),
      ...(s.cross ? [slider("길이", "length", 1, this.n * 0.45 | 0), slider("가운데 간격", "gap", 0, this.n * 0.3 | 0)] : []),
      ...(s.circle ? [slider("원 크기", "radius", 2, this.n * 0.45 | 0)] : []),
      ...(s.cross || s.circle ? [slider("두께", "thickness", 1, 10)] : []),
      ...(s.dot ? [slider("점 크기", "dotSize", 1, 20)] : []),
      slider("외곽선", "outline", 0, 4), ...(s.cross ? [slider("회전", "rotate", 0, 90)] : []),
      el("div", { className: "field colors" }, col("색", s.color, setS("color")), col("외곽선 색", s.outlineColor, setS("outlineColor"))),
    ] : [
      el("div", { className: "field colors" }, col("펜 색", this.ink, (v) => { this.ink = v; })),
      (() => { const o = el("output", { textContent: this.brush }); return el("div", { className: "field" }, el("label", {}, "펜 굵기", o), el("input", { type: "range", min: 1, max: 8, value: this.brush, oninput: (e) => { this.brush = Number(e.target.value); o.textContent = this.brush; } })); })(),
      el("div", { className: "tools2", style: "justify-content:flex-start;margin-top:14px" }, btn("작게", () => this.resize(-1)), btn("크게", () => this.resize(1)), btn("펜 색으로 물들이기", () => this.tint())),
    ];
    const name = el("input", { type: "text", value: this.cur.name, maxLength: 40, oninput: (e) => { this.cur.name = e.target.value || "이름 없음"; this.touch(); } });
    name.setAttribute("aria-label", "이름");
    const on = el("button", { className: "switch", onclick: () => { st.enabled = !st.enabled; this.render(); } });
    on.setAttribute("role", "switch"); on.setAttribute("aria-checked", st.enabled); on.setAttribute("aria-label", "게임에 적용");
    const options = (value, empty, set) => { const x = el("select", { onchange: (e) => { set(e.target.value || null); this.render(); } }, el("option", { value: "", textContent: empty }), ...st.list.map((c) => el("option", { value: c.id, textContent: c.name }))); x.value = value ?? ""; return x; };
    const main = options(st.default, "바꾸지 않음", (v) => { st.default = v; });
    main.setAttribute("aria-label", "모든 무기 크로스헤어");
    const per = el("details", { id: "per-weapon", open: !!open, className: "field" }, el("summary", { textContent: `무기별로 다르게 (${Object.keys(st.weapons).length})` }),
      ...Object.entries(WEAPONS).flatMap(([cls, ws]) => [el("h3", { textContent: cls }), ...Object.entries(ws).map(([w, label]) => {
        const id = `tf_weapon_${w}`, x = options(st.weapons[id], "모든 무기와 같게", (v) => { if (v) st.weapons[id] = v; else delete st.weapons[id]; });
        x.setAttribute("aria-label", `${cls} ${label}`);
        return el("div", { className: "field", style: "margin-top:8px" }, el("span", { textContent: label }), x);
      })]));
    const key = (k, label) => {
      const x = el("select", { onchange: (e) => { st.keys[k] = e.target.value; this.render(); } }, el("option", { value: "", textContent: "쓰지 않음" }), ...KEYS.map((v) => el("option", { value: v, textContent: v + (this.taken[v] ? " (사용 중)" : "") })));
      x.value = st.keys[k]; x.setAttribute("aria-label", label);
      const used = st.keys[k] && this.taken[st.keys[k]];
      return el("div", { className: "field" }, el("span", { textContent: label }), x,
        used ? el("p", { className: "notice small", style: "margin:6px 0 0", textContent: `TF2에서 이 키는 "${used}"에 쓰이고 있습니다. 그대로 저장하면 그 기능 대신 쓰입니다.` }) : null);
    };
    const side = el("div", { className: "side" }, name, ...form,
      el("p", { className: "dim small", style: "margin-top:16px", textContent: "한 칸이 게임 화면의 한 픽셀입니다. 휠로 확대하고, 오른쪽 버튼으로 끌어 옮깁니다. 확대해도 게임에서의 크기는 그대로입니다." }),
      el("button", { className: "quiet wide", textContent: "복제하기", onclick: () => this.copy() }),
      el("button", { className: "quiet wide", textContent: "이 크로스헤어 삭제", onclick: async () => {
        if (!(await ask({ title: `${this.cur.name}을(를) 삭제할까요?`, text: "저장을 누르면 완전히 지워집니다.", ok: "삭제" }))) return;
        const id = this.cur.id; st.list = st.list.filter((c) => c.id !== id);
        for (const k of Object.keys(st.weapons)) if (st.weapons[k] === id) delete st.weapons[k];
        if (st.default === id) st.default = st.list[0]?.id ?? null;
        this.cur = null; this.open();
      } }),
      el("h2", { textContent: "게임에 적용", style: "margin-top:26px" }),
      el("div", { className: "line", style: "margin-top:8px" }, el("b", { textContent: "내 크로스헤어 쓰기" }), on),
      el("div", { className: "field" }, el("span", { textContent: "모든 무기" }), main), per,
      el("h2", { textContent: "게임 중에 바꾸기", style: "margin-top:26px" }),
      el("p", { className: "dim small", textContent: "게임 중에 저장하고 단축키를 누르면 바로 바뀝니다. 앰배서더처럼 쏠 때 커지는 효과도 그대로입니다. 무기별로 따로 정한 크로스헤어는 바뀌지 않습니다." }),
      key("apply", "방금 저장한 걸로 바꾸기"), key("next", "다음 크로스헤어로 넘기기"),
      el("p", { className: "dim small", style: "margin-top:14px", textContent: "SANDVICH의 플레이 버튼으로 켜야 색과 크기가 맞습니다. 허드에 들어 있던 크로스헤어는 겹치지 않게 끕니다." }));
    $("#cross-view").replaceChildren(mine, board, side);
    side.scrollTop = scroll;
    this.board();
  },
  /** 슬라이더를 끄는 동안 다시 그리면 손에서 놓치므로 버튼만 갱신한다. */
  touch() { $("#edit-save").disabled = S.busy || JSON.stringify(this.store) === this.saved; $("#edit-save").textContent = "저장"; $("#undo").disabled = !this.undo.length; const i = document.querySelector('.xh[aria-pressed="true"] img'); if (i) i.src = this.url(this.cur); },

  async finder() {
    const d = $("#dialog"), list = d.querySelector(".choices");
    const done = ask({ title: "크로스헤어 불러오기", text: "TF2 폴더에서 찾는 중…", cancel: "닫기" });
    const file = el("input", { type: "file", accept: "image/png", hidden: true, onchange: () => { const f = file.files[0]; if (!f) return; const r = new FileReader(); r.onload = () => { d.close(); this.bring(r.result, f.name.replace(/\.png$/i, "")); }; r.readAsDataURL(f); } });
    list.append(el("button", { textContent: "PNG 파일 선택…", onclick: () => file.click() }), file);
    const found = (await run(() => invoke("crosshairs_find"))) ?? [];
    if (!d.open) return done;
    d.querySelector("p").textContent = found.length ? "tf/cfg 설정과 tf/custom에서 찾은 크로스헤어입니다. 고르면 바로 고칠 수 있습니다." : "tf/cfg와 tf/custom에서 찾은 크로스헤어가 없습니다. PNG 파일은 불러올 수 있습니다.";
    list.append(...found.map((f) => el("button", { className: "xh", onclick: () => { d.close(); this.bring(f.image, f.name); } }, el("img", { src: f.image, alt: "" }), el("span", {}, f.name, el("small", { textContent: f.source })))));
    return done;
  },
  async save() {
    if (S.busy || (!S.settings.folder_permission && !(await askPermission()))) return;
    S.busy = true; this.render();
    const r = await run(() => invoke("crosshairs_save", { store: this.store, focus: this.cur?.id ?? null }));
    S.busy = false;
    if (r) { this.saved = JSON.stringify(this.store); await savedNotice(r, r.live && `저장했습니다. 게임에서 ${this.store.keys.apply} 키를 누르면 바뀝니다`); }
    this.render();
  },
};
document.addEventListener("keydown", (e) => {
  if ($("#edit").hidden || Editor.mode !== "cross" || !(e.ctrlKey || e.metaKey) || e.code !== "KeyZ" || e.target.type === "text") return;
  e.preventDefault(); Crosshairs.back();
});
