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
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, Hash)]
#[serde(default)]
pub struct Store {
    pub list: Vec<Crosshair>,
    pub enabled: bool,
    pub default: Option<String>,
    /// 무기 스크립트 이름 → 크로스헤어 id
    pub weapons: BTreeMap<String, String>,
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
    s.enabled && (s.default.is_some() || !s.weapons.is_empty())
}
pub fn save(tf2: &Tf2, s: &Store) -> Result<()> {
    let id_ok = |i: &str| !i.is_empty() && i.len() < 40 && i.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    for c in &s.list {
        if !id_ok(&c.id) || c.image().is_none() {
            return Err(Error::new("bad_value", "크로스헤어 데이터가 올바르지 않습니다."));
        }
    }
    assets::write_json(&file(tf2), s)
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
        return Ok(());
    }
    let game_time = fs::metadata(tf2.root().join("tf/tf2_misc_dir.vpk")).and_then(|m| m.modified()).ok();
    let mut h = std::hash::DefaultHasher::new();
    // 게임이 업데이트되면 무기 수치가 바뀔 수 있어 다시 만든다.
    (env!("CARGO_PKG_VERSION"), &s, game_time).hash(&mut h);
    let hash = format!("SANDVICH {}", h.finish());
    if fs::read_to_string(&stamp).ok().as_deref() == Some(&hash) {
        return Ok(());
    }
    let vpk = Vpk::open(&tf2.root().join("tf/tf2_misc_dir.vpk"));
    let mut scripts = vec![];
    for name in vpk.iter().flat_map(|v| v.names()) {
        let Some(weapon) = name.strip_prefix("scripts/").and_then(|n| n.strip_suffix(".ctx").or(n.strip_suffix(".txt"))) else { continue };
        let Some(id) = weapon.starts_with("tf_weapon_").then(|| s.weapons.get(weapon).or(s.default.as_ref())).flatten() else { continue };
        let Some(text) = vpk.as_ref().and_then(|v| v.read(name)).and_then(|b| script(b, name.ends_with(".ctx"))) else { continue };
        if let Some(img) = s.list.iter().find(|c| c.id == *id).and_then(|c| c.image()) {
            scripts.push((weapon.to_string(), with_crosshair(&text, id, img.w)));
        }
    }
    if scripts.is_empty() {
        return Err(Error::new("no_weapons", "TF2의 무기 파일을 읽지 못해 크로스헤어를 적용하지 못했습니다."));
    }
    let build = tf2.data().join("crosshair_build");
    if build.exists() {
        fs::remove_dir_all(&build)?;
    }
    // sv_pure 서버에서도 허용되는 경로
    let art = build.join("materials/vgui/replay/thumbnails/sandvich");
    for d in [&build.join("scripts"), &build.join("cfg"), &art] {
        fs::create_dir_all(d)?;
    }
    for (w, t) in scripts {
        fs::write(build.join("scripts").join(w + ".txt"), t)?;
    }
    for c in &s.list {
        let img = c.image().ok_or_else(|| Error::new("bad_value", "크로스헤어 데이터가 손상되었습니다."))?;
        fs::write(art.join(format!("{}.vtf", c.id)), assets::encode_vtf(&img))?;
        fs::write(
            art.join(format!("{}.vmt", c.id)),
            format!("\"UnlitGeneric\"\r\n{{\r\n\t\"$basetexture\" \"vgui/replay/thumbnails/sandvich/{}\"\r\n\t\"$translucent\" \"1\"\r\n\t\"$vertexcolor\" \"1\"\r\n\t\"$vertexalpha\" \"1\"\r\n\t\"$ignorez\" \"1\"\r\n}}\r\n", c.id),
        )?;
    }
    // 게임의 색과 모양 설정이 그림을 덮지 않게 한다. 크기는 32가 원래 크기라
    // 그림 한 칸이 화면 한 픽셀이 된다.
    fs::write(
        build.join("cfg").join(format!("{CFG}.cfg")),
        "crosshair 1\r\ncl_crosshair_file \"\"\r\ncl_crosshair_scale 32\r\ncl_crosshair_red 255\r\ncl_crosshair_green 255\r\ncl_crosshair_blue 255\r\n",
    )?;
    fs::write(build.join("sandvich.txt"), hash)?;
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(tf2.custom())?;
    Ok(fs::rename(build, dir)?)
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
