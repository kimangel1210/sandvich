//! 내 크로스헤어. 게임의 무기 스크립트에서 크로스헤어 그림만 바꾼 작은 모드를
//! 만든다. 게임이 직접 그리므로 무기별로 다르게 할 수 있다.
use crate::{
    assets::{self, Folder, GameFiles, Image, Vpk},
    custom::{self, Tf2},
    kv::{self, Block},
    Error, Result,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    hash::{Hash, Hasher},
};

pub const PACK: &str = "sandvich_crosshairs";
pub const CFG: &str = "sandvich_crosshair";
/// 그릴 수 있는 캔버스 한 변. 텍스처라서 2의 거듭제곱이어야 한다.
/// 있으면 다음 실행 때 게임 기본 크로스헤어를 켠다.
pub const RESTORE: &str = "restore_crosshair";
const SIDES: [usize; 3] = [32, 64, 128];

#[derive(Debug, Clone, Serialize, Deserialize, Hash)]
pub struct Crosshair {
    pub id: String,
    pub name: String,
    /// 화면이 다시 편집할 때 쓰는 값. 여기서는 해석하지 않는다.
    pub spec: String,
    /// 정사각형 RGBA, base64
    pub rgba: String,
}
impl Crosshair {
    fn image(&self) -> Option<Image> {
        let rgba = STANDARD.decode(&self.rgba).ok()?;
        let side = SIDES.into_iter().find(|s| s * s * 4 == rgba.len())?;
        Some(Image { w: side, h: side, rgba })
    }
    /// 게임은 한 번 읽은 그림을 기억하므로, 그림이 바뀌면 이름도 바뀌게 한다.
    fn texture(&self) -> String {
        let mut h = std::hash::DefaultHasher::new();
        self.rgba.hash(&mut h);
        format!("sandvich_{}_{:08x}", self.id, h.finish() as u32)
    }
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, Hash)]
#[serde(default)]
pub struct Store {
    pub list: Vec<Crosshair>,
    pub enabled: bool,
    pub default: Option<String>,
    /// 무기 스크립트 이름 → 크로스헤어 id
    pub weapons: BTreeMap<String, String>,
    pub keys: Keys,
}
/// 게임 안에서 쓰는 단축키. 비어 있으면 쓰지 않는다.
#[derive(Debug, Clone, Serialize, Deserialize, Hash)]
#[serde(default)]
pub struct Keys {
    /// SANDVICH에서 마지막으로 저장한 크로스헤어로 바꾸기
    pub apply: String,
    /// 다음 크로스헤어로 넘기기
    pub next: String,
}
impl Default for Keys {
    fn default() -> Self {
        Self { apply: "F8".into(), next: "F9".into() }
    }
}
#[derive(Serialize)]
pub struct Found {
    pub name: String,
    pub source: String,
    pub image: String,
}

fn file(tf2: &Tf2) -> std::path::PathBuf {
    tf2.data().join("crosshairs.json")
}
pub fn load(tf2: &Tf2) -> Store {
    fs::read(file(tf2)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
pub fn active(tf2: &Tf2) -> bool {
    let s = load(tf2);
    s.enabled && !s.list.is_empty()
}
pub fn save(tf2: &Tf2, s: &Store) -> Result<()> {
    let id_ok = |i: &str| !i.is_empty() && i.len() < 40 && i.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    for c in &s.list {
        if !id_ok(&c.id) || c.image().is_none() {
            return Err(Error::new("bad_value", "크로스헤어 데이터가 올바르지 않습니다."));
        }
    }
    // cfg에 그대로 적히므로 키 이름만 허용한다.
    let key_ok = |k: &str| k.len() < 12 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !key_ok(&s.keys.apply) || !key_ok(&s.keys.next) || (!s.keys.apply.is_empty() && s.keys.apply == s.keys.next) {
        return Err(Error::new("bad_value", "두 단축키를 서로 다른 키로 정해주세요."));
    }
    assets::write_json(&file(tf2), s)
}

const ART: [&str; 2] = ["vgui/replay/thumbnails/sandvich", "vgui/crosshairs"];

/// 그림을 두 곳에 쓴다. 첫째는 무기 파일이 쓰는 자리(sv_pure 서버에서도 허용),
/// 둘째는 게임의 크로스헤어 설정이 보는 자리다. 이미 있는 그림은 건너뛴다.
fn write_art(pack: &std::path::Path, list: &[Crosshair]) -> Result<()> {
    for c in list {
        let (img, tex) = (c.image().ok_or_else(|| Error::new("bad_value", "크로스헤어 데이터가 손상되었습니다."))?, c.texture());
        for at in ART {
            let dir = pack.join("materials").join(at);
            fs::create_dir_all(&dir)?;
            let vtf = dir.join(format!("{tex}.vtf"));
            if !vtf.exists() {
                fs::write(vtf, assets::encode_vtf(&img))?;
                fs::write(
                    dir.join(format!("{tex}.vmt")),
                    format!("\"UnlitGeneric\"\r\n{{\r\n\t\"$basetexture\" \"{}/{tex}\"\r\n\t\"$translucent\" \"1\"\r\n\t\"$vertexcolor\" \"1\"\r\n\t\"$vertexalpha\" \"1\"\r\n\t\"$ignorez\" \"1\"\r\n}}\r\n", ART[0]),
                )?;
            }
        }
    }
    Ok(())
}

/// 허드 안에서 크로스헤어를 그리는 칸의 이름
pub const PANEL: &str = "SandvichCrosshair";
/// 허드가 `#base`로 읽는 파일 (tf/cfg 기준). 게임이 직접 고쳐 쓴다.
pub const HUD_FILE: &str = "sandvich_hud.txt";

/// 허드에 넣을 값. 그림을 늘리지 않고 원래 픽셀로, 화면 정중앙에 그린다.
fn panel(c: &Crosshair, screen_h: u32) -> String {
    let (side, h) = (c.image().map_or(64, |i| i.w as u32), screen_h.clamp(480, 8640));
    // 칸의 크기는 화면 높이 480 기준 정수라서 픽셀과 딱 맞지 않는다. 그림이 들어갈
    // 만큼 잡고, 그림(왼쪽 위에 놓인다)의 가운데가 화면 가운데에 오도록 민다.
    let units = (side * 480).div_ceil(h);
    let px = units * h / 480;
    let shift = side as f32 / 2. / px as f32;
    format!("x{{{PANEL}{{visible 1 image replay/thumbnails/sandvich/{} wide {units} tall {units} xpos cs-{shift:.4} ypos cs-{shift:.4}}}}}", c.texture())
}

/// 게임 안에서 바꿀 때 쓰는 cfg. 캐주얼은 `cl_crosshair_file`의 커스텀 그림을 막으므로
/// 허드에 그린다: 게임이 허드가 읽는 파일을 새로 쓰고 허드만 다시 읽게 한다.
fn write_live(tf2: &Tf2, pack: &std::path::Path, s: &Store, focus: Option<&str>, on: bool) -> Result<()> {
    let cfg = pack.join("cfg");
    fs::create_dir_all(&cfg)?;
    let h = crate::steam::game_height();
    let list: Vec<&Crosshair> = s.list.iter().take(64).collect();
    let mut text = format!(
        "alias sandvich_clear \"sixense_clear_bindings; sixense_write_bindings {HUD_FILE}\"\r\n\
         alias sandvich_open \"sandvich_clear; con_logfile cfg/{HUD_FILE}\"\r\n\
         alias sandvich_show \"con_logfile console.log; crosshair 0; hud_reloadscheme\"\r\n"
    );
    for (i, c) in list.iter().enumerate() {
        let next = if i + 1 < list.len() { format!("sandvich_x{}", i + 1) } else { "sandvich_weapon".into() };
        text.push_str(&format!("alias sandvich_x{i} \"sandvich_open; echo {}; sandvich_show; alias sandvich_next {next}\"\r\n", panel(c, h)));
    }
    // 끝까지 넘기면 무기별 설정으로 돌아온다.
    text.push_str("alias sandvich_weapon \"sandvich_clear; crosshair 1; hud_reloadscheme; alias sandvich_next sandvich_x0\"\r\nalias sandvich_next sandvich_x0\r\n");
    fs::write(cfg.join("sandvich_list.cfg"), text)?;
    let at = list.iter().position(|c| Some(c.id.as_str()) == focus).or_else(|| list.iter().position(|c| Some(&c.id) == s.default.as_ref())).unwrap_or(0);
    fs::write(cfg.join("sandvich_live.cfg"), format!("exec sandvich_list\r\nsandvich_x{at}\r\n"))?;
    // 켤 때는 비워서 무기별 크로스헤어로 시작한다.
    let now = if on { list.get(at).map(|c| panel(c, h)).unwrap_or_default() } else { String::new() };
    let dir = tf2.root().join("tf/cfg");
    fs::create_dir_all(&dir)?;
    Ok(fs::write(dir.join(HUD_FILE), now)?)
}

/// 게임이 켜져 있을 때 새 그림을 넣는다. 쓰이고 있을 파일은 지우거나 바꾸지 않는다.
/// 게임이 이 모드를 읽고 있지 않으면 `false`.
pub fn live(tf2: &Tf2, focus: Option<&str>) -> Result<bool> {
    let (s, pack) = (load(tf2), tf2.custom().join(PACK));
    if !active(tf2) || s.keys.apply.is_empty() || !pack.join("cfg").join(format!("{CFG}.cfg")).exists() {
        return Ok(false);
    }
    write_art(&pack, &s.list)?;
    write_live(tf2, &pack, &s, focus, true)?;
    Ok(true)
}

/// 게임 설정에 저장된 키 → 명령
fn binds(tf2: &Tf2) -> Vec<(String, String)> {
    let text = fs::read(tf2.root().join("tf/cfg/config.cfg")).map(|b| kv::decode(&b)).unwrap_or_default();
    text.lines()
        .map(custom::vdf_words)
        .filter(|w| w.len() >= 3 && w[0].eq_ignore_ascii_case("bind"))
        .map(|w| (w[1].to_uppercase(), w[2].clone()))
        .collect()
}
fn is_ours(cmd: &str) -> bool {
    cmd.contains("sandvich_")
}
/// 이미 다른 일에 쓰이는 키
pub fn taken(tf2: &Tf2) -> BTreeMap<String, String> {
    binds(tf2).into_iter().filter(|(_, c)| !c.is_empty() && !is_ours(c)).collect()
}

/// 저장된 설정대로 모드를 다시 만든다. 무기 파일을 하나도 못 읽으면 오류.
pub fn sync(tf2: &Tf2) -> Result<()> {
    let s = load(tf2);
    let dir = tf2.custom().join(PACK);
    let stamp = dir.join("sandvich.txt");
    if !active(tf2) {
        if stamp.exists() {
            fs::remove_dir_all(&dir)?;
        }
        let hud = tf2.root().join("tf/cfg").join(HUD_FILE);
        if hud.exists() {
            fs::remove_file(hud)?;
            // 꺼 둔 게임 크로스헤어를 다음 실행 때 되살린다.
            fs::create_dir_all(tf2.data())?;
            fs::write(tf2.data().join(RESTORE), "")?;
        }
        return Ok(());
    }
    let game_time = fs::metadata(tf2.root().join("tf/tf2_misc_dir.vpk")).and_then(|m| m.modified()).ok();
    let mut h = std::hash::DefaultHasher::new();
    // 게임이 업데이트되면 무기 수치가 바뀔 수 있어 다시 만든다.
    (crate::update::version(), &s, game_time).hash(&mut h);
    let hash = format!("SANDVICH {}", h.finish());
    if fs::read_to_string(&stamp).ok().as_deref() == Some(&hash) {
        return write_live(tf2, &dir, &s, None, false);
    }
    let vpk = Vpk::open(&tf2.root().join("tf/tf2_misc_dir.vpk"));
    let mut scripts = vec![];
    for name in vpk.iter().flat_map(|v| v.names()) {
        let Some(weapon) = name.strip_prefix("scripts/").and_then(|n| n.strip_suffix(".ctx").or(n.strip_suffix(".txt"))) else { continue };
        let Some(id) = weapon.starts_with("tf_weapon_").then(|| s.weapons.get(weapon).or(s.default.as_ref())).flatten() else { continue };
        let Some(text) = vpk.as_ref().and_then(|v| v.read(name)).and_then(|b| script(b, name.ends_with(".ctx"))) else { continue };
        if let Some((img, tex)) = s.list.iter().find(|c| c.id == *id).and_then(|c| Some((c.image()?, c.texture()))) {
            scripts.push((weapon.to_string(), with_crosshair(&text, &tex, img.w)));
        }
    }
    let _ = fs::remove_file(tf2.data().join(RESTORE));
    // 무기 파일을 못 읽어도 단축키로 바꾸는 것은 되므로 끝까지 만들고 알린다.
    let failed = scripts.is_empty() && (s.default.is_some() || !s.weapons.is_empty());
    let build = tf2.data().join("crosshair_build");
    if build.exists() {
        fs::remove_dir_all(&build)?;
    }
    for d in [build.join("scripts"), build.join("cfg")] {
        fs::create_dir_all(d)?;
    }
    for (w, t) in scripts {
        fs::write(build.join("scripts").join(w + ".txt"), t)?;
    }
    write_art(&build, &s.list)?;
    // 게임의 색과 모양 설정이 그림을 덮지 않게 한다. 크기는 32가 원래 크기라
    // 그림 한 칸이 화면 한 픽셀이 된다.
    let mut cfg = String::from("crosshair 1\r\ncl_crosshair_red 255\r\ncl_crosshair_green 255\r\ncl_crosshair_blue 255\r\ncl_crosshair_scale 32\r\ncl_crosshair_file \"\"\r\nexec sandvich_list\r\n");
    // 키를 바꿨다면 예전 키에 남은 우리 명령만 지운다.
    for (k, _) in binds(tf2).iter().filter(|(k, c)| is_ours(c) && !k.eq_ignore_ascii_case(&s.keys.apply) && !k.eq_ignore_ascii_case(&s.keys.next)) {
        if k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            cfg.push_str(&format!("unbind {k}\r\n"));
        }
    }
    for (k, cmd) in [(&s.keys.apply, "exec sandvich_live"), (&s.keys.next, "sandvich_next")] {
        if !k.is_empty() {
            cfg.push_str(&format!("bind {k} \"{cmd}\"\r\n"));
        }
    }
    fs::write(build.join("cfg").join(format!("{CFG}.cfg")), cfg)?;
    // 덜 만들어졌으면 다음 플레이 때 다시 시도하게 한다.
    fs::write(build.join("sandvich.txt"), if failed { "SANDVICH incomplete" } else { &hash })?;
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(tf2.custom())?;
    fs::rename(build, &dir)?;
    write_live(tf2, &dir, &s, None, false)?;
    if failed {
        return Err(Error::new("no_weapons", "TF2의 무기 파일을 읽지 못했습니다. 크로스헤어는 게임에서 단축키를 눌러야 나옵니다."));
    }
    Ok(())
}

fn script(b: Vec<u8>, encrypted: bool) -> Option<String> {
    let b = if encrypted { Ice::new(b"E2NcUkG2").decrypt(&b) } else { b };
    let t = kv::decode(&b);
    t.to_lowercase().contains("weapondata").then_some(t)
}

pub fn with_crosshair(text: &str, id: &str, side: usize) -> String {
    let (mut top, _) = kv::parse(text);
    let mut c = Block::default();
    c.set("file", format!("vgui/replay/thumbnails/sandvich/{id}"));
    for (k, v) in [("x", 0), ("y", 0), ("width", side), ("height", side)] {
        c.set(k, v.to_string());
    }
    *top.block_mut("WeaponData").block_mut("TextureData").block_mut("crosshair") = c;
    let mut out = String::new();
    top.write(0, &mut out);
    out
}

/// cfg의 크로스헤어 설정과 커스텀 폴더의 크로스헤어 그림을 찾는다.
pub fn find(tf2: &Tf2) -> Vec<Found> {
    let game = GameFiles::open(tf2);
    let mut out = vec![];
    let mut packs = vec![];
    for i in tf2.list().unwrap_or_default().into_iter().filter(|i| i.enabled && i.name != PACK) {
        if i.is_vpk {
            packs.push((i.name, None, Vpk::open(&i.paths[0])));
        } else {
            packs.push((i.name, Some(Folder::open(&i.paths[0])), None));
        }
    }
    let read = |p: &str| {
        packs.iter().find_map(|(_, f, v)| f.as_ref().and_then(|f| f.read(p)).or_else(|| v.as_ref().and_then(|v| v.read(p)))).or_else(|| game.read(p))
    };
    let mut cfgs: Vec<(String, Vec<u8>)> = fs::read_dir(tf2.root().join("tf/cfg"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("cfg")))
        .filter_map(|e| Some((format!("cfg/{}", e.file_name().to_string_lossy()), fs::read(e.path()).ok()?)))
        .collect();
    for (name, folder, _) in &packs {
        for p in folder.iter().flat_map(|f| f.files.iter()).filter(|(p, _)| p.starts_with("cfg/") && p.ends_with(".cfg")) {
            cfgs.extend(fs::read(p.1).ok().map(|b| (format!("{name}/{}", p.0), b)));
        }
    }
    cfgs.sort();
    for (source, bytes) in cfgs {
        let c = cvars(&kv::decode(&bytes));
        let Some(file) = c.get("cl_crosshair_file").filter(|f| !f.is_empty()) else { continue };
        let Some(mut img) = assets::material(&read, &format!("vgui/crosshairs/{file}")) else { continue };
        let tint = ["red", "green", "blue"].map(|k| c.get(&format!("cl_crosshair_{k}")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(200.).clamp(0., 255.));
        for p in img.rgba.chunks_exact_mut(4) {
            for k in 0..3 {
                p[k] = (p[k] as f32 * tint[k] / 255.) as u8;
            }
        }
        out.extend(img.data_url().map(|image| Found { name: file.clone(), source, image }));
    }
    for (name, folder, vpk) in &packs {
        let mut files: Vec<&String> = folder.iter().flat_map(|f| f.files.keys()).chain(vpk.iter().flat_map(|v| v.names())).collect();
        files.sort();
        for p in files {
            let art = p.starts_with("materials/vgui/crosshairs/") || (p.starts_with("materials/vgui/replay/thumbnails/") && !p.contains("menu"));
            if !art || !p.ends_with(".vtf") || out.len() >= 300 {
                continue;
            }
            let Some(img) = read(p).and_then(|b| assets::decode_vtf(&b)).filter(|i| i.w <= 512 && i.w == i.h) else { continue };
            let short = p.rsplit('/').next().unwrap_or(p).trim_end_matches(".vtf").to_string();
            out.extend(img.data_url().map(|image| Found { name: short, source: name.clone(), image }));
        }
    }
    out
}

fn cvars(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        for cmd in line.split("//").next().unwrap_or("").split(';') {
            let mut w = custom::vdf_words(cmd).into_iter();
            if let (Some(k), Some(v)) = (w.next(), w.next()) {
                if k.to_lowercase().starts_with("cl_crosshair_") {
                    out.insert(k.to_lowercase(), v);
                }
            }
        }
    }
    out
}

/// 밸브가 .ctx에 쓰는 ICE 암호(Matthew Kwan, 퍼블릭 도메인)의 8라운드판
pub struct Ice {
    keys: [[u32; 3]; 8],
    sbox: Vec<[u32; 1024]>,
}
impl Ice {
    pub fn new(key: &[u8; 8]) -> Self {
        const SMOD: [[u32; 4]; 4] = [[333, 313, 505, 369], [379, 375, 319, 391], [361, 445, 451, 397], [397, 425, 395, 505]];
        const SXOR: [[u32; 4]; 4] = [[0x83, 0x85, 0x9b, 0xcd], [0xcc, 0xa7, 0xad, 0x41], [0x4b, 0x2e, 0xd4, 0x33], [0xea, 0xcb, 0x2e, 0x04]];
        const PBOX: [u32; 32] = [
            0x00000001, 0x00000080, 0x00000400, 0x00002000, 0x00080000, 0x00200000, 0x01000000, 0x40000000, 0x00000008, 0x00000020, 0x00000100,
            0x00004000, 0x00010000, 0x00800000, 0x04000000, 0x20000000, 0x00000004, 0x00000010, 0x00000200, 0x00008000, 0x00020000, 0x00400000,
            0x08000000, 0x10000000, 0x00000002, 0x00000040, 0x00000800, 0x00001000, 0x00040000, 0x00100000, 0x02000000, 0x80000000,
        ];
        fn mult(mut a: u32, mut b: u32, m: u32) -> u32 {
            let mut r = 0;
            while b != 0 {
                if b & 1 != 0 {
                    r ^= a;
                }
                a <<= 1;
                b >>= 1;
                if a >= 256 {
                    a ^= m;
                }
            }
            r
        }
        let exp7 = |b: u32, m: u32| {
            let x = mult(b, b, m);
            let x = mult(b, x, m);
            mult(b, mult(x, x, m), m)
        };
        let perm = |x: u32| (0..32).filter(|i| x >> i & 1 != 0).fold(0, |r, i| r | PBOX[i]);
        let sbox = (0..4)
            .map(|s| std::array::from_fn(|i| {
                let (col, row) = ((i as u32 >> 1) & 0xff, (i & 1) | ((i & 0x200) >> 8));
                perm(exp7(col ^ SXOR[s][row], SMOD[s][row]) << (24 - 8 * s))
            }))
            .collect();
        let mut kb: [u32; 4] = std::array::from_fn(|i| (key[(3 - i) * 2] as u32) << 8 | key[(3 - i) * 2 + 1] as u32);
        let mut keys = [[0u32; 3]; 8];
        for (k, rot) in keys.iter_mut().zip([0, 1, 2, 3, 2, 1, 3, 0]) {
            for j in 0..15 {
                for i in 0..4 {
                    let b = &mut kb[(rot + i) & 3];
                    let bit = *b & 1;
                    k[j % 3] = k[j % 3] << 1 | bit;
                    *b = *b >> 1 | (bit ^ 1) << 15;
                }
            }
        }
        Self { keys, sbox }
    }
    fn f(&self, p: u32, k: &[u32; 3]) -> u32 {
        let tl = (p >> 16 & 0x3ff) | (p.rotate_left(18) & 0xffc00);
        let tr = (p & 0x3ff) | (p << 2 & 0xffc00);
        let al = k[2] & (tl ^ tr);
        let (ar, al) = (al ^ tr ^ k[1], al ^ tl ^ k[0]);
        self.sbox[0][(al >> 10 & 0x3ff) as usize] | self.sbox[1][(al & 0x3ff) as usize] | self.sbox[2][(ar >> 10 & 0x3ff) as usize] | self.sbox[3][(ar & 0x3ff) as usize]
    }
    fn run<'a>(&self, b: &[u8], keys: impl Iterator<Item = &'a [u32; 3]>) -> [u8; 8] {
        let (mut l, mut r) = (u32::from_be_bytes(b[..4].try_into().unwrap()), u32::from_be_bytes(b[4..].try_into().unwrap()));
        for k in keys {
            l ^= self.f(r, k);
            (l, r) = (r, l);
        }
        let mut out = [0; 8];
        out[..4].copy_from_slice(&r.to_be_bytes());
        out[4..].copy_from_slice(&l.to_be_bytes());
        out
    }
    pub fn encrypt_block(&self, b: &[u8; 8]) -> [u8; 8] {
        self.run(b, self.keys.iter())
    }
    /// 8바이트로 나누어떨어지지 않는 끝부분은 암호화되지 않는다.
    pub fn decrypt(&self, b: &[u8]) -> Vec<u8> {
        let whole = b.len() / 8 * 8;
        let mut out: Vec<u8> = b[..whole].chunks_exact(8).flat_map(|c| self.run(c, self.keys.iter().rev())).collect();
        out.extend(&b[whole..]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 공개된_검증값과_일치한다() {
        let ice = Ice::new(&0xdeadbeef01234567u64.to_be_bytes());
        let c = ice.encrypt_block(&0xfedcba9876543210u64.to_be_bytes());
        assert_eq!(ice.decrypt(&c), 0xfedcba9876543210u64.to_be_bytes());
        assert_eq!(format!("{:016x}", u64::from_be_bytes(c)), "de240d83a00a9cc0");
    }
}
