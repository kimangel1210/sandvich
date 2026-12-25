//! 허드 폴더와 게임 VPK에서 파일을 찾고, 이미지와 글꼴을 화면에 쓸 수 있게 바꾼다.
use crate::{custom::Tf2, kv, Error, Result};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

struct Entry {
    archive: u16,
    offset: u64,
    len: usize,
    preload: Vec<u8>,
}
pub struct Vpk {
    path: PathBuf,
    data_start: u64,
    files: HashMap<String, Entry>,
}

impl Vpk {
    pub fn open(path: &Path) -> Option<Self> {
        let mut f = fs::File::open(path).ok()?;
        let mut h = [0u8; 12];
        f.read_exact(&mut h).ok()?;
        let u32_at = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
        if u32_at(0) != 0x55aa1234 {
            return None;
        }
        let head = if u32_at(4) == 2 { 28 } else { 12 };
        f.seek(SeekFrom::Start(head)).ok()?;
        let mut t = vec![];
        f.take(u32_at(8).min(128 << 20) as u64).read_to_end(&mut t).ok()?;
        let data_start = head + u32_at(8) as u64;
        let (mut at, mut files) = (0, HashMap::new());
        let word = |t: &[u8], at: &mut usize| -> Option<String> {
            let n = t.get(*at..)?.iter().position(|b| *b == 0)?;
            let s = String::from_utf8_lossy(&t[*at..*at + n]).to_lowercase();
            *at += n + 1;
            Some(s)
        };
        loop {
            let ext = word(&t, &mut at)?;
            if ext.is_empty() {
                break;
            }
            loop {
                let dir = word(&t, &mut at)?;
                if dir.is_empty() {
                    break;
                }
                loop {
                    let name = word(&t, &mut at)?;
                    if name.is_empty() {
                        break;
                    }
                    let e = t.get(at..at + 18)?;
                    let u16_at = |i: usize| u16::from_le_bytes([e[i], e[i + 1]]);
                    let long = |i: usize| u32::from_le_bytes(e[i..i + 4].try_into().unwrap());
                    let pre = u16_at(4) as usize;
                    let entry = Entry {
                        archive: u16_at(6),
                        offset: long(8) as u64,
                        len: long(12) as usize,
                        preload: t.get(at + 18..at + 18 + pre)?.to_vec(),
                    };
                    at += 18 + pre;
                    let full = if dir == " " { format!("{name}.{ext}") } else { format!("{dir}/{name}.{ext}") };
                    files.insert(full, entry);
                }
            }
        }
        Some(Self { path: path.into(), data_start, files })
    }
    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.files.keys()
    }
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let e = self.files.get(&name.to_lowercase())?;
        let mut out = e.preload.clone();
        if e.len > 0 {
            let (path, base) = if e.archive == 0x7fff {
                (self.path.clone(), self.data_start)
            } else {
                let s = self.path.to_string_lossy();
                (PathBuf::from(format!("{}_{:03}.vpk", s.strip_suffix("_dir.vpk")?, e.archive)), 0)
            };
            let mut f = fs::File::open(path).ok()?;
            f.seek(SeekFrom::Start(base + e.offset)).ok()?;
            f.take(e.len.min(64 << 20) as u64).read_to_end(&mut out).ok()?;
        }
        Some(out)
    }
}

/// 폴더 하나의 파일 목록. 대소문자를 가리지 않는다.
pub struct Folder {
    pub dir: PathBuf,
    pub files: HashMap<String, PathBuf>,
}
impl Folder {
    pub fn open(dir: &Path) -> Self {
        let (mut files, mut queue) = (HashMap::new(), vec![(dir.to_path_buf(), String::new(), 0)]);
        while let Some((d, prefix, depth)) = queue.pop() {
            for e in fs::read_dir(d).into_iter().flatten().flatten() {
                let rel = format!("{prefix}{}", e.file_name().to_string_lossy());
                match e.file_type() {
                    Ok(t) if t.is_dir() && depth < 16 => queue.push((e.path(), rel + "/", depth + 1)),
                    Ok(t) if t.is_file() => drop(files.insert(rel.to_lowercase(), e.path())),
                    _ => {}
                }
            }
        }
        Self { dir: dir.into(), files }
    }
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(self.files.get(&name.to_lowercase())?).ok()
    }
}

/// 게임 기본 파일
pub struct GameFiles {
    vpks: Vec<Vpk>,
    tf: PathBuf,
}
impl GameFiles {
    pub fn open(tf2: &Tf2) -> Self {
        let r = tf2.root();
        let names = ["tf/tf2_misc_dir.vpk", "tf/tf2_textures_dir.vpk", "hl2/hl2_misc_dir.vpk", "hl2/hl2_textures_dir.vpk", "platform/platform_misc_dir.vpk"];
        Self { vpks: names.iter().filter_map(|n| Vpk::open(&r.join(n))).collect(), tf: r.join("tf") }
    }
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let name = kv::normalize(name)?;
        self.vpks.iter().find_map(|v| v.read(&name)).or_else(|| fs::read(self.tf.join(&name)).ok())
    }
}

pub struct Image {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn data_url(&self) -> Option<String> {
        use base64::Engine;
        let mut out = vec![];
        let mut e = png::Encoder::new(&mut out, self.w as u32, self.h as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().ok()?.write_image_data(&self.rgba).ok()?;
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out)))
    }
}

/// VTF의 가장 큰 이미지를 푼다. 가장 큰 밉맵은 항상 파일 끝에 있다.
pub fn decode_vtf(b: &[u8]) -> Option<Image> {
    if b.get(..4)? != b"VTF\0" || b.len() < 64 {
        return None;
    }
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
    let (w, h, frames) = (u16_at(16), u16_at(18), u16_at(24).max(1));
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let format = u32::from_le_bytes(b[52..56].try_into().ok()?);
    let blocks = w.div_ceil(4) * h.div_ceil(4);
    let size = match format {
        13 | 20 => blocks * 8,
        14 | 15 => blocks * 16,
        0 | 1 | 11 | 12 | 16 => w * h * 4,
        2 | 3 => w * h * 3,
        6 => w * h * 2,
        5 | 8 => w * h,
        _ => return None,
    };
    let start = b.len().checked_sub(size.checked_mul(frames)?)?;
    let d = &b[start..start + size];
    let mut rgba = vec![0u8; w * h * 4];
    if matches!(format, 13 | 14 | 15 | 20) {
        dxt(d, w, h, format, &mut rgba);
    } else {
        for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
            let p = |n: usize, k: usize| d[i * n + k];
            px.copy_from_slice(&match format {
                0 => [p(4, 0), p(4, 1), p(4, 2), p(4, 3)],
                1 => [p(4, 3), p(4, 2), p(4, 1), p(4, 0)],
                11 => [p(4, 1), p(4, 2), p(4, 3), p(4, 0)],
                12 => [p(4, 2), p(4, 1), p(4, 0), p(4, 3)],
                16 => [p(4, 2), p(4, 1), p(4, 0), 255],
                2 => [p(3, 0), p(3, 1), p(3, 2), 255],
                3 => [p(3, 2), p(3, 1), p(3, 0), 255],
                6 => [p(2, 0), p(2, 0), p(2, 0), p(2, 1)],
                5 => [p(1, 0), p(1, 0), p(1, 0), 255],
                _ => [255, 255, 255, p(1, 0)],
            });
        }
    }
    Some(Image { w, h, rgba })
}

fn dxt(d: &[u8], w: usize, h: usize, format: u32, out: &mut [u8]) {
    let n = if matches!(format, 13 | 20) { 8 } else { 16 };
    for (i, b) in d.chunks_exact(n).enumerate() {
        let (bx, by) = ((i % w.div_ceil(4)) * 4, (i / w.div_ceil(4)) * 4);
        let c = &b[n - 8..];
        let (c0, c1) = (u16::from_le_bytes([c[0], c[1]]), u16::from_le_bytes([c[2], c[3]]));
        let rgb = |c: u16| [((c >> 11) as u32 * 255 / 31), ((c >> 5 & 63) as u32 * 255 / 63), ((c & 31) as u32 * 255 / 31)];
        let (a, z) = (rgb(c0), rgb(c1));
        let mix = |x: u32, y: u32| std::array::from_fn::<u32, 3, _>(|k| (a[k] * x + z[k] * y) / (x + y));
        let punch = n == 8 && c0 <= c1;
        let colors = [a, z, if punch { mix(1, 1) } else { mix(2, 1) }, if punch { [0; 3] } else { mix(1, 2) }];
        let bits = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
        let (a0, a1) = (b[0] as u32, b[1] as u32);
        let abits = (2..8).fold(0u64, |s, k| s | (b.get(k).copied().unwrap_or(0) as u64) << (8 * (k - 2)));
        for p in 0..16 {
            let (x, y) = (bx + p % 4, by + p / 4);
            if x >= w || y >= h {
                continue;
            }
            let k = (bits >> (2 * p) & 3) as usize;
            let alpha = match format {
                15 => match ((abits >> (3 * p) & 7) as u32, a0 > a1) {
                    (0, _) => a0,
                    (1, _) => a1,
                    (k, true) => ((8 - k) * a0 + (k - 1) * a1) / 7,
                    (6, false) => 0,
                    (7, false) => 255,
                    (k, false) => ((6 - k) * a0 + (k - 1) * a1) / 5,
                },
                14 => (b[p / 2] as u32 >> (4 * (p % 2)) & 15) * 17,
                _ if punch && k == 3 => 0,
                _ => 255,
            };
            let o = (y * w + x) * 4;
            out[o..o + 4].copy_from_slice(&[colors[k][0] as u8, colors[k][1] as u8, colors[k][2] as u8, alpha as u8]);
        }
    }
}

/// 압축하지 않은 VTF 7.2
pub fn encode_vtf(img: &Image) -> Vec<u8> {
    let mut v = b"VTF\0".to_vec();
    v.extend([7u32, 2, 80].iter().flat_map(|n| n.to_le_bytes()));
    v.extend([img.w as u16, img.h as u16].iter().flat_map(|n| n.to_le_bytes()));
    v.extend((0x4u32 | 0x8 | 0x100 | 0x200 | 0x2000).to_le_bytes()); // 가장자리 고정, 밉맵 없음, 8비트 알파
    v.extend([1u16, 0].iter().flat_map(|n| n.to_le_bytes()));
    v.extend([0u8; 4]);
    v.extend([1f32; 3].iter().flat_map(|n| n.to_le_bytes()));
    v.extend([0u8; 4]);
    v.extend(1f32.to_le_bytes());
    v.extend(12u32.to_le_bytes()); // BGRA8888
    v.push(1);
    v.extend(u32::MAX.to_le_bytes());
    v.extend([0, 0]);
    v.extend(1u16.to_le_bytes());
    v.resize(80, 0);
    v.extend(img.rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
    v
}

/// 머티리얼이나 텍스처 이름으로 이미지를 찾는다.
pub fn material(read: &dyn Fn(&str) -> Option<Vec<u8>>, path: &str) -> Option<Image> {
    let path = kv::normalize(&format!("materials/{path}"))?;
    let base = read(&format!("{path}.vmt")).and_then(|b| {
        let (top, _) = kv::parse(&kv::decode(&b));
        let t = top.blocks().next()?.1.text("$basetexture")?.trim_end_matches(".vtf").to_string();
        kv::normalize(&format!("materials/{t}"))
    });
    decode_vtf(&read(&format!("{}.vtf", base.unwrap_or(path)))?)
}

pub struct FontMeta {
    /// 게임이 쓰는 이름들 (패밀리, 전체 이름)
    pub names: Vec<String>,
    /// 글자 높이(윈도우 셀) 1에 해당하는 em 크기
    pub em: f32,
}

pub fn font_meta(b: &[u8]) -> Option<FontMeta> {
    let u16_at = |i: usize| Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as usize);
    let u32_at = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    let start = if b.get(..4)? == b"ttcf" { u32_at(12)? } else { 0 };
    let table = |tag: &[u8]| (0..u16_at(start + 4)?).map(|i| start + 12 + i * 16).find(|o| b.get(*o..o + 4) == Some(tag)).and_then(|o| u32_at(o + 8));
    let upm = u16_at(table(b"head")? + 18)? as f32;
    let os2 = table(b"OS/2")?;
    let cell = (u16_at(os2 + 74)? + u16_at(os2 + 76)?) as f32;
    let name = table(b"name")?;
    let strings = name + u16_at(name + 4)?;
    let mut names: Vec<String> = vec![];
    for i in 0..u16_at(name + 2)? {
        let r = name + 6 + i * 12;
        let (platform, id) = (u16_at(r)?, u16_at(r + 6)?);
        if !matches!(id, 1 | 4) {
            continue;
        }
        let from = strings + u16_at(r + 10)?;
        let Some(raw) = b.get(from..from + u16_at(r + 8)?) else { continue };
        let s = if platform == 1 {
            raw.iter().map(|c| *c as char).collect()
        } else {
            String::from_utf16_lossy(&raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>())
        };
        if !s.is_empty() && !names.contains(&s) {
            names.push(s);
        }
    }
    (!names.is_empty()).then_some(FontMeta { names, em: if cell > 0. { upm / cell } else { 0.8 } })
}

/// 앱에 넣어둔 무료 글꼴 (SIL OFL)
pub static BUNDLED: [(&str, &[u8]); 5] = [
    ("BebasNeue.ttf", include_bytes!("../fonts/BebasNeue_400Regular.ttf")),
    ("BlackOpsOne.ttf", include_bytes!("../fonts/BlackOpsOne_400Regular.ttf")),
    ("RussoOne.ttf", include_bytes!("../fonts/RussoOne_400Regular.ttf")),
    ("Oswald-Bold.ttf", include_bytes!("../fonts/Oswald_700Bold.ttf")),
    ("Rubik-ExtraBold.ttf", include_bytes!("../fonts/Rubik_800ExtraBold.ttf")),
];

/// 이 PC에 설치된 글꼴 이름과 em 비율
pub fn installed_fonts() -> Vec<(String, f32)> {
    let mut dirs: Vec<PathBuf> = vec![];
    if let Some(w) = std::env::var_os("WINDIR") {
        dirs.push(Path::new(&w).join("Fonts"));
    }
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(Path::new(&l).join("Microsoft/Windows/Fonts"));
    }
    let mut out: Vec<(String, f32)> = dirs
        .iter()
        .flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten())
        .filter(|e| matches!(e.path().extension().and_then(|x| x.to_str()).map(str::to_lowercase).as_deref(), Some("ttf" | "otf" | "ttc")))
        .filter_map(|e| font_meta(&fs::read(e.path()).ok()?))
        .filter_map(|m| Some((m.names.first()?.clone(), m.em)))
        .collect();
    out.sort_by_key(|f| f.0.to_lowercase());
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

pub fn data_url(mime: &str, b: &[u8]) -> String {
    use base64::Engine;
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(b))
}

pub fn write_json<T: serde::Serialize>(path: &Path, v: &T) -> Result<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d)?;
    }
    // 쓰다가 꺼져도 예전 내용이 남도록 새 파일로 바꿔치기한다.
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(v).map_err(|e| Error::new("io", e.to_string()))?)?;
    Ok(fs::rename(tmp, path)?)
}
