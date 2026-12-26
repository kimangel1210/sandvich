//! 허드 편집: 적용된 허드를 읽어 미리보기 장면을 만들고, 내 수정을 덧씌운다.
//!
//! 원본 파일은 이름만 바꿔 남기고, 같은 자리에 `#base`로 원본을 부르는 얇은
//! 파일을 둔다. 먼저 나온 값이 이기므로 바꾼 값만 적으면 된다. 되돌리기는
//! 얇은 파일을 지우고 원본 이름을 되돌리는 것이 전부다.
use crate::{
    assets::{self, Folder, GameFiles},
    crosshair,
    custom::{Item, Marker, Tf2},
    kv::{self, Block},
    Error, Result,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    hash::{Hash, Hasher},
    path::PathBuf,
};

/// VGUI는 화면 높이를 480으로 본다.
const H: f32 = 480.;
/// 수정량을 계산하는 기준 폭 (16:9)
const W: f32 = 480. * 16. / 9.;
const LAYOUT: &str = "scripts/hudlayout.res";
const SCHEME: &str = "resource/clientscheme.res";
const MANIFEST: &str = "scripts/hudanimations_manifest.txt";
const JOURNAL: &str = ".sandvich_edit.json";

/// 화면 폭에 대한 1차식 `a * 화면폭 + b`. 비율이 바뀌어도 기준점을 유지한다.
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
pub struct Lin(pub f32, pub f32);
impl Lin {
    fn at(self, w: f32) -> f32 {
        self.0 * w + self.1
    }
    fn plus(self, o: Lin) -> Lin {
        Lin(self.0 + o.0, self.1 + o.1)
    }
    fn times(self, k: f32) -> Lin {
        Lin(self.0 * k, self.1 * k)
    }
}
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Rect {
    pub x: Lin,
    pub y: f32,
    pub w: Lin,
    pub h: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Part {
    pub name: String,
    /// text, image, fill, cross
    pub kind: &'static str,
    #[serde(flatten)]
    pub rect: Rect,
    pub text: String,
    pub align: String,
    pub font: Option<String>,
    pub color: [u8; 4],
    pub image: Option<String>,
    /// 색을 바꾸면 함께 바뀌는 글자
    pub main: bool,
    /// 폭이 화면을 따라가면 크기를 바꾸지 않는다.
    pub fixed: bool,
}
#[derive(Debug, Clone, Default, Serialize)]
pub struct Element {
    pub id: &'static str,
    pub locked: Option<String>,
    /// 크기를 바꿀 때 움직이지 않는 점 (16:9 기준)
    pub pivot: [f32; 2],
    pub parts: Vec<Part>,
    /// 상태별 원래 색
    pub colors: BTreeMap<&'static str, [u8; 4]>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Font {
    pub family: String,
    pub tall: f32,
    pub em: f32,
    pub weight: u32,
    pub file: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct FontChoice {
    pub family: String,
    pub em: f32,
    pub source: &'static str,
    pub file: Option<String>,
}
#[derive(Serialize)]
pub struct Scene {
    pub key: String,
    pub hud: String,
    pub elements: Vec<Element>,
    pub fonts: HashMap<String, Font>,
    pub choices: Vec<FontChoice>,
    pub files: HashMap<String, String>,
    pub tweaks: Tweaks,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Tweak {
    pub dx: f32,
    pub dy: f32,
    pub scale: Option<f32>,
    pub hidden: bool,
    pub font: Option<FontRef>,
    /// normal, bonus, low
    pub colors: BTreeMap<String, [u8; 4]>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FontRef {
    pub family: String,
    pub source: String,
}
/// 편집 요소별 내 수정
pub type Tweaks = BTreeMap<String, Tweak>;

#[derive(Default, Serialize, Deserialize)]
struct Journal {
    hash: u64,
    files: Vec<JournalFile>,
}
#[derive(Serialize, Deserialize)]
struct JournalFile {
    path: String,
    original: Option<String>,
    /// 허드에 없어서 게임 기본 파일을 베껴 온 것. 되돌릴 때 함께 지운다.
    #[serde(default)]
    borrowed: bool,
}

struct Spec {
    id: &'static str,
    layout: &'static str,
    file: &'static str,
    inner: Option<&'static str>,
    tokens: &'static [&'static str],
}
/// 우버 글자는 허드마다 이름이 조금씩 다르다. (#TF_Ubercharge, #TF_UberchargeMinHUD 등)
const UBER: &str = "#tf_ubercharge";
impl Spec {
    fn is_main(&self, text: &str) -> bool {
        self.tokens.iter().any(|t| if *t == UBER { text.starts_with(UBER) } else { *t == text })
    }
}
const SPECS: [Spec; 4] = [
    Spec { id: "health", layout: "HudPlayerStatus", file: "resource/ui/hudplayerhealth.res", inner: Some("HudPlayerHealth"), tokens: &["%health%"] },
    Spec { id: "ammo", layout: "HudWeaponAmmo", file: "resource/ui/hudammoweapons.res", inner: None, tokens: &["%ammo%", "%ammoinreserve%"] },
    Spec { id: "uber", layout: "HudMedicCharge", file: "resource/ui/hudmediccharge.res", inner: None, tokens: &["%charge%", UBER] },
    Spec { id: "damage", layout: "CDamageAccountPanel", file: "resource/ui/huddamageaccount.res", inner: None, tokens: &["%metal%"] },
];

/// 허드를 원본 상태로 읽는다. 이미 덧씌운 파일은 남겨둔 원본으로 바꿔 읽는다.
struct Reader<'a> {
    hud: Folder,
    game: &'a GameFiles,
    edited: HashMap<String, Option<String>>,
}
impl<'a> Reader<'a> {
    fn new(dir: PathBuf, game: &'a GameFiles) -> Self {
        let journal = journal(&dir);
        Self {
            hud: Folder::open(&dir),
            game,
            edited: journal.files.into_iter().map(|f| (f.path.to_lowercase(), f.original)).collect(),
        }
    }
    fn hud_file(&self, p: &str) -> Option<Vec<u8>> {
        match self.edited.get(&p.to_lowercase()) {
            Some(Some(o)) => self.hud.read(o),
            Some(None) => None,
            None => self.hud.read(p),
        }
    }
    fn read(&self, p: &str) -> Option<Vec<u8>> {
        self.hud_file(p).or_else(|| self.game.read(p))
    }
    fn kv(&self, p: &str) -> Option<kv::File> {
        kv::load(&|p| self.read(p), p)
    }
}

fn journal(dir: &std::path::Path) -> Journal {
    fs::read(dir.join(JOURNAL)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn number(s: &str) -> f32 {
    let s = s.trim().trim_start_matches('+');
    let end = s.char_indices().find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || (*i == 0 && *c == '-'))).map_or(s.len(), |(i, _)| i);
    s[..end].parse().unwrap_or(0.)
}

fn position(s: &str, own: Lin, parent: Lin) -> Lin {
    let s = s.trim().to_ascii_lowercase();
    let (base, rest, sign) = match s.chars().next() {
        Some('c') => (parent.times(0.5), &s[1..], 1.),
        Some('r') => (parent, &s[1..], -1.),
        Some('p') => return parent.times(number(&s[1..])),
        _ => (Lin(0., 0.), &s[..], 1.),
    };
    match rest.strip_prefix('s') {
        Some(n) => base.plus(own.times(number(n) * sign)),
        None => base.plus(Lin(0., number(rest) * sign)),
    }
}

fn size(s: &str, parent: Lin) -> Lin {
    let s = s.trim().to_ascii_lowercase();
    match s.chars().next() {
        Some('f') => parent.plus(Lin(0., -number(&s[1..]))),
        Some('p') => parent.times(number(&s[1..])),
        _ => Lin(0., number(&s)),
    }
}

fn rect(b: &Block, parent: &Rect) -> Rect {
    let get = |k| b.text(k).unwrap_or("0");
    let (pw, ph) = (parent.w, Lin(0., parent.h));
    let (mut w, mut h) = (size(get("wide"), pw), size(get("tall"), ph));
    // o1: 다른 쪽 길이에 비례
    if let Some(n) = get("wide").trim().strip_prefix(['o', 'O']) {
        w = h.times(number(n));
    }
    if let Some(n) = get("tall").trim().strip_prefix(['o', 'O']) {
        h = Lin(0., w.at(W) * number(n));
    }
    Rect { x: position(get("xpos"), w, pw), y: position(get("ypos"), h, ph).1, w, h: h.1 }
}

fn shifted(r: &Rect, by: &Rect) -> Rect {
    Rect { x: r.x.plus(by.x), y: r.y + by.y, ..*r }
}

/// 위치를 다시 VGUI 표기로 적는다. 가운데·오른쪽 기준은 유지한다.
fn write_pos(p: Lin) -> String {
    let b = p.1.round() as i32;
    match p.0 {
        a if a == 0. => b.to_string(),
        a if (a - 0.5).abs() < 0.001 => format!("c{b}"),
        a if (a - 1.).abs() < 0.001 => format!("r{}", -b),
        _ => (p.at(W).round() as i32).to_string(),
    }
}

struct Control<'a> {
    name: &'a str,
    block: &'a Block,
    /// 부모 기준
    rel: Rect,
    pinned: bool,
}

fn controls<'a>(file: &'a Block, skip: &[&str], parent: &Rect) -> Vec<Control<'a>> {
    let all: Vec<_> = file.blocks().filter(|(n, _)| !skip.iter().any(|s| s.eq_ignore_ascii_case(n))).collect();
    let mut done: Vec<Control> = vec![];
    // 고정 대상이 뒤에 나올 수도 있어 풀릴 때까지 돈다.
    let mut left = all.clone();
    for last in [false, false, false, true] {
        left.retain(|(name, block)| {
            let mut rel = rect(block, parent);
            let pin = block.text("pin_to_sibling").filter(|p| !p.is_empty());
            if let Some(p) = pin {
                match done.iter().find(|c| c.name.eq_ignore_ascii_case(p)) {
                    Some(s) => {
                        let corner = |k| number(block.text(k).unwrap_or("0")) as i32;
                        let (own, to) = (corner("pin_corner_to_sibling"), corner("pin_to_sibling_corner"));
                        let frac = |c: i32| match c {
                            0 => (0., 0.),
                            1 => (1., 0.),
                            2 => (0., 1.),
                            3 => (1., 1.),
                            4 => (0.5, 0.),
                            5 => (1., 0.5),
                            6 => (0.5, 1.),
                            _ => (0., 0.5),
                        };
                        let ((ox, oy), (tx, ty)) = (frac(own), frac(to));
                        rel.x = rel.x.plus(s.rel.x).plus(s.rel.w.times(tx)).plus(rel.w.times(-ox));
                        rel.y += s.rel.y + s.rel.h * ty - rel.h * oy;
                    }
                    None if !last => return true,
                    None => {}
                }
            }
            done.push(Control { name, block, rel, pinned: pin.is_some() });
            false
        });
    }
    done.sort_by_key(|c| all.iter().position(|(n, _)| *n == c.name));
    done
}

struct Panel {
    /// 부모까지 더한 화면 기준 위치
    rect: Rect,
    file: &'static str,
    key: &'static str,
    /// 옮길 때 이 칸 하나만 옮기면 되는지. 화면을 덮는 칸이면 안의 부품을 옮긴다.
    compact: bool,
    outer: Rect,
}

fn screen() -> Rect {
    Rect { w: Lin(1., 0.), h: H, ..Default::default() }
}

fn panel(spec: &Spec, layout: &Block, file: &Block) -> Option<Panel> {
    let block = layout.block(spec.layout);
    let outer = match (block, spec.inner) {
        (Some(b), _) => rect(b, &screen()),
        (None, Some(_)) => screen(),
        (None, None) => return None,
    };
    let make = |r: Rect, file, key, outer| Panel { rect: r, file, key, compact: r.w.0 == 0. && r.w.1 < W * 0.8 && r.h < H * 0.9, outer };
    if let Some((key, b)) = spec.inner.and_then(|i| Some((i, file.block(i)?))) {
        return Some(make(shifted(&rect(b, &outer), &outer), spec.file, key, outer));
    }
    block?;
    Some(make(outer, LAYOUT, spec.layout, screen()))
}

fn color(scheme: &Block, s: &str) -> Option<[u8; 4]> {
    let raw = scheme.block("Colors").and_then(|c| c.text(s)).unwrap_or(s);
    let n: Vec<u8> = raw.split_whitespace().map_while(|p| p.parse::<f32>().ok()).map(|v| v.clamp(0., 255.) as u8).collect();
    (n.len() >= 3).then(|| [n[0], n[1], n[2], n.get(3).copied().unwrap_or(255)])
}

fn is_shadow(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("shadow") || n.ends_with("ss") || n.ends_with("bg")
}
fn visible(b: &Block) -> bool {
    b.text("visible").is_none_or(|v| v.trim() != "0")
}
/// 평소에는 게임 코드가 감추는 부품
fn situational(name: &str) -> bool {
    let n = name.to_lowercase();
    (n.starts_with("playerstatus") && !n.contains("health"))
        || ["bonus", "maxhealth", "noclip", "lowammo", "resist", "healthcluster", "building", "crosshair"].iter().any(|s| n.contains(s))
        || n.strip_prefix("chargemeter").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
}

/// 게임 코드가 만들고 상태에 따라 켜는 부품. 허드 파일에는 종류나 글이 없을 수 있다.
fn built_in(name: &str) -> Option<(&'static str, &'static str)> {
    let n = name.to_lowercase();
    Some(match n.strip_suffix("shadow").unwrap_or(&n) {
        "ammoinclip" => ("label", "%Ammo%"),
        "ammoinreserve" => ("label", "%AmmoInReserve%"),
        "chargelabel" => ("label", "#TF_UberchargeMinHUD"),
        "chargemeter" => ("progressbar", ""),
        "playerstatushealthvalue" => ("label", "%Health%"),
        "damageaccountvalue" => ("label", "%metal%"),
        _ => return None,
    })
}

/// 글자가 실제로 차지할 만한 자리 (16:9 기준)
fn tight(p: &Part, fonts: &HashMap<String, Font>) -> [f32; 4] {
    let (x, w) = (p.rect.x.at(W), p.rect.w.at(W));
    if p.kind != "text" {
        return [x, p.rect.y, x + w, p.rect.y + p.rect.h];
    }
    let tall = p.font.as_ref().and_then(|f| fonts.get(f)).map_or(12., |f| f.tall);
    let tw = (tall * 0.5 * p.text.trim_matches('%').len().clamp(2, 3) as f32).min(w);
    let th = tall.min(p.rect.h);
    let x0 = if p.align.contains("east") { x + w - tw } else if p.align.contains("west") { x } else { x + (w - tw) / 2. };
    let y0 = if p.align.starts_with("north") { p.rect.y } else if p.align.starts_with("south") { p.rect.y + p.rect.h - th } else { p.rect.y + (p.rect.h - th) / 2. };
    [x0, y0, x0 + tw, y0 + th]
}

struct Loaded {
    layout: Block,
    scheme: Block,
    files: HashMap<&'static str, Block>,
}
fn load(r: &Reader) -> Result<Loaded> {
    let layout = r.kv(LAYOUT).ok_or_else(|| Error::new("locked", "이 허드의 배치 파일을 읽을 수 없습니다."))?.root;
    Ok(Loaded {
        layout,
        scheme: r.kv(SCHEME).map(|f| f.root).unwrap_or_default(),
        files: SPECS.iter().filter_map(|s| Some((s.file, r.kv(s.file)?.root))).collect(),
    })
}

fn font_entries<'a>(scheme: &'a Block, name: &str) -> Option<&'a Block> {
    scheme.block("Fonts")?.block(name)
}

fn font(scheme: &Block, name: &str) -> Option<(String, f32, u32)> {
    let b = font_entries(scheme, name)?;
    let covers = |e: &Block| {
        e.text("yres").is_none_or(|y| {
            let r: Vec<f32> = y.split_whitespace().map(number).collect();
            r.len() == 2 && r[0] <= 1080. && 1080. <= r[1]
        })
    };
    let e = b.blocks().map(|(_, e)| e).find(|e| covers(e)).or_else(|| b.blocks().next().map(|(_, e)| e))?;
    // 해상도를 지정한 글꼴의 크기는 픽셀 단위다.
    let k = if e.text("yres").is_some() { H / 1080. } else { 1. };
    Some((e.text("name")?.into(), number(e.text("tall")?) * k, number(e.text("weight").unwrap_or("400")) as u32))
}

fn active(tf2: &Tf2) -> Result<Item> {
    let hud = tf2.active_hud()?.ok_or_else(|| Error::new("no_hud", "적용된 허드가 없습니다. 허드 탭에서 먼저 하나 적용하세요."))?;
    if hud.is_vpk {
        return Err(Error::new("locked", "VPK로 묶인 허드는 편집할 수 없습니다."));
    }
    Ok(hud)
}
/// TF2 기본 허드를 고칠 때 쓰는 허드. 빈 폴더라서 고친 것 말고는 모두 게임 기본 파일이 쓰인다.
pub const DEFAULT_HUD: &str = "sandvich:default";
const DEFAULT_DIR: &str = "sandvich_default_hud";

/// 기본 허드를 편집할 수 있게 준비한다. 전에 만든 것이 보관되어 있으면 다시 켠다.
pub fn start_default(tf2: &Tf2) -> Result<()> {
    if tf2.active_hud()?.is_some() {
        return Err(Error::new("conflict", "이미 적용된 허드가 있습니다. 기본 허드를 고치려면 먼저 '내 custom'에서 허드를 끄세요."));
    }
    if let Some(old) = tf2.installed(DEFAULT_HUD)? {
        return tf2.enable(&old);
    }
    let new = tf2.staging().join(DEFAULT_DIR);
    if new.exists() {
        fs::remove_dir_all(&new)?;
    }
    fs::create_dir_all(&new)?;
    fs::write(new.join("info.vdf"), format!("\"{DEFAULT_DIR}\"\r\n{{\r\n\t\"name\" \"SANDVICH default HUD\"\r\n\t\"ui_version\" \"3\"\r\n}}\r\n"))?;
    let marker = Marker { hud_id: DEFAULT_HUD.into(), hud_name: "TF2 기본 허드".into(), download_id: String::new(), installed_at: crate::custom::now() };
    tf2.install(&new, DEFAULT_DIR, &marker)
}

fn key(hud: &Item) -> String {
    hud.marker.as_ref().map_or_else(|| format!("folder:{}", hud.name), |m| m.hud_id.clone())
}
fn tweaks_file(tf2: &Tf2) -> PathBuf {
    tf2.data().join("tweaks.json")
}
fn all_tweaks(tf2: &Tf2) -> BTreeMap<String, Tweaks> {
    fs::read(tweaks_file(tf2)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn scene(tf2: &Tf2, game: &GameFiles) -> Result<Scene> {
    let hud = active(tf2)?;
    let r = Reader::new(hud.paths[0].clone(), game);
    let l = load(&r)?;
    let mut files = HashMap::new();
    let mut fonts = HashMap::new();
    let mut choices: Vec<FontChoice> = vec![];

    let mut font_paths: Vec<String> = vec![];
    for (_, v) in l.scheme.block("CustomFontFiles").into_iter().flat_map(|b| &b.0) {
        match v {
            kv::Value::Text(t) => font_paths.push(t.clone()),
            kv::Value::Block(b) => font_paths.extend(b.text("font").map(String::from)),
        }
    }
    font_paths.extend(["tf", "tf2", "tf2build", "tf2secondary", "tf2professor"].map(|n| format!("resource/{n}.ttf")));
    let mut font_files: Vec<(assets::FontMeta, String)> = vec![];
    for p in font_paths {
        let Some((bytes, own)) = kv::normalize(&p).and_then(|p| r.hud_file(&p).map(|b| (b, true)).or_else(|| Some((r.game.read(&p)?, false)))) else { continue };
        let Some(m) = assets::font_meta(&bytes) else { continue };
        if choices.iter().any(|c| c.family == m.names[0]) || files.len() > 60 {
            continue;
        }
        files.insert(p.clone(), assets::data_url("font/ttf", &bytes));
        choices.push(FontChoice { family: m.names[0].clone(), em: m.em, source: if own { "hud" } else { "game" }, file: Some(p.clone()) });
        font_files.push((m, p));
    }
    for (name, bytes) in assets::BUNDLED {
        let m = assets::font_meta(bytes).expect("내장 글꼴");
        files.insert(name.into(), assets::data_url("font/ttf", bytes));
        choices.push(FontChoice { family: m.names[0].clone(), em: m.em, source: "bundled", file: Some(name.into()) });
    }
    let use_font = |fonts: &mut HashMap<String, Font>, name: &str| {
        if let Some((family, tall, weight)) = font(&l.scheme, name) {
            let f = font_files.iter().find(|(m, _)| m.names.iter().any(|n| n.eq_ignore_ascii_case(&family)));
            fonts.entry(name.to_string()).or_insert(Font { family, tall, weight, em: f.map_or(0.85, |f| f.0.em), file: f.map(|f| f.1.clone()) });
        }
    };
    let white = [255; 4];
    let anims = animation_events(&r);
    let mut elements = vec![];
    for spec in &SPECS {
        let mut el = Element { id: spec.id, ..Default::default() };
        let found = l.files.get(spec.file).and_then(|f| Some((f, panel(spec, &l.layout, f)?)));
        if let Some((file, p)) = &found {
            let mut cs = controls(file, &[p.key, spec.layout], &p.rect);
            cs.sort_by_key(|c| (number(c.block.text("zpos").unwrap_or("0")) as i32, !c.name.to_lowercase().contains("bg"), !is_shadow(c.name)));
            for c in cs.iter().filter(|c| (visible(c.block) || c.name.to_lowercase().starts_with("ammoin")) && !situational(c.name)) {
                let b = c.block;
                let class = b.text("ControlName").or(built_in(c.name).map(|b| b.0)).unwrap_or("").to_lowercase();
                let r2 = shifted(&c.rel, &p.rect);
                let (x, w) = (r2.x.at(W), r2.w.at(W));
                if w <= 0. || r2.h <= 0. || x > W || x + w < 0. || r2.y > H || r2.y + r2.h < 0. {
                    continue;
                }
                let mut part = Part {
                    name: c.name.into(),
                    kind: "fill",
                    rect: r2,
                    text: String::new(),
                    align: b.text("textAlignment").unwrap_or("west").to_lowercase(),
                    font: None,
                    color: white,
                    image: None,
                    main: false,
                    fixed: r2.w.0 != 0.,
                };
                let back = ["bgcolor_override", "defaultBgColor_override"].iter().find_map(|k| b.text(k)).and_then(|c| color(&l.scheme, c));
                let label = b.text("labelText").or(built_in(c.name).map(|b| b.1)).unwrap_or("");
                if class.contains("label") && !label.trim().is_empty() {
                    part.kind = "text";
                    part.text = label.into();
                    let low = part.text.to_lowercase();
                    let known = low.starts_with('%') && low.ends_with('%');
                    if (low.starts_with('#') && !spec.is_main(&low)) || (known && low.len() > 1 && !["%health%", "%ammo%", "%ammoinreserve%", "%charge%", "%metal%"].contains(&&*low)) {
                        continue;
                    }
                    part.color = b.text("fgcolor").and_then(|c| color(&l.scheme, c)).unwrap_or(white);
                    part.main = spec.is_main(&low) && !is_shadow(c.name);
                    part.font = b.text("font").map(String::from);
                    part.font.iter().for_each(|f| use_font(&mut fonts, f));
                } else if class.contains("progressbar") {
                    part.color = b.text("fgcolor_override").or(b.text("fgcolor")).and_then(|c| color(&l.scheme, c)).unwrap_or(white);
                } else if class.contains("image") {
                    let tint = b.text("drawcolor").and_then(|c| color(&l.scheme, c));
                    part.color = tint.unwrap_or(white);
                    let name = ["image", "teambg_3", "teambg_2", "teambg_1"].iter().find_map(|k| b.text(k)).filter(|i| !i.is_empty());
                    let img = name.and_then(|i| {
                        let id = format!("img:{}", i.to_lowercase());
                        if !files.contains_key(&id) {
                            let img = assets::material(&|p| r.read(p), &format!("vgui/{i}"))?;
                            if img.w > 2048 || img.h > 2048 {
                                return None;
                            }
                            files.insert(id.clone(), img.data_url()?);
                        }
                        Some(id)
                    });
                    match (img, b.text("fillcolor").and_then(|c| color(&l.scheme, c))) {
                        (Some(i), _) => (part.kind, part.image) = ("image", Some(i)),
                        (None, Some(c)) => part.color = c,
                        _ if c.name.eq_ignore_ascii_case("PlayerStatusHealthImage") => part.kind = "cross",
                        _ => continue,
                    }
                } else {
                    let Some(c) = back.filter(|_| b.text("PaintBackground").is_none_or(|v| v != "0")) else { continue };
                    part.color = c;
                }
                if part.color[3] > 0 {
                    el.parts.push(part);
                }
            }
        }
        let boxes: Vec<_> = el.parts.iter().filter(|p| p.main).map(|p| tight(p, &fonts)).collect();
        if boxes.is_empty() {
            el.parts.clear();
            el.locked = Some("이 허드에서는 이 요소의 구조를 이해하지 못했습니다.".into());
        } else {
            let edge = |i: usize, f: fn(f32, f32) -> f32| boxes.iter().map(|b| b[i]).reduce(f).unwrap();
            el.pivot = [(edge(0, f32::min) + edge(2, f32::max)) / 2., (edge(1, f32::min) + edge(3, f32::max)) / 2.];
            el.colors.insert("normal", el.parts.iter().find(|p| p.main).unwrap().color);
            let mains: Vec<&str> = el.parts.iter().filter(|p| p.main).map(|p| p.name.as_str()).collect();
            for (name, lines) in &anims {
                let Some(state @ ("bonus" | "low")) = state_of(spec.id, name) else { continue };
                let c = lines.iter().find_map(|t| animated_color(t, &mains).and_then(|i| color(&l.scheme, &t[i])));
                if let Some(c) = c {
                    el.colors.entry(state).or_insert(c);
                }
            }
        }
        elements.push(el);
    }
    elements.push(match l.layout.block("HudDeathNotice") {
        Some(b) => {
            let rc = rect(b, &screen());
            let right = b.text("RightJustify").is_none_or(|v| v != "0");
            let line = number(b.text("LineHeight").unwrap_or("16"));
            let gap = number(b.text("LineSpacing").unwrap_or("4"));
            let f = b.text("TextFont").unwrap_or("Default").to_string();
            use_font(&mut fonts, &f);
            let bg = b.text("BaseBackgroundColor").and_then(|c| color(&l.scheme, c)).unwrap_or([46, 43, 42, 220]);
            let x = if right { rc.x.plus(rc.w).plus(Lin(0., -170.)) } else { rc.x };
            let parts = (0..3).map(|i| Part {
                name: format!("row{i}"),
                kind: "kill",
                rect: Rect { x, y: rc.y + i as f32 * (line + gap), w: Lin(0., 170.), h: line },
                text: String::new(),
                align: if right { "east" } else { "west" }.into(),
                font: Some(f.clone()),
                color: bg,
                image: None,
                main: false,
                fixed: false,
            });
            Element { id: "killfeed", pivot: [x.at(W) + if right { 170. } else { 0. }, rc.y], parts: parts.collect(), ..Default::default() }
        }
        None => Element { id: "killfeed", locked: Some("이 허드에는 킬 로그 설정이 없습니다.".into()), ..Default::default() },
    });
    let key = key(&hud);
    let tweaks = all_tweaks(tf2).remove(&key).unwrap_or_default();
    Ok(Scene { hud: hud.marker.map_or(hud.name, |m| m.hud_name), key, elements, fonts, choices, files, tweaks })
}

pub fn save(tf2: &Tf2, key: &str, tweaks: Tweaks) -> Result<()> {
    let ok = |v: f32, max: f32| v.is_finite() && v.abs() <= max;
    if tweaks.values().any(|t| !ok(t.dx, 4000.) || !ok(t.dy, 4000.) || t.scale.is_some_and(|s| !(0.2..=5.).contains(&s))) {
        return Err(Error::new("bad_value", "수정한 값이 범위를 벗어났습니다."));
    }
    if tweaks.values().filter_map(|t| t.font.as_ref()).any(|f| f.family.contains(['"', '\n', '{', '}'])) {
        return Err(Error::new("bad_value", "쓸 수 없는 글꼴 이름입니다."));
    }
    let mut all = all_tweaks(tf2);
    let tweaks: Tweaks = tweaks.into_iter().filter(|(_, t)| *t != Tweak::default()).collect();
    if tweaks.is_empty() {
        all.remove(key);
    } else {
        all.insert(key.into(), tweaks);
    }
    assets::write_json(&tweaks_file(tf2), &all)
}

/// 애니메이션 파일의 이벤트들. 같은 이름은 게임처럼 먼저 나온 것만 쓴다.
fn animation_events(r: &Reader) -> Vec<(String, Vec<Vec<String>>)> {
    let Some(m) = r.kv(MANIFEST) else { return vec![] };
    let (mut out, mut seen): (Vec<(String, Vec<Vec<String>>)>, _) = (vec![], HashSet::new());
    for (k, v) in &m.root.0 {
        let kv::Value::Text(p) = v else { continue };
        if !k.eq_ignore_ascii_case("file") {
            continue;
        }
        let Some(b) = kv::normalize(p).and_then(|p| r.read(&p)) else { continue };
        let text = kv::decode(&b);
        let (mut name, mut lines, mut open) = (String::new(), vec![], false);
        for line in text.lines() {
            let line = line.split("//").next().unwrap_or("");
            let mut words = kv_words(line);
            if !open && words.first().is_some_and(|w| w.eq_ignore_ascii_case("event")) {
                name = words.get(1).cloned().unwrap_or_default();
                words.drain(..words.len().min(2));
            }
            if words.first().is_some_and(|w| w == "{") {
                open = true;
                words.remove(0);
            }
            let close = words.last().is_some_and(|w| w == "}");
            if close {
                words.pop();
            }
            if open && !words.is_empty() {
                lines.push(words);
            }
            if close {
                open = false;
                let lines = std::mem::take(&mut lines);
                if !name.is_empty() && seen.insert(name.to_lowercase()) {
                    out.push((name.clone(), lines));
                }
            }
        }
    }
    out
}

fn kv_words(line: &str) -> Vec<String> {
    let mut out = vec![];
    for (i, chunk) in line.split('"').enumerate() {
        if i % 2 == 1 {
            out.push(chunk.into());
        } else {
            out.extend(chunk.replace('{', " { ").replace('}', " } ").split_whitespace().map(String::from));
        }
    }
    out
}

/// 이벤트가 어느 상태의 색을 정하는지
fn state_of(element: &str, event: &str) -> Option<&'static str> {
    let e = event.to_lowercase();
    let about = |w: &[&str]| w.iter().any(|w| e.contains(w));
    let state = match element {
        "health" if e.contains("health") && e.contains("bonus") => "bonus",
        "health" if e.contains("health") && about(&["dying", "low"]) => "low",
        "ammo" if e.contains("ammo") && about(&["low", "out"]) => "low",
        _ => return None,
    };
    Some(if e.ends_with("stop") { "normal" } else { state })
}

/// `Animate 라벨 FgColor 색 ...` 줄에서 색이 있는 자리
fn animated_color(words: &[String], labels: &[&str]) -> Option<usize> {
    let hit = words.len() > 3
        && words[0].eq_ignore_ascii_case("animate")
        && words[2].eq_ignore_ascii_case("fgcolor")
        && labels.iter().any(|l| l.eq_ignore_ascii_case(&words[1]));
    hit.then_some(3)
}

#[derive(Default)]
struct Plan {
    /// 파일별로 덧씌울 값
    over: BTreeMap<&'static str, Block>,
    animations: String,
    bundled: HashSet<String>,
    skipped: Vec<String>,
}

fn rgba(c: &[u8; 4]) -> String {
    format!("{} {} {} {}", c[0], c[1], c[2], c[3])
}

fn plan(r: &Reader, tweaks: &Tweaks, hide_crosshairs: bool, scene: &Scene) -> Result<Plan> {
    let l = load(r)?;
    let mut p = Plan::default();
    let anims = animation_events(r);
    let mut fonts_made: HashMap<(String, String), String> = HashMap::new();
    for (id, t) in tweaks {
        let Some(el) = scene.elements.iter().find(|e| e.id == id && e.locked.is_none()) else {
            p.skipped.push(id.clone());
            continue;
        };
        let s = t.scale.unwrap_or(1.);
        let mut font_for = |p: &mut Plan, name: &str| -> Option<String> {
            if s == 1. && t.font.is_none() {
                return None;
            }
            if let Some(n) = fonts_made.get(&(id.clone(), name.to_lowercase())) {
                return Some(n.clone());
            }
            let mut f = font_entries(&l.scheme, name)?.clone();
            for (_, v) in &mut f.0 {
                let kv::Value::Block(e) = v else { continue };
                if let Some(tall) = e.text("tall").map(number) {
                    e.set("tall", ((tall * s).round().max(1.) as i32).to_string());
                }
                if let Some(c) = &t.font {
                    e.set("name", c.family.clone());
                }
            }
            let new = format!("Sandvich_{id}_{}", fonts_made.len());
            *p.over.entry(SCHEME).or_default().block_mut("Fonts").block_mut(&new) = f;
            fonts_made.insert((id.clone(), name.to_lowercase()), new.clone());
            Some(new)
        };
        if let Some(f) = t.font.as_ref().filter(|f| f.source == "bundled") {
            p.bundled.insert(f.family.clone());
        }
        if id == "killfeed" {
            let b = l.layout.block("HudDeathNotice").expect("잠기지 않은 요소");
            let rc = rect(b, &screen());
            let line = number(b.text("LineHeight").unwrap_or("16"));
            let icon = number(b.text("IconScale").unwrap_or("0.35"));
            let font = font_for(&mut p, b.text("TextFont").unwrap_or("Default"));
            let o = p.over.entry(LAYOUT).or_default().block_mut("HudDeathNotice");
            o.set("xpos", write_pos(rc.x.plus(Lin(0., t.dx))));
            o.set("ypos", if t.hidden { "9999".into() } else { ((rc.y + t.dy).round() as i32).to_string() });
            if s != 1. {
                o.set("LineHeight", ((line * s).round() as i32).to_string());
                o.set("IconScale", format!("{:.3}", icon * s));
            }
            if let Some(f) = font {
                o.set("TextFont", f);
            }
            continue;
        }
        let spec = SPECS.iter().find(|s| s.id == id).expect("장면에 있는 요소");
        let file = &l.files[spec.file];
        let pn = panel(spec, &l.layout, file).expect("잠기지 않은 요소");
        let [cx, cy] = el.pivot;
        // 기준점에서 s배 하고 옮긴다. 16:9에서 계산하되 기준(왼쪽·가운데·오른쪽)은 유지한다.
        let move_x = |x: Lin| Lin(x.0, cx + s * (x.at(W) - cx) + t.dx - x.0 * W);
        let move_y = |y: f32| cy + s * (y - cy) + t.dy;
        let int = |v: f32| (v.round() as i32).to_string();
        if pn.compact {
            let o = p.over.entry(pn.file).or_default().block_mut(pn.key);
            let x = move_x(pn.rect.x);
            o.set("xpos", if t.hidden { "9999".into() } else { write_pos(Lin(x.0 - pn.outer.x.0, x.1 - pn.outer.x.1)) });
            o.set("ypos", int(move_y(pn.rect.y) - pn.outer.y));
            if s != 1. {
                o.set("wide", int(pn.rect.w.1 * s));
                o.set("tall", int(pn.rect.h * s));
            }
        }
        let mains: HashSet<&str> = el.parts.iter().filter(|p| p.main).map(|p| p.name.as_str()).collect();
        for c in controls(file, &[pn.key, spec.layout], &pn.rect) {
            let mut o = Block::default();
            let abs = shifted(&c.rel, &pn.rect);
            let fixed = c.rel.w.0 != 0.;
            if pn.compact {
                if s != 1. && c.pinned {
                    o.set("xpos", int(number(c.block.text("xpos").unwrap_or("0")) * s));
                    o.set("ypos", int(number(c.block.text("ypos").unwrap_or("0")) * s));
                } else if s != 1. {
                    o.set("xpos", int(c.rel.x.1 * s));
                    o.set("ypos", int(c.rel.y * s));
                }
            } else if t.hidden {
                o.set("xpos", "9999");
            } else if !c.pinned {
                let x = if fixed { abs.x.plus(Lin(0., t.dx)) } else { move_x(abs.x) };
                o.set("xpos", write_pos(Lin(x.0 - pn.rect.x.0, x.1 - pn.rect.x.1)));
                o.set("ypos", int(move_y(abs.y) - pn.rect.y));
            }
            if s != 1. {
                if !fixed {
                    o.set("wide", int(c.rel.w.1 * s));
                }
                o.set("tall", int(c.rel.h * s));
            }
            if let Some(f) = c.block.text("font").and_then(|f| font_for(&mut p, f)) {
                o.set("font", f);
            }
            if let Some(col) = t.colors.get("normal").filter(|_| mains.contains(c.name)) {
                o.set("fgcolor", rgba(col));
                o.set("fgcolor_override", rgba(col));
            }
            if !o.0.is_empty() {
                *p.over.entry(spec.file).or_default().block_mut(c.name) = o;
            }
        }
        if id == "damage" {
            if let Some(col) = t.colors.get("normal") {
                let o = p.over.entry(LAYOUT).or_default().block_mut(spec.layout);
                o.set("NegativeColor", rgba(col));
            }
        }
        // 게임 중에는 애니메이션이 색을 바꾸므로 같은 이벤트를 내 색으로 먼저 정의한다.
        let mains: Vec<&str> = mains.into_iter().collect();
        for (name, lines) in &anims {
            let Some(col) = state_of(id, name).and_then(|st| t.colors.get(st)) else { continue };
            if !lines.iter().any(|w| animated_color(w, &mains).is_some()) {
                continue;
            }
            p.animations.push_str(&format!("event {name}\r\n{{\r\n"));
            for w in lines {
                let mut w = w.clone();
                if let Some(i) = animated_color(&w, &mains) {
                    w[i] = rgba(col);
                }
                let w: Vec<String> = w.into_iter().map(|w| if w.contains(' ') || w.is_empty() { format!("\"{w}\"") } else { w }).collect();
                p.animations.push_str(&format!("\t{}\r\n", w.join(" ")));
            }
            p.animations.push_str("}\r\n");
        }
    }
    if hide_crosshairs {
        // 허드에 같은 파일이 있으면 크로스헤어 모드의 것이 가려지므로 허드 것에도 끼운다.
        if r.hud_file(crosshair::TEXTURES).is_some() {
            p.over.entry(crosshair::TEXTURES).or_default().block_mut("TextureData");
        }
        for (name, b) in l.layout.blocks() {
            let n = name.to_lowercase();
            let class = b.text("ControlName").unwrap_or("").to_lowercase();
            let drawn = class.contains("label") || class.contains("image");
            if drawn && visible(b) && (n.contains("crosshair") || n.contains("xhair")) {
                let o = p.over.entry(LAYOUT).or_default().block_mut(name);
                o.set("visible", "0");
                o.set("enabled", "0");
            }
        }
    }
    // cl_hud_minmode를 켜면 `이름_minmode` 값이 대신 쓰인다. 고친 값은 거기서도 같게 한다.
    for (file, over) in &mut p.over {
        let Some(original) = r.kv(file) else { continue };
        for (name, v) in &mut over.0 {
            let (kv::Value::Block(o), Some(b)) = (v, original.root.block(name)) else { continue };
            let more: Vec<_> = o.0.iter().filter_map(|(k, v)| Some((format!("{k}_minmode"), v.clone())).filter(|(m, _)| b.text(m).is_some())).collect();
            o.0.extend(more);
        }
    }
    Ok(p)
}

fn revert(dir: &std::path::Path) -> Result<()> {
    let j = journal(dir);
    for f in &j.files {
        let path = dir.join(&f.path);
        match &f.original {
            Some(o) if f.borrowed => {
                for p in [dir.join(o), path] {
                    if p.exists() {
                        fs::remove_file(p)?;
                    }
                }
            }
            Some(o) => {
                let o = dir.join(o);
                // 중간에 끊겼다면 원본이 아직 제자리에 있을 수 있다.
                if o.exists() {
                    if path.exists() {
                        fs::remove_file(&path)?;
                    }
                    fs::rename(o, path)?;
                }
            }
            None if path.exists() => fs::remove_file(path)?,
            None => {}
        }
    }
    let p = dir.join(JOURNAL);
    if p.exists() {
        fs::remove_file(p)?;
    }
    Ok(())
}

fn with_suffix(p: &str) -> String {
    let (stem, ext) = p.rsplit_once('.').unwrap_or((p, "res"));
    format!("{stem}_sandvich_original.{ext}")
}

/// 적용된 허드를 저장된 내 수정과 맞춘다. 바뀐 게 없으면 아무것도 하지 않는다.
/// 적용하지 못한 편집 요소를 돌려준다.
pub fn sync(tf2: &Tf2, hide_crosshairs: bool) -> Result<Vec<String>> {
    let Some(hud) = tf2.active_hud()?.filter(|h| !h.is_vpk) else { return Ok(vec![]) };
    let dir = hud.paths[0].clone();
    let tweaks = all_tweaks(tf2).remove(&key(&hud)).unwrap_or_default();
    let nothing = tweaks.is_empty() && !hide_crosshairs;
    let mut h = std::hash::DefaultHasher::new();
    // 게임이 업데이트되면 바탕이 된 기본 파일도 바뀌었을 수 있다.
    fs::metadata(tf2.root().join("tf/tf2_misc_dir.vpk")).and_then(|m| m.modified()).ok().hash(&mut h);
    (crate::update::version(), hide_crosshairs, serde_json::to_string(&tweaks).unwrap_or_default()).hash(&mut h);
    let hash = h.finish() >> 11; // JSON 숫자로 안전한 범위
    let now = journal(&dir);
    if (nothing && now.files.is_empty()) || (!nothing && now.hash == hash) {
        return Ok(vec![]);
    }
    revert(&dir)?;
    if nothing {
        return Ok(vec![]);
    }
    let game = GameFiles::open(tf2);
    let scene = scene(tf2, &game)?;
    let r = Reader::new(dir.clone(), &game);
    let mut p = plan(&r, &tweaks, hide_crosshairs, &scene)?;
    for (i, (file, bytes)) in assets::BUNDLED.iter().enumerate() {
        let family = &assets::font_meta(bytes).expect("내장 글꼴").names[0];
        if p.bundled.contains(family) {
            let b = p.over.entry(SCHEME).or_default().block_mut("CustomFontFiles").block_mut(&(900 + i).to_string());
            b.set("font", format!("resource/sandvich/{file}"));
            b.set("name", family.clone());
        }
    }

    // (파일, 새 내용, 남길 원본)
    let mut writes: Vec<(String, Vec<u8>, Option<Vec<u8>>)> = vec![];
    for (file, over) in &p.over {
        let original = r.read(file);
        let name = r.kv(file).map(|f| f.name).filter(|n| !n.is_empty()).unwrap_or_else(|| (*file).into());
        let mut text = String::from("// SANDVICH가 만든 파일입니다. 원본은 아래 파일에 그대로 있습니다.\r\n");
        if *file == crosshair::TEXTURES {
            // 이 파일은 tf/custom/<허드>/scripts에 있다.
            text.push_str(&format!("#base \"../../../cfg/{}\"\r\n", crosshair::LIVE_FILE));
        }
        if original.is_some() {
            text.push_str(&format!("#base \"{}\"\r\n", with_suffix(file.rsplit('/').next().unwrap())));
        }
        text.push_str(&format!("\"{name}\"\r\n{{\r\n"));
        over.write(1, &mut text);
        text.push_str("}\r\n");
        writes.push((file.to_string(), text.into_bytes(), original));
    }
    if !p.animations.is_empty() {
        if let Some((original, m)) = r.read(MANIFEST).zip(r.kv(MANIFEST)) {
            let mut b = Block(vec![("file".into(), kv::Value::Text("scripts/sandvich_hudanimations.txt".into()))]);
            b.0.extend(m.root.0);
            let mut text = format!("\"{}\"\r\n{{\r\n", if m.name.is_empty() { "hudanimations_manifest" } else { &m.name });
            b.write(1, &mut text);
            text.push_str("}\r\n");
            writes.push((MANIFEST.into(), text.into_bytes(), Some(original)));
            writes.push(("scripts/sandvich_hudanimations.txt".into(), p.animations.into_bytes(), None));
        }
    }
    for (file, bytes) in assets::BUNDLED {
        if p.bundled.contains(&assets::font_meta(bytes).expect("내장 글꼴").names[0]) {
            writes.push((format!("resource/sandvich/{file}"), bytes.to_vec(), None));
        }
    }
    let actual = |f: &str| {
        r.hud.files.get(&f.to_lowercase()).and_then(|p| p.strip_prefix(&dir).ok()).map_or(f.to_string(), |p| p.to_string_lossy().replace('\\', "/"))
    };
    let j = Journal {
        hash,
        files: writes
            .iter()
            .map(|(f, _, o)| {
                let path = actual(f);
                JournalFile { original: o.is_some().then(|| with_suffix(&path)), borrowed: !dir.join(&path).exists(), path }
            })
            .collect(),
    };
    // 기록을 먼저 남겨야 도중에 꺼져도 되돌릴 수 있다.
    assets::write_json(&dir.join(JOURNAL), &Journal { hash: 0, files: j.files })?;
    let j = journal(&dir);
    let result = (|| -> Result<()> {
        for ((_, bytes, original), f) in writes.iter().zip(&j.files) {
            let path = dir.join(&f.path);
            fs::create_dir_all(path.parent().unwrap())?;
            if let (Some(o), Some(data)) = (&f.original, original) {
                match path.exists() {
                    true => fs::rename(&path, dir.join(o))?,
                    false => fs::write(dir.join(o), data)?, // 게임 기본 파일을 바탕으로 쓴다
                }
            }
            fs::write(path, bytes)?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        revert(&dir)?;
        return Err(e);
    }
    assets::write_json(&dir.join(JOURNAL), &Journal { hash, files: j.files })?;
    Ok(p.skipped)
}
