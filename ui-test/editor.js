// 편집 탭 확인. 사용: node ui-test/editor.js [스크린샷 폴더] [장면.json]
const path = require("path"), fs = require("fs"), assert = require("assert"), { chromium } = require("playwright");
const root = path.join(__dirname, ".."), out = process.argv[2];
const scene = JSON.parse(fs.readFileSync(process.argv[3] ?? path.join(__dirname, "scene.json")));
function fake(scene) {
  const px = btoa(String.fromCharCode(...Array.from({ length: 64 * 64 * 4 }, (_, i) => ((i >> 2) % 64 > 28 && (i >> 2) % 64 < 35 ? 255 : 0)))), st = (window.fake = { calls: [], store: { list: [], enabled: false, default: null, weapons: {} }, applied: true });
  const cmd = {
    get_state: () => ({ version: "1.0.0", tf2_path: "C:\\TF2", folder_permission: true }), catalog: () => ({ huds: [], stale: false }), custom_list: () => [],
    edit_scene: () => structuredClone(scene), system_fonts: () => [["Arial", 0.87], ["Impact", 0.82]], crosshairs: () => structuredClone(st.store),
    edit_save: ({ tweaks }) => { scene.tweaks = tweaks; return { applied: st.applied, warnings: [] }; },
    crosshairs_save: ({ store }) => { st.store = store; return { applied: st.applied, warnings: [] }; },
    crosshairs_find: () => { const c = document.createElement("canvas"); c.width = c.height = 64; c.getContext("2d").putImageData(new ImageData(Uint8ClampedArray.from(atob(px), (x) => x.charCodeAt(0)), 64, 64), 0, 0); return [{ name: "crosshair5", source: "cfg/scout.cfg", image: c.toDataURL() }]; },
  };
  window.__TAURI__ = { core: { invoke: async (c, a) => { st.calls.push([c, a]); return cmd[c]?.(structuredClone(a ?? {})); } }, event: { listen: async () => {} }, window: { getCurrentWindow: () => ({ isMaximized: async () => false }) } };
}
(async () => {
  const b = await chromium.launch(), p = await b.newPage({ viewport: { width: 1240, height: 800 }, deviceScaleFactor: out ? 2 : 1 });
  const errors = []; p.on("pageerror", (e) => errors.push(e.message));
  await p.addInitScript(fake, scene);
  await p.goto("file://" + path.join(root, "ui/index.html"));
  const snap = async (n) => { if (out) { await p.waitForTimeout(250); await p.screenshot({ path: path.join(out, n + ".png") }); } };
  const last = (c) => p.evaluate((c) => fake.calls.filter((x) => x[0] === c).at(-1)?.[1], c);
  await p.getByRole("tab", { name: "편집" }).click();
  const hit = (id) => p.locator(`.hit[data-id=${id}]`);
  await hit("health").waitFor();
  await p.locator("#edit-ratio button", { hasText: "16:9" }).click();
  await snap("edit-list");
  assert.equal(await hit("uber").count(), 0);

  // 끌기: 화면에서 움직인 만큼 480 단위로 저장된다
  const drag = async (loc, dx, dy) => { const r = await loc.boundingBox(); await p.mouse.move(r.x + r.width / 2, r.y + r.height / 2); await p.mouse.down(); await p.mouse.move(r.x + r.width / 2 + dx / 2, r.y + r.height / 2 + dy / 2); await p.mouse.move(r.x + r.width / 2 + dx, r.y + r.height / 2 + dy); await p.mouse.up(); };
  const u = (await p.locator("#stage").boundingBox()).height / 480;
  const r0 = await hit("health").boundingBox();
  await drag(hit("health"), -120, -90);
  const r1 = await hit("health").boundingBox();
  const t1 = await p.evaluate(() => Editor.tweaks.health);
  assert(Math.abs(t1.dx * u - (r1.x - r0.x)) < 2 && Math.abs(t1.dx * u + 120) < 9, JSON.stringify(t1));
  // 모서리: 중심은 그대로, 크기만 바뀐다
  await drag(hit("health").locator(".se"), 40, 25);
  const r2 = await hit("health").boundingBox();
  assert(r2.width > r1.width * 1.2 && Math.abs(r2.x + r2.width / 2 - r1.x - r1.width / 2) < 3);
  // 방향키, 실행 취소
  await p.keyboard.press("ArrowRight"); await p.keyboard.press("Shift+ArrowDown");
  assert.deepEqual(await p.evaluate(() => [Editor.tweaks.health.dx, Editor.tweaks.health.dy]), [t1.dx + 1, t1.dy + 10]);
  await p.keyboard.press("Control+z"); await p.keyboard.press("Control+z");
  assert.deepEqual(await p.evaluate(() => [Editor.tweaks.health.dx, Editor.tweaks.health.dy]), [t1.dx, t1.dy]);
  // 색, 글꼴, 숨기기
  await p.locator(".colors input").first().evaluate((e) => { e.value = "#4dff88"; e.dispatchEvent(new Event("input")); });
  await p.getByLabel("글꼴", { exact: true }).selectOption("bundled|Black Ops One");
  await snap("edit-health");
  await p.getByRole("button", { name: "← 전체 목록" }).click();
  await p.getByRole("button", { name: /^피해량/ }).click();
  await p.getByRole("switch", { name: "숨기기" }).click();
  await p.locator("#edit-save").click();
  await p.waitForFunction(() => document.querySelector("#edit-save").textContent === "저장됨");
  const sent = (await last("edit_save")).tweaks;
  assert.deepEqual(Object.keys(sent).sort(), ["damage", "health"]);
  assert.deepEqual([sent.health.colors.normal, sent.health.font, sent.damage.hidden], [[77, 255, 136, scene.elements[0].colors.normal[3]], { source: "bundled", family: "Black Ops One" }, true]);
  await p.locator("#edit-class button", { hasText: "메딕" }).click();
  await p.locator("#edit-state button", { hasText: "위험" }).click();
  if (!scene.elements.find((e) => e.id === "uber").locked) await hit("uber").waitFor();
  await snap("edit-medic");

  // 크로스헤어: 슬라이더 → 그리기 → 불러오기 → 무기별 → 저장
  await p.locator("#edit-mode button", { hasText: "크로스헤어" }).click();
  await p.locator("#xcanvas").waitFor();
  await p.getByRole("button", { name: "십자", exact: true }).click();
  await p.getByRole("slider", { name: "길이" }).fill("14");
  await snap("cross-shape");
  await p.getByRole("button", { name: "직접 그리기" }).click();
  const alpha = () => p.evaluate(() => { const d = Crosshairs.px.getContext("2d").getImageData(0, 0, 64, 64).data; let n = 0; for (let i = 3; i < d.length; i += 4) n += d[i] > 0; return n; });
  const n0 = await alpha(), box = await p.locator("#xcanvas").boundingBox();
  await p.mouse.click(box.x + box.width * 0.2, box.y + box.height * 0.2);
  assert.equal(await alpha(), n0 + 4); // 상하좌우 대칭으로 네 점
  await p.keyboard.press("Control+z"); assert.equal(await alpha(), n0);
  await p.getByRole("button", { name: "불러오기", exact: true }).click();
  await p.locator("dialog .xh").click();
  await p.waitForFunction(() => Crosshairs.store.list.length === 2);
  await p.locator(".xh").nth(1).waitFor();
  await p.getByRole("switch", { name: "게임에 적용" }).click();
  await p.locator("#per-weapon summary").click();
  await p.getByLabel("스파이 칼").selectOption({ index: 2 });
  await snap("cross-pixels");
  await p.evaluate(() => { fake.applied = false; });
  await p.locator("#edit-save").click();
  await p.waitForFunction(() => document.querySelector("#status").textContent.includes("다음 플레이 때"));
  const store = (await last("crosshairs_save")).store;
  assert.deepEqual([store.enabled, store.default, Object.keys(store.weapons)], [true, store.list[0].id, ["tf_weapon_knife"]]);
  assert(store.list.every((c) => atob(c.rgba).length === 16384));
  await p.locator("#edit-mode button", { hasText: "배치" }).click();
  assert.equal(await p.locator("#stage > img").count(), 1); // 배치 화면 가운데에 크로스헤어가 보인다
  await p.setViewportSize({ width: 940, height: 600 }); await snap("edit-small");
  assert.deepEqual(errors, []);
  await b.close(); console.log("편집 화면 테스트 통과");
})().catch((e) => { console.error(e); process.exit(1); });
