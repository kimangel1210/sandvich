"use strict";
const { invoke } = window.__TAURI__.core;
const $ = (s) => document.querySelector(s);
const el = (tag, props = {}, ...kids) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids.filter((k) => k != null));
  return e;
};

const S = { settings: {}, huds: [], items: [], selected: null, details: new Map(), busy: false, progress: null, flash: null, warnings: [] };

const size = (b) => (b >= 1048576 ? `${(b / 1048576).toFixed(1)}MB` : `${Math.max(1, Math.round(b / 1024))}KB`);
const installed = (id) =>
  S.items.filter((i) => i.is_hud && i.marker?.hud_id === id)
    .sort((a, b) => b.enabled - a.enabled || b.marker.installed_at - a.marker.installed_at)[0];
const activeHud = () => S.items.find((i) => i.is_hud && i.enabled);
const hudName = (i) => i.marker?.hud_name ?? i.name;
/** 사이트의 최신 파일과 같은 버전의 설치본 */
const newest = (id) => {
  const d = S.details.get(id)?.download;
  return d && S.items.find((i) => i.marker?.hud_id === id && i.marker.download_id === d.id);
};
const hasUpdate = (id) => !!(installed(id) && S.details.get(id)?.download && !newest(id));

/* ---------- 대화상자 ---------- */
function ask({ title, text = "", choices = [], notes = [], ok = null, cancel = "취소" }) {
  return new Promise((done) => {
    const d = $("#dialog");
    let answer = null;
    const close = (v) => { answer = v; d.close(); };
    d.querySelector("h2").textContent = title;
    d.querySelector("p").textContent = text;
    d.querySelector(".notes").replaceChildren(...notes.flatMap((c) => [
      el("h3", {}, `v${c.version}`, el("small", { textContent: c.date ?? "" })), el("ul", {}, ...c.items.map((i) => el("li", { textContent: i })))]));
    d.querySelector(".choices").replaceChildren(
      ...choices.map((c) => el("button", { textContent: c, onclick: () => close(c) })));
    d.querySelector(".buttons").replaceChildren(
      ...(cancel ? [el("button", { className: "quiet", textContent: cancel, onclick: () => close(null) })] : []),
      ...(ok ? [el("button", { className: "primary", textContent: ok, onclick: () => close(true) })] : []));
    // showModal은 창 버튼까지 막으므로, 나머지 화면만 직접 막는다.
    const block = (on) => {
      $("#shade").hidden = !on;
      for (const e of document.querySelectorAll("nav, .site, main, footer")) e.inert = on;
    };
    d.onclose = () => { block(false); done(answer); };
    block(true);
    d.show();
    d.querySelector(".buttons").lastElementChild?.focus();
  });
}

async function showError(e) {
  if (e?.code === "not_allowed") return askPermission();
  if (e?.code === "permission_denied") {
    if (await ask({ title: "폴더에 쓸 수 없습니다", text: `${e.message}\n\n관리자 권한으로 SANDVICH를 다시 실행할까요?`, ok: "관리자로 다시 실행" }))
      await run(() => invoke("restart_as_admin"));
    return false;
  }
  await ask({ title: "문제가 생겼습니다", text: e?.message ?? String(e), ok: "확인", cancel: null });
  return false;
}

/** 실패를 화면에 알리고 `undefined`를 돌려준다. */
async function run(f) {
  try { return await f(); } catch (e) { await showError(e); }
}

async function askPermission() {
  if (!S.settings.tf2_path) {
    tab("settings");
    await ask({ title: "Team Fortress 2 폴더를 정해주세요", text: "자동으로 찾지 못했습니다. 설정에서 폴더를 선택하세요.", ok: "확인", cancel: null });
    return false;
  }
  const yes = await ask({
    title: "Team Fortress 2 폴더 관리를 허용할까요?",
    text: `${S.settings.tf2_path}\n\n허드를 적용하고 tf/custom을 관리하는 데 필요합니다. 기존 허드는 지우지 않고 보관합니다.`,
    ok: "허용",
  });
  if (!yes) return false;
  await run(() => invoke("set_permission", { allow: true }));
  await loadSettings();
  render();
  return S.settings.folder_permission;
}

/* ---------- 데이터 ---------- */
async function loadSettings() { S.settings = await invoke("get_state"); }
async function loadItems() {
  S.items = S.settings.tf2_path ? (await run(() => invoke("custom_list"))) ?? [] : [];
}
async function loadCatalog(refresh) {
  $("#refresh").disabled = true;
  if (!S.huds.length) $("#grid").replaceChildren(el("p", { className: "empty", textContent: "허드 목록을 받아오는 중…" }));
  try {
    const c = await invoke("catalog", { refresh });
    S.huds = c.huds;
    $("#stale").hidden = !c.stale;
  } catch (e) {
    if (!S.huds.length) $("#grid").replaceChildren(el("p", { className: "empty", textContent: e.message }));
    else await showError(e);
    return;
  } finally { $("#refresh").disabled = false; }
  render();
}
async function loadDetail(id, again = false) {
  if (S.details.has(id) && !again) return;
  try { S.details.set(id, await invoke("hud_detail", { id })); }
  catch (e) { if (!S.details.has(id)) S.details.set(id, { error: e.message }); }
  render();
}
/** 받아둔 허드에 새 버전이 있는지 하나씩 확인한다. */
async function checkUpdates() {
  for (const id of new Set(S.items.map((i) => i.marker?.hud_id).filter((id) => id && !id.startsWith("sandvich:")))) await loadDetail(id);
}

/* ---------- 플레이 ---------- */
const play = (target, launch = true) => perform({ target, launch, close_game: false, variant: null });
/** 받아서 보관만 한다. */
const download = (id) => perform({ target: { kind: "hud", id }, launch: false, variant: null }, true);

async function perform(request, downloadOnly = false) {
  const { target, launch } = request;
  if (S.busy) return;
  if (target.kind !== "current" && !S.settings.folder_permission && !(await askPermission())) return;
  if (target.kind === "current" && !S.settings.tf2_path) return void askPermission();
  S.busy = true; S.flash = null; S.warnings = [];
  try {
    for (;;) {
      S.progress = { step: "prepare" };
      render();
      const r = downloadOnly ? await invoke("download", { id: target.id, variant: request.variant }) : await invoke("play", { request });
      S.progress = null;
      if (r.kind === "needs_close") {
        const yes = await ask({
          title: "TF2가 켜져 있습니다",
          text: launch ? "게임을 끄고 새 허드로 다시 시작할까요? 진행 중인 매치에서 나가게 됩니다." : "허드를 바꾸려면 게임을 꺼야 합니다. 진행 중인 매치에서 나가게 됩니다.",
          ok: launch ? "끄고 다시 시작" : "끄고 적용",
        });
        if (!yes) break;
        request.close_game = true;
      } else if (r.kind === "choose_variant") {
        const v = await ask({ title: "어떤 버전으로 할까요?", text: "이 허드에는 여러 버전이 들어 있습니다.", choices: r.names });
        if (!v) break;
        request.variant = v;
      } else {
        S.flash = { launched: "Steam에 TF2 실행을 요청했습니다", applied: "적용했습니다", downloaded: "다운로드했습니다", already_running: "이미 이 상태로 TF2가 켜져 있습니다" }[r.kind];
        break;
      }
    }
  } catch (e) {
    S.progress = null;
    render();
    await showError(e);
  }
  S.busy = false; S.progress = null;
  await loadItems();
  render();
  if (S.warnings.length) await ask({ title: "알려드릴 게 있습니다", text: S.warnings.join("\n"), ok: "확인", cancel: null });
}

const selectedTarget = () => (S.selected ? { kind: "hud", id: S.selected } : { kind: "current" });

/* ---------- 그리기 ---------- */
function shot(url, name) {
  const box = el("div", { className: "shot" });
  const fallback = () => { box.textContent = name.slice(0, 12); };
  if (url) box.append(el("img", { src: url, alt: "", loading: "lazy", decoding: "async", onerror: fallback }));
  else fallback();
  return box;
}

let gridKey = "";
function renderGrid() {
  if (!S.huds.length) return;
  const q = $("#search").value.trim().toLowerCase();
  const list = S.huds.filter((h) => `${h.name} ${h.author} ${h.id}`.toLowerCase().includes(q));
  const badge = (h) => (hasUpdate(h.id) ? ["업데이트 있음", "warn"] : installed(h.id)?.enabled ? ["적용됨", "on"] : installed(h.id) ? ["받아둠", ""] : null);
  $("#count").textContent = `${list.length}개`;
  const key = JSON.stringify([q, list.map((h) => [h.id, badge(h)])]);
  if (key !== gridKey) {
    gridKey = key;
    $("#grid").replaceChildren(...(list.length ? list.map((h) => {
      const b = badge(h);
      const card = el("button", { className: "card", onclick: (e) => { if (e.detail < 2) select(S.selected === h.id ? null : h.id); }, ondblclick: () => { select(h.id); play({ kind: "hud", id: h.id }); } },
        shot(h.cover, h.name),
        el("div", { className: "meta" }, el("b", { textContent: h.name }), el("small", { textContent: h.author })),
        b && el("span", { className: `tag ${b[1]}`, textContent: b[0] }));
      card.dataset.id = h.id;
      return card;
    }) : [el("p", { className: "empty", textContent: "찾는 허드가 없습니다. 검색어를 바꿔보세요." })]));
  }
  for (const c of document.querySelectorAll(".card")) c.setAttribute("aria-pressed", c.dataset.id === S.selected);
}

/** 제작자가 쓴 마크다운을 읽기 좋은 글로만 바꾼다. HTML로 해석하지 않는다. */
const plain = (md) => md
  .replace(/\r/g, "").replace(/!\[[^\]]*\]\([^)]*\)/g, "").replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
  .replace(/<[^>\n]+>/g, "").replace(/^#{1,6}\s*/gm, "").replace(/^\s*[*-]\s+/gm, "• ")
  .replace(/(\*\*|__|`)/g, "").replace(/\*([^*\n]+)\*/g, "$1").replace(/\n{3,}/g, "\n\n").trim();

let detailKey = "";
function renderDetail() {
  const box = $("#detail"), h = S.huds.find((h) => h.id === S.selected), d = S.details.get(S.selected), mine = installed(S.selected);
  const latest = newest(S.selected);
  const key = JSON.stringify([S.selected, !!h, !!d, d?.download?.id, mine?.id, latest?.id, S.busy]);
  if (key === detailKey) return;
  detailKey = key;
  if (!h) return box.replaceChildren(el("p", { className: "empty", textContent: "왼쪽에서 허드를 고르면 자세한 정보가 나옵니다." }));
  const main = el("div"), show = (u) => main.replaceChildren(shot(u, h.name));
  show(h.cover);
  const head = [main];
  const shots = [...new Set([h.cover, ...(d?.screenshots ?? [])])].filter(Boolean);
  if (shots.length > 1) head.push(el("div", { className: "thumbs" }, ...shots.map((u, n) => {
    const b = el("button", { onclick: () => { show(u); for (const x of b.parentNode.children) x.setAttribute("aria-pressed", x === b); } },
      el("img", { src: u, alt: `스크린샷 ${n + 1}`, loading: "lazy" }));
    b.setAttribute("aria-pressed", n === 0);
    return b;
  })));
  head.push(el("h2", { textContent: h.name }), el("p", { className: "dim", textContent: h.author }));
  if (!d) head.push(el("p", { className: "empty", textContent: "불러오는 중…" }));
  else if (d.error) head.push(el("p", { className: "notice", textContent: d.error }));
  else {
    const facts = [["상태", mine ? (mine.enabled ? "적용됨" : "받아둠 (보관 중)") : "받지 않음"],
      ["파일 갱신", d.download?.date.slice(0, 10) ?? "파일 없음"], ["크기", d.download ? size(d.download.bytes) : "-"],
      ["다운로드", d.download_count.toLocaleString("ko")], ["화면 비율", d.aspect_ratios.join(", ") || "표시 없음"]];
    head.push(el("dl", {}, ...facts.flatMap(([k, v]) => [el("dt", { textContent: k }), el("dd", { textContent: v })])));
    if (mine?.outdated) head.push(el("p", { className: "notice", textContent: "오래된 허드라 TF2가 적용하지 않을 수 있습니다." }));
    if (hasUpdate(h.id)) head.push(el("button", { className: "update", disabled: S.busy, textContent: "새 버전 받아서 적용", onclick: () => play({ kind: "hud", id: h.id, update: true }, false) }));
    // 새 버전을 다운로드만 해 두고 예전 버전을 쓰는 중
    if (latest && mine !== latest) head.push(el("button", { className: "update", disabled: S.busy, textContent: "받아둔 새 버전 적용", onclick: () => play({ kind: "item", id: latest.id }, false) }));
    head.push(el("div", { className: "links" }, ...d.links.map((l) => el("button", { className: "quiet", textContent: l.label, title: l.url, onclick: () => run(() => invoke("open_url", { url: l.url })) }))),
      el("p", { className: "desc", textContent: plain(d.description) }));
  }
  box.replaceChildren(...head);
  box.scrollTop = 0;
}

function renderItems() {
  const box = $("#items");
  if (!S.settings.tf2_path) return box.replaceChildren(el("p", { className: "empty", textContent: "설정에서 Team Fortress 2 폴더를 먼저 정해주세요." }));
  if (!S.items.length) return box.replaceChildren(el("p", { className: "empty", textContent: "tf/custom이 비어 있습니다. 허드 탭에서 하나 골라보세요." }));
  const change = async (f) => {
    if (S.busy || (!S.settings.folder_permission && !(await askPermission()))) return;
    S.busy = true; render();
    await run(f);
    S.busy = false;
    await loadItems(); render();
  };
  const row = (i) => {
    const sw = el("button", { className: "switch", disabled: S.busy, onclick: () => change(() => invoke("item_toggle", { id: i.id, on: !i.enabled })) });
    sw.setAttribute("role", "switch");
    sw.setAttribute("aria-checked", i.enabled);
    sw.setAttribute("aria-label", `${hudName(i)} 켜기`);
    const date = i.marker && new Date(i.marker.installed_at).toLocaleDateString("ko");
    return el("div", { className: `item ${i.enabled ? "" : "off"}` }, sw,
      el("div", { className: "name" },
        el("div", {}, el("b", { textContent: hudName(i) }),
          i.is_hud && i.enabled ? el("span", { className: "tag on", textContent: "적용됨" }) : null,
          i.is_vpk ? el("span", { className: "tag", textContent: "VPK" }) : null,
          i.outdated ? el("span", { className: "tag warn", textContent: "구버전" }) : null),
        el("small", { className: "dim", textContent: [hudName(i) !== i.name && i.name, size(i.bytes), date && `${date} 받음`, !i.enabled && "보관 중"].filter(Boolean).join(" · ") })),
      el("button", { className: "delete", disabled: S.busy, textContent: "삭제", onclick: async () => {
        if (await ask({ title: `${hudName(i)}을(를) 삭제할까요?`, text: "휴지통으로 보냅니다.", ok: "삭제" })) change(() => invoke("item_delete", { id: i.id }));
      } }));
  };
  const group = (title, list) => (list.length ? [el("h3", { textContent: title }), ...list.map(row)] : []);
  box.replaceChildren(...group("허드 (하나만 켤 수 있음)", S.items.filter((i) => i.is_hud)), ...group("그 밖의 항목", S.items.filter((i) => !i.is_hud)));
}

function renderFooter() {
  const act = activeHud(), h = S.huds.find((h) => h.id === S.selected), mine = installed(S.selected), p = S.progress;
  $("#version").textContent = `v${S.settings.version ?? ""}`;
  $("#active").textContent = act ? `적용: ${hudName(act)}` : "적용: 기본 허드";
  let [a, b] = !S.settings.tf2_path ? ["TF2 폴더가 필요합니다", "설정에서 Team Fortress 2 폴더를 정해주세요"]
    : !h ? ["플레이 준비 완료", act ? `${hudName(act)}, 지금 적용된 상태 그대로` : "기본 허드"]
    : mine?.enabled ? ["플레이 준비 완료", `${h.name}, 이미 적용됨`]
    : mine ? ["플레이 준비 완료", `${h.name}, 받아둔 것을 적용합니다`]
    : ["플레이 준비 완료", `${h.name}, 받아서 적용합니다`];
  if (S.flash) a = S.flash;
  const bar = $("#bar");
  bar.hidden = !p;
  if (p) {
    a = { prepare: "준비하는 중…", download: S.updating ? "업데이트 받는 중…" : "허드 받는 중…", extract: "압축 푸는 중…", close_game: "TF2 끄는 중…", apply: "적용하는 중…", store: "보관하는 중…", launch: "TF2 실행하는 중…" }[p.step];
    if (p.step === "download") b = `${size(p.done)} / ${size(p.total)}`;
    bar.className = p.step === "download" ? "" : "wait";
    bar.firstChild.style.width = p.step === "download" ? `${Math.min(100, (p.done / p.total) * 100)}%` : "";
  }
  $("#status").textContent = a;
  $("#substatus").textContent = b;
  $("#play").disabled = $("#more").disabled = $("#update").disabled = S.busy;
  const dl = $("#download"), update = hasUpdate(S.selected);
  dl.disabled = S.busy || !h || (!!mine && !update);
  dl.firstChild.textContent = update ? "새 버전 다운로드" : mine ? "받아둠" : "다운로드";
  $('[data-act="apply"]').disabled = !h || !!mine?.enabled;
}

function render() {
  renderGrid(); renderDetail(); renderItems(); renderFooter();
  $("#path").textContent = S.settings.tf2_path ?? "아직 정하지 않았습니다";
  $("#perm").setAttribute("aria-checked", !!S.settings.folder_permission);
}

/* ---------- 조작 ---------- */
function select(id) { S.selected = id; S.flash = null; render(); if (id) loadDetail(id); }
// 카드가 아닌 빈 곳을 누르면 선택을 취소한다.
$(".browse").addEventListener("click", (e) => { if (S.selected && !e.target.closest(".card, button, input")) select(null); });
function tab(name) {
  for (const b of document.querySelectorAll("[data-tab]")) b.setAttribute("aria-selected", b.dataset.tab === name);
  for (const s of document.querySelectorAll("main>section")) s.hidden = s.id !== name;
  if (name === "custom") loadItems().then(render);
  if (name === "edit") Editor.open();
}
function menu(open) { $("#menu").hidden = !open; $("#more").setAttribute("aria-expanded", open); }

for (const b of document.querySelectorAll("[data-tab]")) b.onclick = () => tab(b.dataset.tab);
$(".site").onclick = (e) => run(() => invoke("open_url", { url: e.currentTarget.dataset.url }));
$("#search").oninput = renderGrid;
$("#refresh").onclick = async () => {
  await loadCatalog(true);
  for (const id of [...S.details.keys()]) if (installed(id) || id === S.selected) await loadDetail(id, true); else S.details.delete(id);
};
$("#open-custom").onclick = () => run(() => invoke("open_custom"));
const setPath = (cmd) => async () => { await run(() => invoke(cmd)); await loadSettings(); await loadItems(); render(); };
$("#detect").onclick = setPath("detect_path");
$("#pick").onclick = setPath("pick_path");
$("#perm").onclick = async () => {
  if (!S.settings.folder_permission) return void askPermission();
  await run(() => invoke("set_permission", { allow: false }));
  await loadSettings(); render();
};
$("#download").onclick = () => download(S.selected);
$("#play").onclick = () => play(selectedTarget());
$("#more").onclick = (e) => { e.stopPropagation(); menu($("#menu").hidden); };
document.addEventListener("click", () => menu(false));
document.addEventListener("keydown", (e) => { if (e.key !== "Escape") return;
  menu(false);
  if ($("#dialog").open) $("#dialog").close(); });
$("#menu").onclick = (e) => {
  const act = e.target.dataset.act;
  if (act === "apply") play(selectedTarget(), false);
  if (act === "current") play({ kind: "current" });
  if (act === "default") { S.selected = null; play({ kind: "default" }); }
};
window.__TAURI__.event.listen("progress", ({ payload }) => { if (S.busy) { if (payload.step === "warning") S.warnings.push(payload.message); else S.progress = payload;
    renderFooter(); } });

/* ---------- 앱 업데이트 ---------- */
async function checkApp(manual) {
  const info = $("#update-info");
  try {
    S.update = await invoke("update_check");
    info.textContent = S.update ? `새 버전 v${S.update.version}이 있습니다.` : "최신 버전입니다.";
  } catch (e) {
    // 켤 때 확인하지 못한 것은 방해하지 않고 설정에서만 보여준다.
    if (manual) info.textContent = e.message;
  }
  $("#update").hidden = !S.update;
  $("#update-check").textContent = S.update ? "업데이트" : "지금 확인";
  if (S.update) $("#update").textContent = "업데이트 있음";
}
async function installApp() {
  if (S.busy || !S.update) return;
  const unsaved = Editor.scene && Editor.dirty() ? "\n\n편집 탭에 저장하지 않은 수정이 있습니다. 업데이트하면 사라집니다." : "";
  if (!(await ask({ title: `v${S.update.version}으로 업데이트할까요?`, text: `새 버전을 받고 SANDVICH를 다시 켭니다. 허드와 설정은 그대로 남습니다.${unsaved}`, notes: S.update.changes ?? [], ok: "업데이트", cancel: "나중에" }))) return;
  S.busy = true; S.updating = true; S.progress = { step: "prepare" }; render();
  await run(() => invoke("update_install"));
  S.busy = false; S.updating = false; S.progress = null; render();
}
async function showChanges(title, pick = (all) => all) {
  const notes = pick((await run(() => invoke("changelog"))) ?? []);
  if (notes.length) await ask({ title, notes, ok: "확인", cancel: null });
}
/** 업데이트하고 처음 켰을 때 한 번, 지난번에 쓰던 버전 뒤로 바뀐 것을 보여준다. */
async function whatsNew() {
  const now = S.settings.version, last = localStorage.getItem("version");
  localStorage.setItem("version", now);
  if (last && last !== now) await showChanges("업데이트했습니다", (all) => { const i = all.findIndex((c) => c.version === last); return i < 0 ? all.slice(0, 1) : all.slice(0, i); });
}
$("#changelog").onclick = () => showChanges("패치 내역");
$("#update").onclick = installApp;
$("#update-check").onclick = () => (S.update ? installApp() : checkApp(true));

/* ---------- 창 ---------- */
const win = window.__TAURI__.window.getCurrentWindow();
const syncMaximized = async () => document.body.classList.toggle("maximized", await win.isMaximized());
$("#win-min").onclick = () => win.minimize();
$("#win-max").onclick = () => win.toggleMaximize();
$("#win-close").onclick = () => win.close();
window.addEventListener("resize", syncMaximized);
syncMaximized();

/* 이스터 에그: jihong1210을 치면 무지개가 뜨고, 다시 치면 사라진다.
   한글 상태에서도 되도록 누른 키를 보고, 키를 알려주지 않는 입력기에서는
   입력칸에 들어온 글자를 본다. */
const SECRET = "jihong1210";
const JAMO = { "ㅓ": "j", "ㅑ": "i", "ㅗ": "h", "ㅐ": "o", "ㅙ": "ho", "ㅜ": "n", "ㅎ": "g" };
let typed = "", toggled = 0;
function rainbow() {
  if (Date.now() - toggled < 300) return; // 키와 글자로 두 번 잡혀도 한 번만
  toggled = Date.now(); typed = "";
  $("#rainbow").classList.toggle("on");
}
window.addEventListener("keydown", (e) => {
  if (e.key === "Backspace") return void (typed = typed.slice(0, -1));
  if (e.repeat || e.ctrlKey || e.altKey || e.metaKey) return;
  const key = /^(?:Key|Digit|Numpad)([A-Z0-9])$/.exec(e.code)?.[1] ?? JAMO[e.key] ?? (/^[a-z0-9]$/i.test(e.key) ? e.key : "");
  typed = (typed + key.toLowerCase()).slice(-SECRET.length);
  if (typed === SECRET) rainbow();
}, true);
window.addEventListener("input", (e) => {
  const text = [...String(e.target.value ?? "")].map((c) => JAMO[c] ?? c).join("").toLowerCase();
  if (text.endsWith(SECRET)) rainbow();
}, true);

(async () => {
  checkApp(false);
  await loadSettings();
  await loadItems();
  const using = activeHud()?.marker?.hud_id;
  S.selected = using && !using.startsWith("sandvich:") ? using : null;
  render();
  await loadCatalog(false);
  if (S.selected) loadDetail(S.selected);
  if (S.settings.tf2_path && !S.settings.folder_permission) await askPermission();
  await whatsNew();
  checkUpdates();
})();
