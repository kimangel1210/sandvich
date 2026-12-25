//! 앱 업데이트. GitHub 릴리스의 latest.json을 보고 새 exe로 바꿔 끼운다.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path, path::PathBuf, time::Duration};

const RELEASES: &str = "https://github.com/kimangel1210/sandvich/releases";
const MAX: u64 = 200 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Release {
    pub version: String,
    pub sha256: String,
    /// 버전별로 바뀐 것. 최신이 먼저.
    #[serde(default)]
    pub changes: Vec<Changes>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Changes {
    pub version: String,
    #[serde(default)]
    pub date: String,
    pub items: Vec<String>,
}

/// 앱 버전. 업데이트하면 게임 폴더에 만든 파일도 새로 만들어야 한다.
pub fn version() -> String {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../../app/tauri.conf.json")).expect("tauri.conf.json");
    conf["version"].as_str().expect("version").into()
}

/// 앱에 들어 있는 패치 내역
pub fn changelog() -> Vec<Changes> {
    serde_json::from_str(include_str!("../../changelog.json")).expect("changelog.json")
}

pub struct Updater {
    releases: String,
    agent: ureq::Agent,
}
impl Default for Updater {
    fn default() -> Self {
        Self::at(RELEASES, true)
    }
}

fn parse(v: &str) -> Option<[u32; 3]> {
    let n: Vec<u32> = v.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    n.try_into().ok()
}
fn sibling(exe: &Path, ext: &str) -> PathBuf {
    exe.with_extension(ext)
}

impl Updater {
    pub fn at(releases: &str, proxy: bool) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(30))
            .user_agent("SANDVICH-HUD-Launcher")
            .try_proxy_from_env(proxy)
            .build();
        Self { releases: releases.into(), agent }
    }

    /// 지금보다 새로운 릴리스. 확인하지 못하면 오류.
    pub fn check(&self, current: &str) -> Result<Option<Release>> {
        let failed = || Error::new("update", "업데이트를 확인하지 못했습니다.");
        let body = match self.agent.get(&format!("{}/latest/download/latest.json", self.releases)).call() {
            Ok(r) => r.into_string().map_err(|_| failed())?,
            Err(_) => return Err(failed()),
        };
        let mut r: Release = serde_json::from_str(&body).map_err(|_| failed())?;
        let (new, now) = (parse(&r.version).ok_or_else(failed)?, parse(current).ok_or_else(failed)?);
        r.changes.retain(|c| parse(&c.version).is_some_and(|v| v > now && v <= new));
        Ok((new > now).then_some(r))
    }

    /// 새 exe를 받아 확인한 뒤 제자리에 놓는다. 실행 중인 exe는 지울 수 없지만
    /// 이름은 바꿀 수 있으므로 옆으로 치워 두고 다음에 켤 때 지운다.
    pub fn install(&self, r: &Release, exe: &Path, progress: &dyn Fn(u64, u64)) -> Result<()> {
        let v = parse(&r.version).ok_or_else(|| Error::new("update", "업데이트 정보가 올바르지 않습니다."))?;
        let url = format!("{}/download/v{}.{}.{}/SANDVICH.exe", self.releases, v[0], v[1], v[2]);
        let cut = |_| Error::new("network", "업데이트를 받는 중 연결이 끊겼습니다. 다시 시도하세요.");
        let res = self.agent.get(&url).call().map_err(|_| Error::new("network", "업데이트 파일을 받지 못했습니다. 잠시 후 다시 시도하세요."))?;
        let total = res.header("content-length").and_then(|n| n.parse().ok()).unwrap_or(0);
        let (mut body, mut data, mut buf) = (res.into_reader().take(MAX), vec![], vec![0u8; 64 * 1024]);
        loop {
            let n = body.read(&mut buf).map_err(cut)?;
            if n == 0 {
                break;
            }
            data.extend(&buf[..n]);
            progress(data.len() as u64, total.max(data.len() as u64));
        }
        let hash: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        if !hash.eq_ignore_ascii_case(&r.sha256) {
            return Err(Error::new("update", "받은 업데이트 파일이 온전하지 않아 설치하지 않았습니다. 다시 시도하세요."));
        }
        let (new, old) = (sibling(exe, "new"), sibling(exe, "old"));
        fs::write(&new, data).map_err(|_| Error::new("update_write", "SANDVICH가 있는 폴더에 쓸 수 없습니다. 바탕 화면이나 문서 같은 폴더로 옮긴 뒤 다시 시도하세요."))?;
        let _ = fs::remove_file(&old);
        fs::rename(exe, &old)?;
        if let Err(e) = fs::rename(&new, exe) {
            let _ = fs::rename(&old, exe);
            return Err(e.into());
        }
        Ok(())
    }
}

/// 지난 업데이트가 남긴 예전 exe를 지운다.
pub fn clean(exe: &Path) {
    let old = sibling(exe, "old");
    for _ in 0..20 {
        if !old.exists() || fs::remove_file(&old).is_ok() {
            return;
        }
        // 예전 앱이 아직 꺼지는 중일 수 있다.
        std::thread::sleep(Duration::from_millis(500));
    }
}
