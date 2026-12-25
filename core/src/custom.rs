//! 커스텀 폴더와 보관 폴더. 모든 변경은 실패하면 되돌린다.
//!
//! 보관 폴더는 TF2 폴더 안(`tf/sandvich`)에 둔다. 같은 드라이브여야 이동이
//! 원자적이고, TF2는 `tf/custom` 바로 아래만 읽으므로 게임에 영향이 없다.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MARKER: &str = ".sandvich.json";

/// 앱이 설치한 허드 폴더에 남기는 표식.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Marker {
    pub hud_id: String,
    pub hud_name: String,
    pub download_id: String,
    pub installed_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub is_hud: bool,
    pub is_vpk: bool,
    pub enabled: bool,
    pub bytes: u64,
    pub marker: Option<Marker>,
    /// TF2는 ui_version이 3이 아닌 허드를 거부한다.
    pub outdated: bool,
    /// 함께 움직여야 하는 파일들 (분할 VPK는 여러 개)
    #[serde(skip)]
    pub paths: Vec<PathBuf>,
}

pub struct Tf2 {
    root: PathBuf,
}

/// 왜 아닌지 알 수 있게, 확인한 위치와 거기 있던 것을 함께 알린다.
fn not_tf2(dir: &Path) -> String {
    let seen = match fs::read_dir(dir) {
        Ok(d) => {
            let mut n: Vec<String> = d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            n.sort();
            n.truncate(8);
            if n.is_empty() { "폴더가 비어 있습니다.".into() } else { format!("폴더 안에 있는 것: {}", n.join(", ")) }
        }
        Err(e) => format!("폴더를 열 수 없습니다: {e}"),
    };
    format!("여기에서 Team Fortress 2를 찾지 못했습니다.\n{}\n{seen}\n\nSteam에서 TF2를 우클릭 → 관리 → 로컬 파일 보기를 누르면 열리는 폴더를 골라주세요.", dir.display())
}

impl Tf2 {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        // 파일 하나가 없거나 막혀 있어도 알아보도록 여러 흔적 중 하나만 있으면 된다.
        let marks = ["tf/gameinfo.txt", "tf/tf2_misc_dir.vpk", "tf/tf2_textures_dir.vpk", "tf_win64.exe", "tf.exe"];
        if root.join("tf").is_dir() && marks.iter().any(|m| root.join(m).exists()) {
            return Ok(Self { root });
        }
        Err(Error::new("not_tf2", not_tf2(&root)))
    }

    /// 사용자가 고른 폴더에서 찾는다. `tf`나 `common`, Steam 라이브러리처럼
    /// 조금 위나 아래를 골라도 알아본다.
    pub fn locate(picked: &Path) -> Result<Self> {
        let below = ["", "Team Fortress 2", "common/Team Fortress 2", "steamapps/common/Team Fortress 2", "SteamLibrary/steamapps/common/Team Fortress 2", "Steam/steamapps/common/Team Fortress 2"];
        let up = picked.ancestors().take(4).filter_map(|a| Self::open(a).ok()).next();
        up.or_else(|| below.iter().find_map(|b| Self::open(picked.join(b)).ok()))
            .map(|t| Self { root: t.root.components().collect() })
            .ok_or_else(|| Error::new("not_tf2", not_tf2(picked)))
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn custom(&self) -> PathBuf {
        self.root.join("tf").join("custom")
    }
    /// 앱이 쓰는 폴더. 게임은 읽지 않는다.
    pub fn data(&self) -> PathBuf {
        self.root.join("tf").join("sandvich")
    }
    fn stash_dir(&self) -> PathBuf {
        self.data().join("stash")
    }
    pub fn staging(&self) -> PathBuf {
        self.data().join("staging")
    }
    pub fn active_hud(&self) -> Result<Option<Item>> {
        Ok(scan(&self.custom(), "on", true)?.into_iter().find(|i| i.is_hud))
    }

    pub fn list(&self) -> Result<Vec<Item>> {
        let mut items = scan(&self.custom(), "on", true)?;
        for key in read_dir(&self.stash_dir())? {
            if key.is_dir() {
                items.extend(scan(&key, &format!("off/{}", file_name(&key)), false)?);
            }
        }
        items.sort_by_key(|i| (!i.is_hud, !i.enabled, i.name.to_lowercase()));
        Ok(items)
    }

    pub fn item(&self, id: &str) -> Result<Item> {
        self.list()?
            .into_iter()
            .find(|i| i.id == id)
            .ok_or_else(|| Error::new("gone", "항목을 찾을 수 없습니다. 목록을 새로고침하세요."))
    }

    /// 이 허드의 설치본. 적용된 것을 우선하고, 없으면 가장 최근에 받은 보관본.
    pub fn installed(&self, hud_id: &str) -> Result<Option<Item>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|i| i.is_hud && i.marker.as_ref().is_some_and(|m| m.hud_id == hud_id))
            .max_by_key(|i| (i.enabled, i.marker.as_ref().map(|m| m.installed_at))))
    }

    pub fn disable(&self, item: &Item) -> Result<()> {
        self.transaction(|t| self.stash(t, item))
    }

    /// 보관된 항목을 켠다. 허드라면 이미 적용된 허드를 먼저 보관한다.
    pub fn enable(&self, item: &Item) -> Result<()> {
        if item.enabled {
            return Ok(());
        }
        self.transaction(|t| {
            if item.is_hud {
                self.stash_active_huds(t)?;
            }
            for p in &item.paths {
                self.place(t, p, &file_name(p))?;
            }
            Ok(())
        })?;
        // 비어 있을 때만 지워진다.
        if let Some(dir) = item.paths.first().and_then(|p| p.parent()) {
            let _ = fs::remove_dir(dir);
        }
        Ok(())
    }

    pub fn disable_all_huds(&self) -> Result<()> {
        self.transaction(|t| self.stash_active_huds(t))
    }

    /// 새로 받은 허드를 적용한다.
    pub fn install(&self, new: &Path, name: &str, marker: &Marker) -> Result<()> {
        write_marker(new, marker)?;
        self.transaction(|t| {
            self.stash_active_huds(t)?;
            self.place(t, new, name)
        })
    }

    /// 새로 받은 허드를 적용하지 않고 보관한다. 커스텀 폴더는 건드리지 않는다.
    pub fn store(&self, new: &Path, name: &str, marker: &Marker) -> Result<()> {
        write_marker(new, marker)?;
        self.transaction(|t| {
            let slot = self.stash_slot(t)?;
            t.mv(new, &slot.join(name))
        })
    }

    pub fn delete(&self, item: &Item) -> Result<()> {
        trash::delete_all(&item.paths)
            .map_err(|_| Error::new("trash", "휴지통으로 보내지 못했습니다. 파일이 사용 중인지 확인하세요."))?;
        if !item.enabled {
            if let Some(dir) = item.paths.first().and_then(|p| p.parent()) {
                let _ = fs::remove_dir(dir);
            }
        }
        Ok(())
    }

    fn stash_active_huds(&self, t: &mut Moves) -> Result<()> {
        for i in scan(&self.custom(), "on", true)?.iter().filter(|i| i.is_hud) {
            self.stash(t, i)?;
        }
        Ok(())
    }

    fn stash(&self, t: &mut Moves, item: &Item) -> Result<()> {
        if !item.enabled {
            return Ok(());
        }
        let dir = self.stash_slot(t)?;
        for p in &item.paths {
            t.mv(p, &dir.join(file_name(p)))?;
        }
        Ok(())
    }

    fn stash_slot(&self, t: &mut Moves) -> Result<PathBuf> {
        fs::create_dir_all(self.stash_dir())?;
        // 이름이 같은 허드를 여러 번 보관해도 겹치지 않게 칸을 나눈다.
        let mut key = now();
        let dir = loop {
            let d = self.stash_dir().join(key.to_string());
            match fs::create_dir(&d) {
                Ok(()) => break d,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => key += 1,
                Err(e) => return Err(e.into()),
            }
        };
        t.created.push(dir.clone());
        Ok(dir)
    }

    fn place(&self, t: &mut Moves, from: &Path, name: &str) -> Result<()> {
        fs::create_dir_all(self.custom())?;
        let to = self.custom().join(name);
        if fs::symlink_metadata(&to).is_ok() {
            return Err(Error::new("conflict", format!("tf/custom에 이름이 같은 항목이 이미 있습니다: {name}")));
        }
        t.mv(from, &to)
    }

    fn transaction(&self, f: impl FnOnce(&mut Moves) -> Result<()>) -> Result<()> {
        let mut t = Moves::default();
        f(&mut t).map_err(|e| t.undo(e))
    }
}

#[derive(Default)]
struct Moves {
    done: Vec<(PathBuf, PathBuf)>,
    created: Vec<PathBuf>,
}

impl Moves {
    fn mv(&mut self, from: &Path, to: &Path) -> Result<()> {
        fs::rename(from, to)?;
        self.done.push((from.into(), to.into()));
        Ok(())
    }
    fn undo(&mut self, cause: Error) -> Error {
        let mut stuck = vec![];
        for (from, to) in self.done.drain(..).rev() {
            if fs::rename(&to, &from).is_err() {
                stuck.push(to.display().to_string());
            }
        }
        for d in self.created.drain(..) {
            let _ = fs::remove_dir(d);
        }
        if stuck.is_empty() {
            return cause;
        }
        Error::new("rollback", format!("{} 일부 파일을 되돌리지 못했습니다. 현재 위치: {}", cause.message, stuck.join(", ")))
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn write_marker(hud: &Path, marker: &Marker) -> Result<()> {
    if hud.is_dir() {
        fs::write(hud.join(MARKER), serde_json::to_vec_pretty(marker).expect("직렬화 가능한 구조체"))?;
    }
    Ok(())
}

fn file_name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn read_dir(dir: &Path) -> Result<Vec<PathBuf>> {
    match fs::read_dir(dir) {
        Ok(d) => Ok(d.map(|e| e.map(|e| e.path())).collect::<std::io::Result<_>>()?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}

fn scan(dir: &Path, prefix: &str, enabled: bool) -> Result<Vec<Item>> {
    let all = read_dir(dir)?;
    let names: HashSet<String> = all.iter().map(|p| file_name(p).to_lowercase()).collect();
    let mut items = vec![];
    for path in &all {
        let name = file_name(path);
        let id = format!("{prefix}/{name}");
        if path.is_dir() {
            // workshop은 게임이 직접 관리한다.
            if name.eq_ignore_ascii_case("workshop") {
                continue;
            }
            let is_hud = is_hud_dir(path);
            items.push(Item {
                is_hud,
                is_vpk: false,
                enabled,
                bytes: dir_size(path),
                marker: fs::read(path.join(MARKER)).ok().and_then(|b| serde_json::from_slice(&b).ok()),
                outdated: is_hud && info_vdf(path).and_then(|v| v.ui_version) != Some(3),
                paths: vec![path.clone()],
                id,
                name,
            });
        } else if is_vpk(&name) {
            if vpk_part_of(&name).is_some_and(|d| names.contains(&d)) {
                continue;
            }
            let mut paths = vec![path.clone()];
            if name.to_lowercase().ends_with("_dir.vpk") {
                let me = name.to_lowercase();
                paths.extend(all.iter().filter(|p| vpk_part_of(&file_name(p)).as_ref() == Some(&me)).cloned());
            }
            items.push(Item {
                is_hud: is_hud_vpk(path),
                is_vpk: true,
                enabled,
                bytes: paths.iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum(),
                marker: None,
                outdated: false,
                paths,
                id,
                name,
            });
        }
    }
    Ok(items)
}

fn dir_size(dir: &Path) -> u64 {
    fs::read_dir(dir).into_iter().flatten().flatten().fold(0, |sum, e| {
        sum + match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        }
    })
}

/// `foo_003.vpk` → `foo_dir.vpk`
fn vpk_part_of(name: &str) -> Option<String> {
    let name = name.to_lowercase();
    let (base, n) = name.strip_suffix(".vpk")?.rsplit_once('_')?;
    (n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit())).then(|| format!("{base}_dir.vpk"))
}

pub fn is_vpk(name: &str) -> bool {
    name.to_lowercase().ends_with(".vpk")
}

/// 대소문자를 가리지 않고 자식을 찾는다. (Windows 밖에서도 같은 결과를 내기 위해)
fn child(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.exists() {
        return Some(exact);
    }
    fs::read_dir(dir).ok()?.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name)).map(|e| e.path())
}

pub fn is_hud_dir(dir: &Path) -> bool {
    info_vdf(dir).is_some_and(|v| v.ui_version.is_some())
        || child(dir, "scripts").and_then(|s| child(&s, "hudlayout.res")).is_some()
}

pub struct InfoVdf {
    pub name: Option<String>,
    pub ui_version: Option<u32>,
}

pub fn info_vdf(dir: &Path) -> Option<InfoVdf> {
    let bytes = fs::read(child(dir, "info.vdf")?).ok()?;
    let words = vdf_words(&String::from_utf8_lossy(&bytes));
    let at = words.iter().position(|w| w.eq_ignore_ascii_case("ui_version"));
    Some(InfoVdf {
        name: words.first().filter(|w| !w.is_empty() && *w != "{").cloned(),
        ui_version: at.and_then(|i| words.get(i + 1)?.trim().parse().ok()),
    })
}

/// VDF를 단어로 쪼갠다. 따옴표, `//` 주석, `\\` 이스케이프를 처리한다.
pub fn vdf_words(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut it = s.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' => {
                let mut w = String::new();
                while let Some(c) = it.next() {
                    match c {
                        '"' => break,
                        '\\' if matches!(it.peek(), Some('\\' | '"')) => w.push(it.next().unwrap()),
                        c => w.push(c),
                    }
                }
                out.push(w);
            }
            '/' if it.peek() == Some(&'/') => while it.next().is_some_and(|c| c != '\n') {},
            '{' | '}' => out.push(c.into()),
            c if c.is_whitespace() => {}
            c => {
                let mut w = String::from(c);
                while let Some(c) = it.next_if(|c| !c.is_whitespace() && !"{}\"".contains(*c)) {
                    w.push(c);
                }
                out.push(w);
            }
        }
    }
    out
}

/// VPK 디렉터리 트리에서 scripts/hudlayout.res를 찾는다.
pub fn is_hud_vpk(path: &Path) -> bool {
    vpk_has(path, "res", "scripts", "hudlayout").unwrap_or(false)
}

fn vpk_has(path: &Path, ext: &str, dir: &str, file: &str) -> Option<bool> {
    use std::io::Read;
    let mut f = fs::File::open(path).ok()?;
    let mut h = [0u8; 12];
    f.read_exact(&mut h).ok()?;
    let word = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
    if word(0) != 0x55aa1234 {
        return None;
    }
    if word(4) == 2 {
        f.read_exact(&mut [0u8; 16]).ok()?;
    }
    let mut tree = vec![];
    f.take(word(8).min(64 << 20) as u64).read_to_end(&mut tree).ok()?;
    let mut at = 0;
    let mut next = |skip: usize| {
        at += skip;
        let rest = tree.get(at..)?;
        let n = rest.iter().position(|b| *b == 0)?;
        at += n + 1;
        Some((String::from_utf8_lossy(&rest[..n]).to_lowercase(), at))
    };
    loop {
        let e = next(0)?.0;
        if e.is_empty() {
            return Some(false);
        }
        loop {
            let d = next(0)?.0;
            if d.is_empty() {
                break;
            }
            let mut skip = 0;
            loop {
                let (n, end) = next(skip)?;
                if n.is_empty() {
                    break;
                }
                if e == ext && d == dir && n == file {
                    return Some(true);
                }
                let preload = tree.get(end + 4..end + 6)?;
                skip = 18 + u16::from_le_bytes(preload.try_into().unwrap()) as usize;
            }
        }
    }
}
