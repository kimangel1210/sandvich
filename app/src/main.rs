#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! 화면과 핵심 로직을 잇는 얇은 층.
//! TF2 폴더를 바꾸는 명령은 모두 `managed()`를 거쳐 폴더 관리 허용을 확인한다.
#[cfg(all(windows, target_env = "gnu"))]
mod webview2;

use sandvich_core::{
    assets,
    catalog::{HudDetail, HudSummary, Site, Source},
    crosshair,
    custom::{now, Item, Tf2},
    edit,
    play::{self, Game, Outcome, Request},
    steam,
    update::{self, Release, Updater},
    Error, Result,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};
use tauri::{AppHandle, Emitter, Manager, State};

const CATALOG_MAX_AGE_MS: u64 = 6 * 60 * 60 * 1000;

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    tf2_path: Option<PathBuf>,
    folder_permission: bool,
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Catalog {
    fetched_at: u64,
    huds: Vec<HudSummary>,
    #[serde(default)]
    stale: bool,
}

struct App {
    dir: PathBuf,
    settings: Mutex<Settings>,
    /// 폴더를 바꾸는 작업은 한 번에 하나만
    busy: Mutex<()>,
    site: Site,
}

impl App {
    fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }
    fn save(&self, change: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut s = self.settings.lock().unwrap();
        let mut next = s.clone();
        change(&mut next);
        fs::create_dir_all(&self.dir)?;
        fs::write(self.dir.join("settings.json"), serde_json::to_vec_pretty(&next).unwrap())?;
        *s = next;
        Ok(())
    }
    fn tf2(&self) -> Result<Tf2> {
        Tf2::open(self.settings().tf2_path.ok_or_else(|| Error::new("no_tf2", "설정에서 Team Fortress 2 폴더를 먼저 지정하세요."))?)
    }
    fn managed(&self) -> Result<(Tf2, MutexGuard<'_, ()>)> {
        if !self.settings().folder_permission {
            return Err(Error::new("not_allowed", "Team Fortress 2 폴더 관리가 허용되지 않았습니다."));
        }
        let tf2 = self.tf2()?;
        let guard = match self.busy.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
            Err(_) => return Err(Error::new("busy", "다른 작업이 진행 중입니다.")),
        };
        Ok((tf2, guard))
    }
    /// 게임이 켜진 채로 폴더를 바꾸면 파일이 잠겨 있거나 반영되지 않는다.
    fn managed_idle(&self) -> Result<(Tf2, MutexGuard<'_, ()>)> {
        let m = self.managed()?;
        if steam::RealGame::new(&m.0).running() {
            return Err(Error::new("running", "TF2가 켜져 있습니다. 게임을 끄고 다시 시도하세요."));
        }
        Ok(m)
    }
}

#[derive(Serialize)]
struct View {
    version: &'static str,
    tf2_path: Option<PathBuf>,
    folder_permission: bool,
}

#[tauri::command]
fn get_state(app: State<App>) -> View {
    let s = app.settings();
    View { version: env!("CARGO_PKG_VERSION"), tf2_path: s.tf2_path, folder_permission: s.folder_permission }
}

#[tauri::command]
fn set_permission(app: State<App>, allow: bool) -> Result<()> {
    if allow {
        app.tf2()?;
    }
    app.save(|s| s.folder_permission = allow)
}

#[tauri::command(async)]
fn detect_path(app: State<App>) -> Result<()> {
    let p = steam::detect()
        .ok_or_else(|| Error::new("no_tf2", "Team Fortress 2를 자동으로 찾지 못했습니다. 폴더를 직접 선택하세요."))?;
    set_path(&app, p)
}

#[tauri::command(async)]
fn pick_path(handle: AppHandle, app: State<App>) -> Result<()> {
    use tauri_plugin_dialog::DialogExt;
    let picked = handle.dialog().file().set_title("Team Fortress 2 폴더 선택").blocking_pick_folder();
    match picked.and_then(|p| p.into_path().ok()) {
        Some(p) => set_path(&app, Tf2::locate(&p)?.root().into()),
        None => Ok(()),
    }
}

/// 허용은 특정 폴더에 대한 것이므로 폴더가 바뀌면 다시 받는다.
fn set_path(app: &App, path: PathBuf) -> Result<()> {
    app.save(|s| {
        if s.tf2_path.as_ref() != Some(&path) {
            s.folder_permission = false;
        }
        s.tf2_path = Some(path);
    })
}

#[tauri::command(async)]
fn catalog(app: State<App>, refresh: bool) -> Result<Catalog> {
    let file = app.dir.join("catalog.json");
    let cached: Option<Catalog> = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(c) = cached.as_ref().filter(|c| !refresh && now().saturating_sub(c.fetched_at) < CATALOG_MAX_AGE_MS) {
        return Ok(c.clone());
    }
    match app.site.catalog() {
        Ok(huds) => {
            let c = Catalog { fetched_at: now(), huds, stale: false };
            let _ = fs::create_dir_all(&app.dir).and_then(|_| fs::write(file, serde_json::to_vec(&c).unwrap()));
            Ok(c)
        }
        Err(e) => cached.map(|c| Catalog { stale: true, ..c }).ok_or(e),
    }
}

#[tauri::command(async)]
fn hud_detail(app: State<App>, id: String) -> Result<HudDetail> {
    app.site.detail(&id)
}

#[tauri::command(async)]
fn custom_list(app: State<App>) -> Result<Vec<Item>> {
    app.tf2()?.list()
}

#[tauri::command(async)]
fn item_toggle(app: State<App>, id: String, on: bool) -> Result<()> {
    let (tf2, _busy) = app.managed_idle()?;
    let item = tf2.item(&id)?;
    if on {
        tf2.enable(&item)
    } else {
        tf2.disable(&item)
    }
}

#[tauri::command(async)]
fn item_delete(app: State<App>, id: String) -> Result<()> {
    let (tf2, _busy) = app.managed_idle()?;
    tf2.delete(&tf2.item(&id)?)
}

#[tauri::command(async)]
fn play(handle: AppHandle, app: State<App>, mut request: Request) -> Result<Outcome> {
    let send = |p| drop(handle.emit("progress", p));
    // 지금 상태로 실행만 하는 것은 폴더를 바꾸지 않으므로 허용이 필요 없다.
    request.tune = app.settings().folder_permission;
    if matches!(request.target, play::Target::Current) && !request.tune {
        let tf2 = app.tf2()?;
        return play::play(&tf2, &app.site, &steam::RealGame::new(&tf2), &request, &send);
    }
    let (tf2, _busy) = app.managed()?;
    play::play(&tf2, &app.site, &steam::RealGame::new(&tf2), &request, &send)
}

#[tauri::command(async)]
fn download(handle: AppHandle, app: State<App>, id: String, variant: Option<String>) -> Result<Outcome> {
    let (tf2, _busy) = app.managed()?;
    play::download(&tf2, &app.site, &id, variant.as_deref(), &|p| drop(handle.emit("progress", p)))
}

#[derive(Serialize)]
struct Saved {
    /// 게임이 켜져 있으면 다음 플레이 때 적용된다.
    applied: bool,
    /// 켜져 있는 게임에서 단축키를 누르면 바로 나온다.
    live: bool,
    warnings: Vec<String>,
}
fn tune(tf2: &Tf2) -> Saved {
    let applied = !steam::RealGame::new(tf2).running();
    Saved { applied, live: false, warnings: if applied { play::tune(tf2) } else { vec![] } }
}

#[tauri::command(async)]
fn edit_scene(app: State<App>) -> Result<edit::Scene> {
    let tf2 = app.tf2()?;
    edit::scene(&tf2, &assets::GameFiles::open(&tf2))
}

#[tauri::command(async)]
fn edit_default(app: State<App>) -> Result<()> {
    let (tf2, _busy) = app.managed()?;
    edit::start_default(&tf2)
}

#[tauri::command(async)]
fn edit_save(app: State<App>, key: String, tweaks: edit::Tweaks) -> Result<Saved> {
    let (tf2, _busy) = app.managed()?;
    edit::save(&tf2, &key, tweaks)?;
    Ok(tune(&tf2))
}

#[tauri::command(async)]
fn system_fonts() -> Vec<(String, f32)> {
    assets::installed_fonts()
}

#[tauri::command(async)]
fn crosshairs(app: State<App>) -> Result<crosshair::Store> {
    Ok(crosshair::load(&app.tf2()?))
}

#[tauri::command(async)]
fn crosshairs_save(app: State<App>, store: crosshair::Store, focus: Option<String>) -> Result<Saved> {
    let (tf2, _busy) = app.managed()?;
    crosshair::save(&tf2, &store)?;
    let mut saved = tune(&tf2);
    if !saved.applied {
        saved.live = crosshair::live(&tf2, focus.as_deref())?;
        if store.enabled && store.default.is_none() {
            saved.warnings.push("게임 중에 바꾸려면 '이 크로스헤어 쓰기'를 먼저 누르고 게임을 다시 켜주세요.".into());
        }
    }
    Ok(saved)
}

/// 게임에서 이미 쓰는 키와 그 명령
#[tauri::command(async)]
fn keys_taken(app: State<App>) -> Result<std::collections::BTreeMap<String, String>> {
    Ok(crosshair::taken(&app.tf2()?))
}

#[tauri::command]
fn changelog() -> Vec<update::Changes> {
    update::changelog()
}

#[tauri::command(async)]
fn crosshairs_find(app: State<App>) -> Result<Vec<crosshair::Found>> {
    Ok(crosshair::find(&app.tf2()?))
}

fn open(target: &std::ffi::OsStr) -> Result<()> {
    let program = if cfg!(windows) { "explorer.exe" } else { "xdg-open" };
    std::process::Command::new(program)
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|_| Error::new("open", "열지 못했습니다."))
}

#[tauri::command]
fn open_custom(app: State<App>) -> Result<()> {
    let dir = app.tf2()?.custom();
    if !dir.is_dir() {
        return Err(Error::new("gone", "tf/custom 폴더가 아직 없습니다. 허드를 적용하면 만들어집니다."));
    }
    open(dir.as_os_str())
}

#[tauri::command]
fn open_url(url: String) -> Result<()> {
    // 제작자가 적은 링크다. 웹 주소만, 셸이 다르게 해석할 문자 없이 연다.
    let ok = (url.starts_with("https://") || url.starts_with("http://"))
        && url.bytes().all(|b| b.is_ascii_graphic() && !b"\"'<>^`|\\".contains(&b));
    if !ok {
        return Err(Error::new("bad_url", "열 수 없는 링크입니다."));
    }
    open(url.as_ref())
}

#[tauri::command(async)]
fn update_check() -> Result<Option<Release>> {
    Updater::default().check(env!("CARGO_PKG_VERSION"))
}

/// 새 버전으로 바꾸고 다시 켠다.
#[tauri::command(async)]
fn update_install(handle: AppHandle, app: State<App>) -> Result<()> {
    let _busy = app.busy.try_lock().map_err(|_| Error::new("busy", "다른 작업이 진행 중입니다. 끝난 뒤 다시 누르세요."))?;
    let updater = Updater::default();
    let release = updater.check(env!("CARGO_PKG_VERSION"))?.ok_or_else(|| Error::new("update", "이미 최신 버전입니다."))?;
    let exe = std::env::current_exe()?;
    updater.install(&release, &exe, &|done, total| drop(handle.emit("progress", play::Progress::Download { done, total })))?;
    std::process::Command::new(&exe).spawn().map_err(|_| Error::new("update", "업데이트했습니다. SANDVICH를 다시 켜주세요."))?;
    handle.exit(0);
    Ok(())
}

#[tauri::command]
fn restart_as_admin(handle: AppHandle) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
        let (verb, exe) = (wide("runas".as_ref()), wide(std::env::current_exe()?.as_os_str()));
        let null = std::ptr::null();
        // SAFETY: 두 문자열은 널로 끝나며 호출이 끝날 때까지 살아 있다.
        let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), exe.as_ptr(), null, null, SW_SHOWNORMAL) };
        if r as isize <= 32 {
            return Err(Error::new("elevate", "관리자 권한으로 다시 실행하지 못했습니다."));
        }
        handle.exit(0);
    }
    #[cfg(not(windows))]
    let _ = handle;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|t| {
            let dir = t.path().app_data_dir()?;
            let settings: Settings =
                fs::read(dir.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let app = App { dir, settings: Mutex::new(settings), busy: Mutex::new(()), site: Site::default() };
            if app.tf2().is_err() {
                if let Some(p) = steam::detect() {
                    let _ = set_path(&app, p);
                }
            }
            t.manage(app);
            // 창을 누르기 전에도 키 입력을 받게 한다.
            if let Some(w) = t.get_webview_window("main") {
                let _ = w.set_focus();
            }
            std::thread::spawn(|| std::env::current_exe().map(|e| update::clean(&e)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state, set_permission, detect_path, pick_path, catalog, hud_detail, custom_list, item_toggle,
            item_delete, play, download, edit_scene, edit_default, edit_save, system_fonts,
            crosshairs, crosshairs_save, crosshairs_find, keys_taken, changelog, update_check, update_install, open_custom, open_url, restart_as_admin
        ])
        .run(tauri::generate_context!())
        .expect("앱을 시작하지 못했습니다");
}
