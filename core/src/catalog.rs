//! tf2huds.dev에서 카탈로그를 읽는다.
//!
//! 공개 API가 아니라 SvelteKit이 페이지 이동에 쓰는 `__data.json`이다.
//! 사이트 구조가 바뀌면 고칠 곳은 이 파일뿐이어야 한다.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{io::Read, path::Path, time::Duration};

const SITE: &str = "https://tf2huds.dev";
const STATIC: &str = "https://static.tf2huds.dev";
const MAX_DOWNLOAD: u64 = 500 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HudSummary {
    pub id: String,
    pub name: String,
    pub author: String,
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Download {
    /// 파일이 새로 올라올 때마다 바뀌므로 버전 식별자로 쓴다.
    pub id: String,
    pub name: String,
    pub bytes: u64,
    pub date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudDetail {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub screenshots: Vec<String>,
    pub download: Option<Download>,
    pub download_count: u64,
    pub aspect_ratios: Vec<String>,
    pub links: Vec<Link>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    pub label: String,
    pub url: String,
}

/// 네트워크 경계. 테스트에서는 가짜로 바꾼다.
pub trait Source {
    fn detail(&self, hud_id: &str) -> Result<HudDetail>;
    fn download(&self, hud_id: &str, d: &Download, to: &Path, progress: &dyn Fn(u64, u64)) -> Result<()>;
}

pub struct Site {
    agent: ureq::Agent,
}

impl Default for Site {
    fn default() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(15))
                .timeout_read(Duration::from_secs(30))
                .user_agent("SANDVICH-HUD-Launcher/0.1")
                .try_proxy_from_env(true)
                .build(),
        }
    }
}

impl Site {
    fn get(&self, url: &str) -> Result<ureq::Response> {
        self.agent.get(url).call().map_err(|e| match e {
            ureq::Error::Status(404, _) => Error::new("not_found", "tf2huds.dev에서 이 허드를 찾을 수 없습니다."),
            ureq::Error::Status(s, _) => Error::new("network", format!("tf2huds.dev가 오류를 돌려줬습니다 ({s}).")),
            ureq::Error::Transport(_) => Error::new("network", "tf2huds.dev에 연결할 수 없습니다. 인터넷 연결을 확인하세요."),
        })
    }

    fn page_data(&self, path: &str) -> Result<Value> {
        let body = self
            .get(&format!("{SITE}{path}"))?
            .into_string()
            .map_err(|_| Error::new("network", "응답을 읽는 중 연결이 끊겼습니다."))?;
        decode_page(&body)
    }

    pub fn catalog(&self) -> Result<Vec<HudSummary>> {
        let first = self.page_data("/huds/__data.json?page=1")?;
        let pages = first["count"].as_u64().ok_or_else(changed)?.min(200);
        let mut huds = parse_summaries(&first)?;
        for page in 2..=pages {
            huds.extend(parse_summaries(&self.page_data(&format!("/huds/__data.json?page={page}"))?)?);
        }
        Ok(huds)
    }
}

impl Source for Site {
    fn detail(&self, hud_id: &str) -> Result<HudDetail> {
        parse_detail(&self.page_data(&format!("/hud/{}/__data.json", encode(hud_id)))?)
    }

    fn download(&self, hud_id: &str, d: &Download, to: &Path, progress: &dyn Fn(u64, u64)) -> Result<()> {
        if d.bytes > MAX_DOWNLOAD {
            return Err(Error::new("too_large", "허드 파일이 비정상적으로 큽니다."));
        }
        let url = format!("{SITE}/hud/{}/static/{}", encode(hud_id), encode(&d.name));
        let mut body = self.get(&url)?.into_reader().take(MAX_DOWNLOAD);
        let mut file = std::fs::File::create(to)?;
        let (mut buf, mut done) = (vec![0u8; 64 * 1024], 0u64);
        loop {
            let n = body
                .read(&mut buf)
                .map_err(|_| Error::new("network", "다운로드 중 연결이 끊겼습니다."))?;
            if n == 0 {
                break;
            }
            std::io::Write::write_all(&mut file, &buf[..n])?;
            done += n as u64;
            progress(done, d.bytes);
        }
        if done != d.bytes {
            return Err(Error::new("network", "다운로드한 파일 크기가 맞지 않습니다. 다시 시도하세요."));
        }
        Ok(())
    }
}

fn changed() -> Error {
    Error::new("site_changed", "tf2huds.dev의 데이터 형식이 바뀐 것 같습니다. 앱 업데이트가 필요합니다.")
}

/// 경로 한 조각을 퍼센트 인코딩한다.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// SvelteKit 응답에서 마지막 데이터 노드를 꺼내 devalue 참조를 푼다.
pub fn decode_page(body: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(body).map_err(|_| changed())?;
    let flat = v["nodes"]
        .as_array()
        .and_then(|n| n.iter().rev().find_map(|n| n["data"].as_array()))
        .ok_or_else(changed)?;
    resolve(flat, 0, 0)
}

fn resolve(flat: &[Value], i: i64, depth: u8) -> Result<Value> {
    if i < 0 {
        return Ok(Value::Null); // undefined 등 특수값
    }
    if depth > 32 {
        return Err(changed());
    }
    let follow = |r: &Value| resolve(flat, r.as_i64().ok_or_else(changed)?, depth + 1);
    Ok(match flat.get(i as usize).ok_or_else(changed)? {
        Value::Object(o) => Value::Object(o.iter().map(|(k, r)| Ok((k.clone(), follow(r)?))).collect::<Result<_>>()?),
        // ["Date", "..."] 같은 태그 값
        Value::Array(a) if a.first().is_some_and(Value::is_string) => a.get(1).cloned().unwrap_or(Value::Null),
        Value::Array(a) => Value::Array(a.iter().map(follow).collect::<Result<_>>()?),
        v => v.clone(),
    })
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn image(hud_id: &str, v: &Value) -> Option<String> {
    Some(format!("{STATIC}/{}/img/{}", encode(hud_id), encode(v["name"].as_str()?)))
}

pub fn parse_summaries(page: &Value) -> Result<Vec<HudSummary>> {
    page["huds"]
        .as_array()
        .ok_or_else(changed)?
        .iter()
        .map(|h| {
            let id = h["id"].as_str().ok_or_else(changed)?.to_string();
            Ok(HudSummary {
                name: text(&h["name"]),
                author: text(&h["user"]["name"]),
                cover: image(&id, &h["cover"]),
                id,
            })
        })
        .collect()
}

pub fn parse_detail(page: &Value) -> Result<HudDetail> {
    let h = &page["hud"];
    let id = h["id"].as_str().ok_or_else(changed)?.to_string();
    let mut links = vec![Link { label: "tf2huds.dev".into(), url: format!("{SITE}/hud/{}", encode(&id)) }];
    let repo = &h["githubRepository"];
    if let (Some(owner), Some(name)) = (repo["githubUser"]["name"].as_str(), repo["name"].as_str()) {
        links.push(Link { label: "GitHub".into(), url: format!("https://github.com/{}/{}", encode(owner), encode(name)) });
    } else if let Some(u) = h["githubUrl"].as_str().filter(|u| !u.is_empty()) {
        links.push(Link { label: "GitHub".into(), url: u.into() });
    }
    if let Some(u) = h["discordUrl"].as_str().filter(|u| !u.is_empty()) {
        links.push(Link { label: "Discord".into(), url: u.into() });
    }
    let download = h["downloads"].as_array().and_then(|d| d.first()).map(|d| {
        Some(Download {
            id: d["id"].as_str()?.into(),
            name: d["name"].as_str()?.into(),
            bytes: d["bytes"].as_u64()?,
            date: text(&d["dateTime"]),
        })
    });
    let ratios = [("fourByThree", "4:3"), ("sixteenByNine", "16:9"), ("sixteenByTen", "16:10")];
    Ok(HudDetail {
        name: text(&h["name"]),
        author: text(&h["user"]["name"]),
        description: text(&h["description"]),
        screenshots: h["screenshots"].as_array().into_iter().flatten().filter_map(|s| image(&id, s)).collect(),
        download: match download {
            Some(None) => return Err(changed()),
            d => d.flatten(),
        },
        download_count: h["downloadCount"].as_u64().unwrap_or(0),
        aspect_ratios: ratios.iter().filter(|(k, _)| h[*k] == true).map(|(_, l)| l.to_string()).collect(),
        links,
        id,
    })
}
