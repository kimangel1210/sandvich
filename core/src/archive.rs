//! 받은 압축 파일을 풀고 그 안에서 허드를 찾는다. 압축 파일은 신뢰하지 않는다.
use crate::{custom, Error, Result};
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};

const MAX_UNPACKED: u64 = 2 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;

/// 압축 안에서 찾은 허드 하나. 변형이 여러 개 들어 있는 압축도 있다.
#[derive(Debug, Clone)]
pub struct Found {
    pub path: PathBuf,
    /// 커스텀 폴더에 넣을 때 쓸 이름
    pub name: String,
}

pub fn extract(archive: &Path, dest: &Path) -> Result<()> {
    let mut magic = [0u8; 4];
    let n = fs::File::open(archive)?.read(&mut magic)?;
    fs::create_dir_all(dest)?;
    match &magic[..n] {
        b"PK\x03\x04" => extract_zip(archive, dest),
        b"Rar!" => extract_rar(archive, dest),
        _ => Err(Error::new("bad_archive", "지원하지 않는 압축 형식입니다. (zip, rar만 지원)")),
    }
}

fn broken() -> Error {
    Error::new("bad_archive", "압축 파일이 손상되었습니다.")
}
fn too_big() -> Error {
    Error::new("too_large", "압축을 풀면 비정상적으로 커지는 파일입니다.")
}

fn extract_zip(archive: &Path, dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?).map_err(|_| broken())?;
    if zip.len() > MAX_ENTRIES {
        return Err(too_big());
    }
    let mut left = MAX_UNPACKED;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).map_err(|_| broken())?;
        let Some(rel) = safe_path(e.name())? else { continue };
        let out = dest.join(rel);
        if e.is_dir() {
            fs::create_dir_all(out)?;
        } else if !e.is_symlink() {
            fs::create_dir_all(out.parent().unwrap())?;
            let mut f = fs::File::create(out)?;
            // 헤더의 크기는 거짓일 수 있으므로 실제로 푼 양을 센다.
            let mut limited = (&mut e).take(left + 1);
            let n = std::io::copy(&mut limited, &mut f).map_err(|e| match e.kind() {
                std::io::ErrorKind::InvalidData | std::io::ErrorKind::InvalidInput | std::io::ErrorKind::UnexpectedEof => broken(),
                _ => e.into(),
            })?;
            left = left.checked_sub(n).ok_or_else(too_big)?;
        }
    }
    Ok(())
}

fn extract_rar(archive: &Path, dest: &Path) -> Result<()> {
    let mut rar = unrar::Archive::new(archive).open_for_processing().map_err(|_| broken())?;
    let (mut left, mut count) = (MAX_UNPACKED, 0);
    while let Some(e) = rar.read_header().map_err(|_| broken())? {
        let h = e.entry();
        count += 1;
        left = left.checked_sub(h.unpacked_size).ok_or_else(too_big)?;
        if count > MAX_ENTRIES {
            return Err(too_big());
        }
        let rel = safe_path(&h.filename.to_string_lossy())?;
        rar = match rel {
            Some(rel) if h.is_file() => {
                // 메모리로 풀어서 직접 쓴다. 링크 항목이 밖을 가리켜도 영향이 없다.
                let (data, next) = e.read().map_err(|_| broken())?;
                let out = dest.join(rel);
                fs::create_dir_all(out.parent().unwrap())?;
                fs::write(out, data)?;
                next
            }
            _ => e.skip().map_err(|_| broken())?,
        };
    }
    Ok(())
}

/// 항목 이름을 안전한 상대 경로로 바꾼다. 필요 없는 항목이면 `None`.
fn safe_path(name: &str) -> Result<Option<PathBuf>> {
    let name = name.replace('\\', "/");
    let mut out = PathBuf::new();
    for c in Path::new(&name).components() {
        match c {
            Component::Normal(p) => {
                let p = p.to_string_lossy();
                if matches!(&*p, "__MACOSX" | ".git" | ".DS_Store") {
                    return Ok(None);
                }
                out.push(windows_name(&p));
            }
            Component::CurDir => {}
            _ => return Err(Error::new("bad_archive", "압축 파일에 위험한 경로가 들어 있어 중단했습니다.")),
        }
    }
    Ok((!out.as_os_str().is_empty()).then_some(out))
}

/// Windows에서 쓸 수 없는 이름을 고친다.
pub fn windows_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() || "<>:\"|?*/\\".contains(c) { '_' } else { c }).collect();
    let s = s.trim_end_matches(['.', ' ']);
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    let numbered = |p: &str| stem.strip_prefix(p).is_some_and(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_digit());
    if s.is_empty() || matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT") {
        format!("_{s}")
    } else {
        s.to_string()
    }
}

/// 푼 폴더에서 허드를 찾는다. 허드 안쪽의 옵션 폴더는 따로 세지 않는다.
pub fn find_huds(root: &Path, fallback_name: &str) -> Result<Vec<Found>> {
    if custom::is_hud_dir(root) {
        let name = custom::info_vdf(root).and_then(|v| v.name).unwrap_or_else(|| fallback_name.into());
        return Ok(vec![Found { path: root.into(), name: windows_name(&name) }]);
    }
    let mut found = vec![];
    let mut queue = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = queue.pop() {
        for e in fs::read_dir(&dir)? {
            let e = e?;
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if custom::is_hud_dir(&path) {
                    found.push(Found { path, name });
                } else if depth < 6 {
                    queue.push((path, depth + 1));
                }
            } else if custom::is_vpk(&name) && custom::is_hud_vpk(&path) {
                found.push(Found { path, name });
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    if found.is_empty() {
        return Err(Error::new("no_hud", "압축 안에서 허드를 찾지 못했습니다. 제작자 페이지의 설치 방법을 확인하세요."));
    }
    Ok(found)
}
