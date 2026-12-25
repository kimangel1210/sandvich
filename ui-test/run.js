// 가짜 백엔드로 화면 흐름을 확인한다. 사용: node ui-test/run.js [스크린샷 폴더]
const path = require("path"), fs = require("fs"), assert = require("assert"), { chromium } = require("playwright");
const root = path.join(__dirname, "..");
const flat = (f) => JSON.parse(fs.readFileSync(path.join(root, "core/tests/fixtures", f))).nodes.at(-1).data;
const un = (d, i = 0) => { const v = d[i]; return i < 0 ? null : Array.isArray(v) ? (typeof v[0] === "string" ? v[1] : v.map((x) => un(d, x))) : v && typeof v === "object" ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, un(d, x)])) : v; };
const img = (id, n) => `https://static.tf2huds.dev/${encodeURIComponent(id)}/img/${encodeURIComponent(n)}`;
const huds = un(flat("list.json")).huds.map((h) => ({ id: h.id, name: h.name, author: h.user.name, cover: img(h.id, h.cover.name) }));
const raw = un(flat("detail.json")).hud;
const detail = { author: raw.user.name, description: raw.description, screenshots: raw.screenshots.map((s) => img(raw.id, s.name)), download_count: 2396, aspect_ratios: ["16:9"], links: [{ label: "tf2huds.dev", url: "https://tf2huds.dev" }, { label: "GitHub", url: "https://github.com" }] };

function fake({ huds, detail, log }) {
  const st = window.fake = { calls: [], running: false, variants: null, error: null, path: "D:\\SteamLibrary\\steamapps\\common\\Team Fortress 2", allow: false,
    items: [{ id: "on/m0rehud", name: "m0rehud", is_hud: true, is_vpk: false, enabled: true, bytes: 9e6, marker: null, outdated: false },
      { id: "on/hitsounds.vpk", name: "hitsounds.vpk", is_hud: false, is_vpk: true, enabled: true, bytes: 4e5, marker: null, outdated: false }] };
  let emit;
  const cmd = {
    get_state: () => ({ version: "0.2.0", tf2_path: st.path, folder_permission: st.allow }),
    changelog: () => log,
    update_check: () => st.update ?? null,
    set_permission: ({ allow }) => { st.allow = allow; },
    catalog: () => ({ huds, stale: false }),
    hud_detail: ({ id }) => ({ ...detail, id, name: id, download: { id: "v2", name: "a.zip", bytes: 2859688, date: "2026-08-18T00:34:37.000Z" } }),
    custom_list: () => structuredClone(st.items),
    item_toggle: ({ id, on }) => { st.items.find((i) => i.id === id).enabled = on; },
    item_delete: ({ id }) => { st.items = st.items.filter((i) => i.id !== id); },
    async download({ id }) {
      st.items.push({ id: `off/${id}/${st.version}`, name: id, is_hud: true, enabled: false, bytes: 5e6, outdated: false, marker: { hud_id: id, hud_name: id, download_id: st.version ?? "v2", installed_at: Date.now() } });
      return { kind: "downloaded" };
    },
    async play({ request: r }) {
      if (st.error) throw st.error;
      if (st.running && !r.close_game) return { kind: "needs_close" };
      if (st.variants && !r.variant) return { kind: "choose_variant", names: st.variants };
      if (r.target.kind === "hud") {
        emit({ payload: { step: "download", done: 1.6e6, total: 2859688 } });
        await new Promise((d) => setTimeout(d, st.slow ?? 0));
        for (const i of st.items) if (i.is_hud) i.enabled = false;
        const id = r.target.id;
        const have = st.items.find((i) => i.marker?.hud_id === id);
        if (have) have.enabled = true;
        else st.items.unshift({ id: "on/" + id, name: id, is_hud: true, enabled: true, bytes: 5e6, outdated: false, marker: { hud_id: id, hud_name: id, download_id: st.version ?? "v2", installed_at: Date.now() } });
      }
      return { kind: r.launch ? "launched" : "applied" };
    },
  };
  window.__TAURI__ = {
    core: { invoke: async (c, a) => { st.calls.push([c, a]); if (!cmd[c]) return; return cmd[c](a); } },
    window: { getCurrentWindow: () => ({
      isMaximized: async () => !!st.max,
      minimize: () => st.calls.push(["minimize"]),
      toggleMaximize: () => { st.max = !st.max; dispatchEvent(new Event("resize")); },
      close: () => st.calls.push(["close"]),
    }) },
    event: { listen: async (_, f) => { emit = f; } },
  };
}

const log = JSON.parse(fs.readFileSync(path.join(root, "changelog.json")));
(async () => {
  const out = process.argv[2], b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 1240, height: 800 }, deviceScaleFactor: out ? 2 : 1 });
  const errors = []; p.on("pageerror", (e) => errors.push(e.message));
  await p.addInitScript(fake, { huds, detail, log });
  await p.goto("file://" + path.join(root, "ui/index.html"));
  const snap = async (n) => { if (out) { await p.waitForTimeout(600); await p.screenshot({ path: path.join(out, n + ".png") }); } };
  const plays = () => p.evaluate(() => fake.calls.filter((c) => c[0] === "play").map((c) => c[1].request));
  const status = (t) => p.waitForFunction((t) => document.querySelector("#status").textContent.includes(t), t);

  // 첫 실행: 허용을 묻는다. 거절해도 구경할 수 있다.
  await p.getByRole("button", { name: "취소" }).waitFor();
  assert.equal(await p.evaluate(() => document.querySelector("main").inert), true);
  await p.getByRole("button", { name: "최소화" }).click(); // 확인 창이 떠 있어도 눌린다
  await p.keyboard.press("Escape");
  assert.equal(await p.locator(".card").count(), 12);
  // 창 버튼
  await p.getByRole("button", { name: "최소화" }).click();
  await p.getByRole("button", { name: "최대화" }).click();
  await p.locator("body.maximized").waitFor();
  await p.getByRole("button", { name: "최대화" }).click();
  await p.getByRole("button", { name: "닫기" }).click();
  assert.deepEqual(await p.evaluate(() => fake.calls.filter((c) => c.length === 1 && c[0] !== "play").map((c) => c[0]).filter((c) => c === "minimize" || c === "close")), ["minimize", "minimize", "close"]);
  await p.locator(".card", { hasText: "7HUD" }).click();
  // 허용 없이 플레이하면 다시 묻고, 허용하면 이어서 진행한다.
  await p.locator("#play").click();
  await snap("permission");
  assert.equal((await plays()).length, 0);
  await p.evaluate(() => { fake.slow = 900; });
  await p.getByRole("button", { name: "허용", exact: true }).click();
  await status("허드 받는 중"); await snap("downloading");
  await status("TF2 실행을 요청했습니다");
  assert.deepEqual((await plays()).map((r) => r.target), [{ kind: "hud", id: "7HUD", update: undefined }].map(({ kind, id }) => ({ kind, id })));
  await p.locator(".card", { hasText: "7HUD" }).locator(".tag", { hasText: "적용됨" }).waitFor();
  await snap("huds");

  // 선택 취소: 고른 카드를 다시 누르거나 빈 곳을 누른다. 두 번 누르기는 그대로 플레이.
  const picked = () => p.evaluate(() => S.selected);
  await p.locator(".card", { hasText: "7HUD" }).click(); assert.equal(await picked(), null);
  await p.waitForTimeout(600);
  await p.locator(".card", { hasText: "ahud-cc" }).click(); assert.equal(await picked(), "ahud-cc");
  await p.locator("#count").click(); assert.equal(await picked(), null);
  await p.getByText("왼쪽에서 허드를 고르면").waitFor();
  const n = (await plays()).length;
  await p.locator(".card", { hasText: "7HUD" }).dblclick();
  await status("요청했습니다");
  assert.deepEqual([await picked(), (await plays()).length, (await plays()).at(-1).target.id], ["7HUD", n + 1, "7HUD"]);

  // 켜진 게임: 묻고, 거절하면 아무것도 바뀌지 않는다. 변형도 고른다.
  await p.evaluate(() => { fake.running = true; fake.slow = 0; fake.variants = ["hud/16x9", "hud/4x3"]; fake.version = "v1"; });
  await p.locator(".card", { hasText: "akexhud" }).click();
  await p.locator("#play").click();
  await p.getByRole("button", { name: "취소" }).click();
  assert.equal((await plays()).at(-1).close_game, false);
  await p.locator("#play:enabled").click();
  await p.getByRole("button", { name: "끄고 다시 시작" }).click();
  await p.getByRole("button", { name: "hud/4x3" }).click();
  await status("TF2 실행을 요청했습니다");
  assert.deepEqual([(await plays()).at(-1).close_game, (await plays()).at(-1).variant], [true, "hud/4x3"]);
  // 받은 파일보다 새 파일이 있으면 배지만 보인다.
  await p.locator(".card", { hasText: "akexhud" }).locator(".tag", { hasText: "업데이트 있음" }).waitFor();
  await p.getByRole("button", { name: "새 버전 받아서 적용" }).waitFor();

  // 다운로드만: 적용도 실행도 하지 않고, 켜진 게임에 대해 묻지도 않는다.
  const before = (await plays()).length;
  await p.locator(".card", { hasText: "AntsHUD" }).click();
  await snap("download");
  await p.locator("#download", { hasText: /^다운로드$/ }).click();
  await status("다운로드했습니다");
  assert.equal((await plays()).length, before);
  assert.equal(await p.evaluate(() => fake.items.find((i) => i.enabled && i.is_hud).name), "akexhud");
  await p.locator(".card", { hasText: "AntsHUD" }).locator(".tag").waitFor();
  // 새 버전을 다운로드만 하면 쓰던 버전은 그대로고, 따로 적용할 수 있다.
  await p.evaluate(() => { fake.version = "v2"; });
  await p.locator(".card", { hasText: "akexhud" }).click();
  await p.locator("#download", { hasText: "새 버전 다운로드" }).click();
  await p.getByRole("button", { name: "받아둔 새 버전 적용" }).waitFor();
  assert.equal(await p.locator("#download").isDisabled(), true);
  await p.evaluate(() => { fake.items = fake.items.filter((i) => !i.id.startsWith("off/")); });

  await p.getByRole("tab", { name: "내 custom" }).click();
  await p.locator(".item").nth(3).waitFor(); await snap("custom");
  await p.getByRole("switch", { name: "hitsounds.vpk 켜기" }).click();
  await p.waitForFunction(() => fake.items.find((i) => i.name === "hitsounds.vpk").enabled === false);
  await p.locator(".item", { hasText: "hitsounds" }).getByRole("button", { name: "삭제" }).click();
  await p.locator("dialog").getByRole("button", { name: "삭제" }).click();
  await p.waitForFunction(() => document.querySelectorAll(".item").length === 3);

  // 메뉴와 오류
  await p.locator("#more").click();
  await p.getByRole("menuitem", { name: "기본 허드로 플레이" }).click();
  await p.getByRole("button", { name: "끄고 다시 시작" }).click();
  await p.getByRole("button", { name: "hud/4x3" }).click();
  await status("TF2 실행을 요청했습니다");
  assert.equal((await plays()).at(-1).target.kind, "default");
  await p.evaluate(() => { fake.error = { code: "permission_denied", message: "쓸 수 없습니다." }; });
  await p.locator("#play:enabled").click();
  await p.getByRole("button", { name: "관리자로 다시 실행" }).click();
  await p.waitForFunction(() => fake.calls.some((c) => c[0] === "restart_as_admin"));
  await p.getByRole("tab", { name: "설정" }).click(); await snap("settings");
  await p.setViewportSize({ width: 940, height: 600 });
  await p.getByRole("tab", { name: "허드", exact: true }).click(); await snap("small");
  assert.equal(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);

  // 이스터 에그: 켜지고, 클릭을 막지 않고, 다시 치면 꺼진다. 검색창에서 쳐도 된다.
  const rainbow = () => p.evaluate(() => document.querySelector("#rainbow").classList.contains("on"));
  await p.setViewportSize({ width: 1240, height: 800 });
  await p.keyboard.type("jihong121"); assert.equal(await rainbow(), false);
  await p.keyboard.type("0"); assert.equal(await rainbow(), true);
  await p.waitForTimeout(700); await snap("rainbow");
  await p.locator(".card", { hasText: "ahud-cc" }).click();
  await p.locator("#search").click();
  await p.keyboard.type("jihong1210"); assert.equal(await rainbow(), false);
  // 오타를 지우고 이어 쳐도, 키 정보 없이 글자만 들어와도(한글 입력기) 된다
  await p.waitForTimeout(350);
  await p.keyboard.type("jihonh"); await p.keyboard.press("Backspace"); await p.keyboard.type("g1210"); assert.equal(await rainbow(), true);
  await p.waitForTimeout(350);
  await p.locator("#search").evaluate((e) => { e.value = "ㅓㅑㅙㅜㅎ1210"; e.dispatchEvent(new Event("input", { bubbles: true })); }); assert.equal(await rainbow(), false);
  await p.locator("#search").fill("");
  // 패치 내역: 버튼으로 전체를, 업데이트 뒤 처음 켤 때는 새로 바뀐 것만
  await p.getByRole("tab", { name: "설정" }).click();
  await p.getByRole("button", { name: "패치 내역" }).click();
  assert.equal(await p.locator(".notes h3").count(), log.length); await snap("changelog");
  await p.locator("dialog").getByRole("button", { name: "확인" }).click();
  await p.evaluate((v) => { localStorage.setItem("version", "1.1.1"); S.settings.version = v; whatsNew(); }, log[0].version);
  await p.getByText("업데이트했습니다").waitFor();
  assert.deepEqual(await p.locator(".notes h3").allTextContents(), log.slice(0, log.findIndex((c) => c.version === "1.1.1")).map((c) => `v${c.version}${c.date}`));
  await p.locator("dialog").getByRole("button", { name: "확인" }).click();
  // 업데이트: 없으면 조용하고, 있으면 표시가 뜨고, 동의해야 설치한다
  assert.equal(await p.locator("#update").isVisible(), false);
  await p.evaluate(() => { fake.update = { version: "9.9.9", sha256: "", changes: [{ version: "9.9.9", items: ["아주 새로운 기능"] }] }; });
  await p.getByRole("tab", { name: "설정" }).click();
  await p.getByRole("button", { name: "지금 확인" }).click();
  await p.locator("#update").click();
  await p.getByRole("button", { name: "나중에" }).click();
  await p.locator("#update").click();
  await p.locator("dialog").getByText("아주 새로운 기능").waitFor();
  await snap("update");
  assert.equal(await p.evaluate(() => fake.calls.some((c) => c[0] === "update_install")), false);
  await p.getByRole("button", { name: "업데이트", exact: true }).last().click();
  await p.waitForFunction(() => fake.calls.some((c) => c[0] === "update_install"));
  assert.deepEqual(errors, []);
  await b.close();
  console.log("화면 테스트 통과");
})().catch((e) => { console.error(e); process.exit(1); });
