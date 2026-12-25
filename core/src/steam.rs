//! TF2 폴더를 찾고, 게임을 끄고 켠다.
use crate::{crosshair, custom::vdf_words, custom::Tf2, play::Game, Error, Result};
use std::{
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[cfg(windows)]
fn steam_roots() -> Vec<PathBuf> {
    use winreg::{enums::*, RegKey};
    let read = |hive, key: &str, value: &str| {
        RegKey::predef(hive).open_subkey(key).and_then(|k| k.get_value::<String, _>(value)).ok().map(PathBuf::from)
    };
    [
        read(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath"),
        read(HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\Valve\\Steam", "InstallPath"),
        Some("C:\\Program Files (x86)\\Steam".into()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(not(windows))]
fn steam_roots() -> Vec<PathBuf> {
    std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/share/Steam")).into_iter().collect()
}

pub fn detect() -> Option<PathBuf> {
    let known = steam_roots().iter().find_map(|s| detect_in(s));
    // Steam 기록에 없으면 드라이브마다 흔한 위치를 본다.
    known.or_else(|| {
        let drives = if cfg!(windows) { 'C'..='Z' } else { 'Z'..='A' };
        drives.map(|d| PathBuf::from(format!("{d}:\\"))).filter(|d| d.is_dir()).find_map(|d| {
            ["", "SteamLibrary", "Steam", "Games/Steam", "Games/SteamLibrary", "Program Files (x86)/Steam", "Program Files/Steam"]
                .iter()
                .find_map(|p| game_in(&d.join(p)))
        })
    })
}

fn game_in(library: &Path) -> Option<PathBuf> {
    let apps = library.join("steamapps");
    let manifest = std::fs::read(apps.join("appmanifest_440.acf")).ok().map(|b| vdf_words(&String::from_utf8_lossy(&b)));
    let named = manifest.and_then(|w| Some(w.windows(2).find(|w| w[0].eq_ignore_ascii_case("installdir"))?[1].clone()));
    [named.as_deref().unwrap_or("Team Fortress 2"), "Team Fortress 2"]
        .iter()
        .map(|n| apps.join("common").join(n))
        .find(|p| Tf2::open(p).is_ok())
        // 레지스트리의 경로는 슬래시가 섞여 있어 보기 좋게 고른다.
        .map(|p| p.components().collect())
}

pub fn detect_in(steam: &Path) -> Option<PathBuf> {
    let mut libraries = vec![steam.to_path_buf()];
    for list in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
        let Ok(b) = std::fs::read(steam.join(list)) else { continue };
        let words = vdf_words(&String::from_utf8_lossy(&b));
        // 새 형식은 "path" "D:\\...", 예전 형식은 "1" "D:\\..."
        let is_key = |k: &str| k.eq_ignore_ascii_case("path") || k.parse::<u32>().is_ok();
        libraries.extend(words.windows(2).filter(|w| is_key(&w[0]) && w[1].contains(['/', '\\'])).map(|w| PathBuf::from(&w[1])));
    }
    libraries.iter().find_map(|l| game_in(l))
}

/// 게임의 세로 해상도
pub fn game_height() -> u32 {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Source\\tf\\Settings");
        if let Ok(h) = key.and_then(|k| k.get_value::<u32, _>("ScreenHeight")) {
            return h;
        }
    }
    1080
}

pub struct RealGame {
    root: PathBuf,
}

impl RealGame {
    pub fn new(tf2: &Tf2) -> Self {
        Self { root: tf2.root().into() }
    }

    /// 이 TF2 폴더에서 실행된 프로세스만 센다. hl2.exe는 다른 소스 게임도 쓴다.
    fn pids(&self) -> Vec<Pid> {
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
        );
        let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
        let root = norm(&self.root) + "\\";
        sys.processes()
            .values()
            .filter(|p| {
                let name = p.name().to_string_lossy().to_lowercase();
                match p.exe().filter(|e| !e.as_os_str().is_empty()) {
                    Some(e) => {
                        norm(e).starts_with(&root) && matches!(&*name, "tf_win64.exe" | "tf.exe" | "hl2.exe" | "tf_linux64")
                    }
                    // 권한 문제로 경로를 못 읽으면 TF2 전용 이름만 믿는다.
                    None => matches!(&*name, "tf_win64.exe" | "tf_linux64"),
                }
            })
            .map(|p| p.pid())
            .collect()
    }

    fn wait_closed(&self, limit: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < limit {
            if self.pids().is_empty() {
                return true;
            }
            sleep(Duration::from_millis(400));
        }
        false
    }
}

/// 콘솔 창을 띄우지 않고 실행한다.
#[cfg(windows)]
fn quiet(program: &str, args: &[&str]) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(program).args(args).creation_flags(0x0800_0000).spawn()
}
#[cfg(not(windows))]
fn quiet(program: &str, args: &[&str]) -> std::io::Result<std::process::Child> {
    std::process::Command::new(program).args(args).spawn()
}

impl Game for RealGame {
    fn running(&self) -> bool {
        !self.pids().is_empty()
    }

    fn close(&self) -> Result<()> {
        for force in [false, true] {
            for pid in self.pids() {
                let pid = pid.to_string();
                let child = match (cfg!(windows), force) {
                    (true, true) => quiet("taskkill", &["/F", "/PID", &pid]),
                    (true, false) => quiet("taskkill", &["/PID", &pid]),
                    (false, true) => quiet("kill", &["-9", &pid]),
                    (false, false) => quiet("kill", &["-15", &pid]),
                };
                if let Ok(mut c) = child {
                    let _ = c.wait();
                }
            }
            if self.wait_closed(Duration::from_secs(8)) {
                // Steam이 종료를 알아차리기 전에 실행을 요청하면 무시된다.
                sleep(Duration::from_secs(3));
                return Ok(());
            }
        }
        Err(Error::new("still_running", "TF2를 종료하지 못했습니다. 직접 끄고 다시 시도하세요."))
    }

    fn launch(&self) -> Result<()> {
        // 크로스헤어 cfg는 실행 옵션으로 읽힌다. 사용자의 autoexec.cfg는 건드리지 않는다.
        let cfg = self.root.join("tf/custom").join(crosshair::PACK).join("cfg").join(format!("{}.cfg", crosshair::CFG));
        let steam = steam_roots().into_iter().map(|s| s.join("steam.exe")).find(|s| s.is_file());
        let restore = self.root.join("tf/sandvich").join(crosshair::RESTORE);
        let extra = if cfg.is_file() { Some(["+exec", crosshair::CFG]) } else { restore.is_file().then_some(["+crosshair", "1"]) };
        if let Some((steam, extra)) = steam.zip(extra) {
            if quiet(&steam.to_string_lossy(), &["-applaunch", "440", extra[0], extra[1]]).is_ok() {
                let _ = std::fs::remove_file(restore);
                return Ok(());
            }
        }
        // explorer를 거치면 앱이 관리자 권한이어도 Steam은 일반 권한으로 열린다.
        let program = if cfg!(windows) { "explorer.exe" } else { "xdg-open" };
        quiet(program, &["steam://rungameid/440"])
            .map(|_| ())
            .map_err(|_| Error::new("launch", "Steam을 열지 못했습니다. Steam이 설치되어 있는지 확인하세요."))
    }
}
