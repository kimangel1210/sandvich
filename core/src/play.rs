//! 플레이 버튼 한 번에 일어나는 일.
use crate::{
    archive, crosshair, edit,
    catalog::Source,
    custom::{now, Item, Marker, Tf2},
    Error, Result,
};
use serde::{Deserialize, Serialize};
use std::fs;

pub trait Game {
    fn running(&self) -> bool;
    fn close(&self) -> Result<()>;
    fn launch(&self) -> Result<()>;
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    /// 카탈로그의 허드. 이미 받아둔 것이 있으면 그것을 쓴다.
    Hud { id: String, #[serde(default)] update: bool },
    /// 내 custom에 있는 항목
    Item { id: String },
    /// TF2 기본 화면
    Default,
    /// 지금 상태 그대로
    Current,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    pub target: Target,
    pub launch: bool,
    /// 켜져 있는 TF2를 꺼도 된다고 사용자가 답했는지
    #[serde(default)]
    pub close_game: bool,
    /// 압축에 허드가 여러 개일 때 고른 것
    #[serde(default)]
    pub variant: Option<String>,
    /// 내 수정과 크로스헤어를 폴더에 반영할지. 화면이 아니라 앱이 정한다.
    #[serde(skip)]
    pub tune: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    Launched,
    Applied,
    AlreadyRunning,
    Downloaded,
    NeedsClose,
    ChooseVariant { names: Vec<String> },
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Progress {
    Download { done: u64, total: u64 },
    Extract,
    CloseGame,
    Apply,
    Store,
    Launch,
    /// 플레이는 계속하지만 알려야 하는 일
    Warning { message: String },
}

enum Change {
    Nothing,
    Enable(Item),
    DisableAll,
    Install { found: archive::Found, marker: Marker },
}

pub fn play(tf2: &Tf2, src: &dyn Source, game: &dyn Game, req: &Request, progress: &dyn Fn(Progress)) -> Result<Outcome> {
    let running = game.running();
    let mut download_id = None;
    let mut change = match &req.target {
        Target::Current => Change::Nothing,
        Target::Default if tf2.list()?.iter().any(|i| i.is_hud && i.enabled) => Change::DisableAll,
        Target::Default => Change::Nothing,
        Target::Item { id } => enable(tf2.item(id)?),
        Target::Hud { id, update } => match tf2.installed(id)? {
            Some(i) if !update => enable(i),
            _ => {
                download_id = Some(id);
                Change::Nothing
            }
        },
    };
    let changing = download_id.is_some() || !matches!(change, Change::Nothing);
    if running && !changing {
        return Ok(if req.launch { Outcome::AlreadyRunning } else { Outcome::Applied });
    }
    if running && !req.close_game {
        return Ok(Outcome::NeedsClose);
    }
    // 실패할 수 있는 다운로드와 압축 해제는 게임과 기존 허드를 건드리기 전에 끝낸다.
    if let Some(id) = download_id {
        change = match prepare(tf2, src, id, req.variant.as_deref(), progress)? {
            Ok((found, marker)) => Change::Install { found, marker },
            Err(names) => return Ok(Outcome::ChooseVariant { names }),
        };
    }
    if running {
        progress(Progress::CloseGame);
        game.close()?;
    }
    if changing {
        progress(Progress::Apply);
    }
    match change {
        Change::Nothing => {}
        Change::Enable(i) => tf2.enable(&i)?,
        Change::DisableAll => tf2.disable_all_huds()?,
        Change::Install { found, marker } => {
            tf2.install(&found.path, &found.name, &marker)?;
            let _ = fs::remove_dir_all(tf2.staging());
        }
    }
    if req.tune {
        for message in tune(tf2) {
            progress(Progress::Warning { message });
        }
    }
    if !req.launch {
        return Ok(Outcome::Applied);
    }
    progress(Progress::Launch);
    game.launch()?;
    Ok(Outcome::Launched)
}

/// 저장해 둔 내 수정과 크로스헤어를 게임 폴더에 맞춘다. 사용자에게 알릴 말을 돌려준다.
pub fn tune(tf2: &Tf2) -> Vec<String> {
    let mut out = vec![];
    match edit::sync(tf2, crosshair::active(tf2)) {
        Ok(skipped) if !skipped.is_empty() => {
            let names: Vec<&str> = skipped
                .iter()
                .map(|s| match &**s {
                    "health" => "체력",
                    "ammo" => "탄약",
                    "uber" => "우버 게이지",
                    "damage" => "피해량",
                    "killfeed" => "킬 로그",
                    s => s,
                })
                .collect();
            out.push(format!("이 허드에 맞지 않아 건너뛴 수정: {}", names.join(", ")));
        }
        Ok(_) => {}
        Err(e) => out.push(format!("허드 수정을 적용하지 못했습니다. {}", e.message)),
    }
    if let Err(e) = crosshair::sync(tf2) {
        out.push(e.message);
    }
    out
}

/// 받아서 보관만 한다. 적용하거나 실행하지 않으므로 게임이 켜져 있어도 된다.
pub fn download(tf2: &Tf2, src: &dyn Source, hud_id: &str, variant: Option<&str>, progress: &dyn Fn(Progress)) -> Result<Outcome> {
    match prepare(tf2, src, hud_id, variant, progress)? {
        Err(names) => Ok(Outcome::ChooseVariant { names }),
        Ok((found, marker)) => {
            progress(Progress::Store);
            tf2.store(&found.path, &found.name, &marker)?;
            let _ = fs::remove_dir_all(tf2.staging());
            Ok(Outcome::Downloaded)
        }
    }
}

fn enable(item: Item) -> Change {
    if item.enabled {
        Change::Nothing
    } else {
        Change::Enable(item)
    }
}

/// 받아서 풀고 허드를 고른다. 여러 개인데 고른 게 없으면 이름 목록을 `Err`로 준다.
fn prepare(
    tf2: &Tf2,
    src: &dyn Source,
    hud_id: &str,
    variant: Option<&str>,
    progress: &dyn Fn(Progress),
) -> Result<std::result::Result<(archive::Found, Marker), Vec<String>>> {
    let detail = src.detail(hud_id)?;
    let d = detail.download.ok_or_else(|| Error::new("no_download", "이 허드는 다운로드 파일이 없습니다."))?;
    let staging = tf2.staging();
    let file = staging.join(archive::windows_name(&format!("{}.archive", d.id)));
    let files = staging.join("files");
    // 변형을 고르고 돌아왔을 때는 받아둔 파일을 다시 쓴다.
    if file.metadata().map(|m| m.len()).ok() != Some(d.bytes) {
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging)?;
        src.download(hud_id, &d, &file, &|done, total| progress(Progress::Download { done, total }))?;
    }
    progress(Progress::Extract);
    if files.exists() {
        fs::remove_dir_all(&files)?;
    }
    if let Err(e) = archive::extract(&file, &files) {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    let mut found = archive::find_huds(&files, hud_id)?;
    let label = |f: &archive::Found| f.path.strip_prefix(&files).unwrap_or(&f.path).to_string_lossy().replace('\\', "/");
    let found = match variant {
        _ if found.len() == 1 => found.remove(0),
        None => return Ok(Err(found.iter().map(label).collect())),
        Some(v) => found
            .into_iter()
            .find(|f| label(f) == v)
            .ok_or_else(|| Error::new("gone", "고른 버전을 압축 안에서 찾지 못했습니다."))?,
    };
    Ok(Ok((
        found,
        Marker {
            hud_id: detail.id,
            hud_name: detail.name,
            download_id: d.id,
            installed_at: now(),
        },
    )))
}
