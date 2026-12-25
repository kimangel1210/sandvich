//! 내 크로스헤어. 게임의 무기 스크립트에서 크로스헤어 그림만 바꾼 작은 모드를
//! 만든다. 게임이 직접 그리므로 무기별로 다르게 할 수 있다.
use crate::{
    assets::{self, Folder, GameFiles, Image, Vpk},
    custom::{self, Tf2},
    kv,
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
const SIDES: [usize; 4] = [32, 64, 128, 256];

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

/// 게임이 고쳐 쓰고 `#base`로 다시 읽는 파일 (tf/cfg 기준)
pub const LIVE_FILE: &str = "sandvich_crosshair.txt";
/// v1.3.2가 쓰던 파일
const OLD_LIVE_FILE: &str = "sandvich_hud.txt";
pub const TEXTURES: &str = "scripts/mod_textures.txt";

/// 게임의 기본 크로스헤어 그림을 바꾸는 값
fn entry(c: &Crosshair) -> String {
    let side = c.image().map_or(64, |i| i.w);
    format!("x{{TextureData{{crosshair_default{{file {}/{} x 0 y 0 width {side} height {side}}}}}}}", ART[0], c.texture())
}

/// 게임 안에서 바꿀 때 쓰는 cfg.
///
/// 무기 스크립트에 크로스헤어가 없으면 게임은 `crosshair_default` 그림을 쓰고, 이 그림은
/// `hud_reloadscheme` 때 mod_textures.txt에서 다시 읽힌다(CHud::RefreshHudTextures).
/// 게임이 직접 그리므로 앰배서더처럼 쏠 때 커지는 효과도 그대로다. `cl_crosshair_file`은
/// 캐주얼에서 커스텀 그림이 막히고 무기별 효과의 크기 계산도 달라 쓰지 않는다.
fn write_live(tf2: &Tf2, pack: &std::path::Path, s: &Store, focus: Option<&str>) -> Result<()> {
    let cfg = pack.join("cfg");
    fs::create_dir_all(&cfg)?;
    let list: Vec<&Crosshair> = s.list.iter().take(64).collect();
    let find = |id: Option<&str>| list.iter().position(|c| Some(c.id.as_str()) == id);
    let at = find(focus).or_else(|| find(s.default.as_deref())).unwrap_or(0);
    let next = |i: usize| (i + 1) % list.len().max(1);
    // 파일을 비우고, 콘솔 출력을 그 파일로 돌려 한 줄을 적는다.
    let mut text = format!("alias sandvich_open \"sixense_clear_bindings; sixense_write_bindings {LIVE_FILE}; con_logfile cfg/{LIVE_FILE}\"\r\n");
    for (i, c) in list.iter().enumerate() {
        text.push_str(&format!("alias sandvich_x{i} \"sandvich_open; echo {}; exec sandvich_done; alias sandvich_next sandvich_x{}\"\r\n", entry(c), next(i)));
    }
    text.push_str(&format!("alias sandvich_next sandvich_x{}\r\n", next(at)));
    fs::write(cfg.join("sandvich_list.cfg"), text)?;
    fs::write(cfg.join("sandvich_done.cfg"), "con_logfile \"\"\r\nhud_reloadscheme\r\n")?;
    fs::write(cfg.join("sandvich_live.cfg"), format!("exec sandvich_list\r\nsandvich_x{at}\r\n"))?;
    let dir = tf2.root().join("tf/cfg");
    fs::create_dir_all(&dir)?;
    Ok(fs::write(dir.join(LIVE_FILE), list.get(at).filter(|_| s.default.is_some()).map(|c| entry(c)).unwrap_or_default())?)
}

/// 게임이 켜져 있을 때 새 그림을 넣는다. 쓰이고 있을 파일은 지우거나 바꾸지 않는다.
/// 게임이 이 모드를 읽고 있지 않으면 `false`.
pub fn live(tf2: &Tf2, focus: Option<&str>) -> Result<bool> {
    let (s, pack) = (load(tf2), tf2.custom().join(PACK));
    if !active(tf2) || s.default.is_none() || s.keys.apply.is_empty() || !pack.join("cfg").join(format!("{CFG}.cfg")).exists() {
        return Ok(false);
    }
    write_art(&pack, &s.list)?;
    write_live(tf2, &pack, &s, focus)?;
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
    let old = tf2.root().join("tf/cfg").join(OLD_LIVE_FILE);
    if old.exists() {
        fs::remove_file(old)?;
        // v1.3.2가 꺼 둔 게임 크로스헤어를 다음 실행 때 되살린다. (모드가 있으면 cfg가 켠다)
        if !active(tf2) {
            fs::create_dir_all(tf2.data())?;
            fs::write(tf2.data().join(RESTORE), "")?;
        }
    }
    if !active(tf2) {
        if stamp.exists() {
            fs::remove_dir_all(&dir)?;
        }
        let live = tf2.root().join("tf/cfg").join(LIVE_FILE);
        if live.exists() {
            fs::remove_file(live)?;
        }
        return Ok(());
    }
    let game_time = fs::metadata(tf2.root().join("tf/tf2_misc_dir.vpk")).and_then(|m| m.modified()).ok();
    let mut h = std::hash::DefaultHasher::new();
    // 게임이 업데이트되면 무기 수치가 바뀔 수 있어 다시 만든다.
    (crate::update::version(), &s, game_time).hash(&mut h);
    let hash = format!("SANDVICH {}", h.finish());
    if fs::read_to_string(&stamp).ok().as_deref() == Some(&hash) {
        return write_live(tf2, &dir, &s, None);
    }
    let vpk = Vpk::open(&tf2.root().join("tf/tf2_misc_dir.vpk"));
    let mut scripts = vec![];
    for name in vpk.iter().flat_map(|v| v.names()) {
        let Some(weapon) = name.strip_prefix("scripts/").and_then(|n| n.strip_suffix(".ctx").or(n.strip_suffix(".txt"))) else { continue };
        // 따로 정한 무기는 그 그림을, 나머지는 게임 중에 바꿀 수 있는 기본 그림을 쓴다.
        let own = s.weapons.get(weapon).and_then(|id| s.list.iter().find(|c| c.id == *id));
        if !weapon.starts_with("tf_weapon_") || (own.is_none() && s.default.is_none()) {
            continue;
        }
        let Some(text) = vpk.as_ref().and_then(|v| v.read(name)).and_then(|b| script(b, name.ends_with(".ctx"))) else { continue };
        let art = own.and_then(|c| Some((c.texture(), c.image()?.w)));
        scripts.push((weapon.to_string(), with_crosshair(&text, art)));
    }
    let _ = fs::remove_file(tf2.data().join(RESTORE));
    // 무기 파일을 못 읽어도 나머지는 만들고, 다음 플레이 때 다시 시도한다.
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
    // 게임 원본을 그대로 두고 앞에 우리 값만 끼운다. 먼저 나온 값이 이긴다.
    fs::write(build.join("scripts/sandvich_mod_textures.txt"), vpk.as_ref().and_then(|v| v.read(TEXTURES)).unwrap_or_else(|| b"x{}".to_vec()))?;
    fs::write(build.join(TEXTURES), format!("#base \"../../../cfg/{LIVE_FILE}\"\r\n#base \"sandvich_mod_textures.txt\"\r\nmod_textures\r\n{{\r\n\tTextureData\r\n\t{{\r\n\t}}\r\n}}\r\n"))?;
    // 게임의 색과 모양 설정이 그림을 덮지 않게 한다. 크기는 32가 원래 크기라
    // 그림 한 칸이 화면 한 픽셀이 된다.
    let mut cfg = String::from("crosshair 1\r\ncl_crosshair_red 255\r\ncl_crosshair_green 255\r\ncl_crosshair_blue 255\r\ncl_crosshair_scale 32\r\ncl_crosshair_file \"\"\r\nexec sandvich_list\r\nhud_reloadscheme\r\n");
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
    write_live(tf2, &dir, &s, None)?;
    if failed {
        return Err(Error::new("no_weapons", "TF2의 무기 파일을 읽지 못해 크로스헤어를 적용하지 못했습니다."));
    }
    Ok(())
}

fn script(b: Vec<u8>, encrypted: bool) -> Option<String> {
    let b = if encrypted { Ice::new(b"E2NcUkG2").decrypt(&b) } else { b };
    let t = kv::decode(&b);
    t.to_lowercase().contains("weapondata").then_some(t)
}

/// 무기 스크립트의 크로스헤어를 바꾼다. 그림이 없으면 지워서 기본 그림을 쓰게 한다.
pub fn with_crosshair(text: &str, art: Option<(String, usize)>) -> String {
    let (mut top, _) = kv::parse(text);
    let data = top.block_mut("WeaponData").block_mut("TextureData");
    data.0.retain(|(k, _)| !k.eq_ignore_ascii_case("crosshair"));
    if let Some((tex, side)) = art {
        let c = data.block_mut("crosshair");
        c.set("file", format!("{}/{tex}", ART[0]));
        for (k, v) in [("x", 0), ("y", 0), ("width", side), ("height", side)] {
            c.set(k, v.to_string());
        }
    }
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
