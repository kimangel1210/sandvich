use sandvich_core::{catalog::*, custom::*, play::*, steam, Error, Result};
use std::{cell::Cell, fs, io::Write, path::Path};

const INFO: &str = "\"myhud\"\n{\n \"name\" \"x\" // 주석\n \"ui_version\" \"3\"\n}";

fn put(root: &Path, files: &[(&str, &str)]) {
    for (p, body) in files {
        let p = root.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
}
fn game_dir() -> (tempfile::TempDir, Tf2) {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), &[
        ("tf/gameinfo.txt", ""),
        ("tf/custom/readme.txt", ""),
        ("tf/custom/oldhud/info.vdf", INFO),
        ("tf/custom/oldhud/cfg/mine.cfg", "내 설정"),
        ("tf/custom/hitsound/sound/ui/hitsound.wav", "x"),
        ("tf/custom/workshop/a.bsp", "x"),
    ]);
    let t = Tf2::open(d.path()).unwrap();
    (d, t)
}
fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (n, b) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

struct Fake { zip: Vec<u8>, version: &'static str, downloads: Cell<u32> }
impl Fake {
    fn new(files: &[(&str, &str)]) -> Self { Self { zip: zip(files), version: "v1", downloads: Cell::new(0) } }
}
impl Source for Fake {
    fn detail(&self, id: &str) -> Result<HudDetail> {
        Ok(HudDetail {
            id: id.into(), name: id.into(), author: "".into(), description: "".into(), screenshots: vec![],
            download: Some(Download { id: self.version.into(), name: "a.zip".into(), bytes: self.zip.len() as u64, date: "".into() }),
            download_count: 0, aspect_ratios: vec![], links: vec![],
        })
    }
    fn download(&self, _: &str, _: &Download, to: &Path, _: &dyn Fn(u64, u64)) -> Result<()> {
        self.downloads.set(self.downloads.get() + 1);
        fs::write(to, &self.zip).map_err(Error::from)
    }
}
#[derive(Default)]
struct FakeGame { running: Cell<bool>, closed: Cell<bool>, launched: Cell<bool> }
impl Game for FakeGame {
    fn running(&self) -> bool { self.running.get() }
    fn close(&self) -> Result<()> { self.running.set(false); self.closed.set(true); Ok(()) }
    fn launch(&self) -> Result<()> { self.launched.set(true); Ok(()) }
}
fn req(target: Target) -> Request { Request { target, launch: true, close_game: false, variant: None, tune: true } }
fn hud(id: &str) -> Target { Target::Hud { id: id.into(), update: false } }
fn active(t: &Tf2) -> Vec<String> {
    t.list().unwrap().into_iter().filter(|i| i.is_hud && i.enabled).map(|i| i.name).collect()
}
fn go(t: &Tf2, s: &Fake, g: &FakeGame, r: &Request) -> Result<Outcome> { play(t, s, g, r, &|_| {}) }

#[test]
fn 원클릭으로_받아서_적용하고_실행한다() {
    let (d, t) = game_dir();
    // BearHUD처럼 폴더가 이중인 압축
    let s = Fake::new(&[("w/bear/info.vdf", INFO), ("w/bear/resource/ui/a.res", "a"), ("w/bear/#opt/x/scripts/hudlayout.res", "")]);
    let g = FakeGame::default();
    assert_eq!(go(&t, &s, &g, &req(hud("bear"))).unwrap(), Outcome::Launched);
    assert!(g.launched.get());
    assert_eq!(active(&t), ["bear"]);
    assert!(d.path().join("tf/custom/bear/resource/ui/a.res").is_file());
    assert!(d.path().join("tf/custom/hitsound").is_dir() && d.path().join("tf/custom/workshop").is_dir());
    // 기존 허드는 수정한 내용까지 보관되고, 다시 켤 수 있다
    let old = t.list().unwrap().into_iter().find(|i| i.name == "oldhud").unwrap();
    assert!(!old.enabled);
    go(&t, &s, &g, &req(Target::Item { id: old.id })).unwrap();
    assert_eq!(active(&t), ["oldhud"]);
    assert_eq!(fs::read_to_string(d.path().join("tf/custom/oldhud/cfg/mine.cfg")).unwrap(), "내 설정");
    // 받아둔 허드는 다시 받지 않는다
    go(&t, &s, &g, &req(hud("bear"))).unwrap();
    assert_eq!((active(&t), s.downloads.get()), (vec!["bear".to_string()], 1));
}

#[test]
fn 업데이트하면_이전_버전이_보관된다() {
    let (d, t) = game_dir();
    let mut s = Fake::new(&[("h/info.vdf", INFO)]);
    let g = FakeGame::default();
    go(&t, &s, &g, &req(hud("h"))).unwrap();
    put(d.path(), &[("tf/custom/h/mine.txt", "수정")]);
    s.version = "v2";
    go(&t, &s, &g, &req(Target::Hud { id: "h".into(), update: true })).unwrap();
    let all: Vec<_> = t.list().unwrap().into_iter().filter(|i| i.name == "h").collect();
    assert_eq!(all.len(), 2);
    assert_eq!(t.installed("h").unwrap().unwrap().marker.unwrap().download_id, "v2");
    assert!(all.iter().any(|i| !i.enabled && i.paths[0].join("mine.txt").is_file()));
}

#[test]
fn 다운로드만_하면_보관되고_적용되지_않는다() {
    let (_d, t) = game_dir();
    let s = Fake::new(&[("z/16x9/info.vdf", INFO), ("z/4x3/info.vdf", INFO)]);
    let get = |v| download(&t, &s, "a", v, &|_| {}).unwrap();
    assert!(matches!(get(None), Outcome::ChooseVariant { .. }));
    assert_eq!(get(Some("z/4x3")), Outcome::Downloaded);
    assert_eq!(active(&t), ["oldhud"]);
    let got = t.installed("a").unwrap().unwrap();
    assert_eq!((got.name.as_str(), got.enabled), ("4x3", false));
    // 나중에 플레이하면 다시 받지 않는다
    go(&t, &s, &FakeGame::default(), &req(hud("a"))).unwrap();
    assert_eq!((active(&t), s.downloads.get()), (vec!["4x3".to_string()], 1));
    // 압축이 잘못되면 아무것도 남지 않는다
    let e = download(&t, &Fake::new(&[("x.txt", "")]), "b", None, &|_| {}).unwrap_err();
    assert_eq!((e.code, t.installed("b").unwrap().is_none()), ("no_hud", true));
}

#[test]
fn 게임이_켜져_있으면_먼저_묻는다() {
    let (_d, t) = game_dir();
    let s = Fake::new(&[("info.vdf", INFO)]);
    let g = FakeGame::default();
    g.running.set(true);
    assert_eq!(go(&t, &s, &g, &req(hud("a"))).unwrap(), Outcome::NeedsClose);
    assert_eq!((s.downloads.get(), active(&t)), (0, vec!["oldhud".to_string()]));
    assert_eq!(go(&t, &s, &g, &req(Target::Current)).unwrap(), Outcome::AlreadyRunning);
    let r = Request { close_game: true, ..req(hud("a")) };
    assert_eq!(go(&t, &s, &g, &r).unwrap(), Outcome::Launched);
    assert!(g.closed.get());
    assert_eq!(active(&t), ["myhud"]); // 폴더 없이 압축된 허드는 info.vdf의 이름을 쓴다
}

#[test]
fn 실패하면_기존_허드와_게임이_그대로다() {
    for (files, code) in [
        (vec![("../../evil.txt", "x")], "bad_archive"),
        (vec![("readme.txt", "x")], "no_hud"),
        // 허드가 아닌 항목과 이름이 겹침: 이미 보관한 허드를 되돌려야 한다
        (vec![("hitsound/info.vdf", INFO)], "conflict"),
    ] {
        let (d, t) = game_dir();
        let g = FakeGame::default();
        let e = go(&t, &Fake::new(&files), &g, &req(hud("a"))).unwrap_err();
        assert_eq!(e.code, code);
        assert_eq!(active(&t), ["oldhud"]);
        assert!(!g.launched.get() && !d.path().join("evil.txt").exists());
    }
    let (_d, t) = game_dir();
    let s = Fake { zip: b"<html>".to_vec(), version: "v", downloads: Cell::new(0) };
    assert_eq!(go(&t, &s, &FakeGame::default(), &req(hud("a"))).unwrap_err().code, "bad_archive");
}

#[test]
fn 여러_버전이_든_압축은_고르게_한다() {
    let (_d, t) = game_dir();
    let s = Fake::new(&[("z/16x9/info.vdf", INFO), ("z/4x3/info.vdf", INFO)]);
    let g = FakeGame::default();
    let names = vec!["z/16x9".to_string(), "z/4x3".to_string()];
    assert_eq!(go(&t, &s, &g, &req(hud("a"))).unwrap(), Outcome::ChooseVariant { names });
    assert_eq!(active(&t), ["oldhud"]);
    let r = Request { variant: Some("z/4x3".into()), ..req(hud("a")) };
    go(&t, &s, &g, &r).unwrap();
    assert_eq!((active(&t), s.downloads.get()), (vec!["4x3".to_string()], 1));
}

#[test]
fn 기본_허드로_돌아갈_수_있다() {
    let (_d, t) = game_dir();
    go(&t, &Fake::new(&[]), &FakeGame::default(), &req(Target::Default)).unwrap();
    assert!(active(&t).is_empty());
    assert_eq!(t.list().unwrap().len(), 2);
}

fn vpk(files: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut tree = vec![];
    for (ext, dir, name) in files {
        tree.extend(format!("{ext}\0{dir}\0{name}\0").bytes());
        tree.extend([0u8; 4]); // crc
        tree.extend([3, 0]); // preload 길이
        tree.extend([0u8; 10]);
        tree.extend([0xff, 0xff]);
        tree.extend(b"abc\0\0");
    }
    tree.push(0);
    let mut v = 0x55aa1234u32.to_le_bytes().to_vec();
    v.extend(1u32.to_le_bytes());
    v.extend((tree.len() as u32).to_le_bytes());
    v.extend(tree);
    v
}

#[test]
fn vpk를_구분하고_분할_파일을_함께_옮긴다() {
    let (d, t) = game_dir();
    let c = d.path().join("tf/custom");
    fs::write(c.join("mod_dir.vpk"), vpk(&[("wav", "sound", "a")])).unwrap();
    fs::write(c.join("mod_000.vpk"), "x").unwrap();
    fs::write(c.join("vhud.vpk"), vpk(&[("vtf", "materials", "a"), ("res", "scripts", "hudlayout")])).unwrap();
    assert_eq!(active(&t), ["oldhud", "vhud.vpk"]);
    let m = t.item("on/mod_dir.vpk").unwrap();
    assert!(!m.is_hud);
    t.disable(&m).unwrap();
    assert!(!c.join("mod_dir.vpk").exists() && !c.join("mod_000.vpk").exists());
    let m = t.list().unwrap().into_iter().find(|i| i.name == "mod_dir.vpk").unwrap();
    t.enable(&m).unwrap();
    assert!(c.join("mod_dir.vpk").exists() && c.join("mod_000.vpk").exists());
    assert!(t.item("on/../../gameinfo.txt").is_err());
}

#[test]
fn 다른_드라이브의_라이브러리에서_tf2를_찾는다() {
    let (steam, lib) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    put(lib.path(), &[("steamapps/common/Team Fortress 2/tf/gameinfo.txt", "")]);
    let vdf = format!("\"libraryfolders\"{{\"0\"{{\"path\" \"{}\"}}}}", lib.path().display().to_string().replace('\\', "\\\\"));
    put(steam.path(), &[("steamapps/libraryfolders.vdf", &vdf)]);
    assert_eq!(steam::detect_in(steam.path()).unwrap(), lib.path().join("steamapps/common/Team Fortress 2"));
}

#[test]
fn 근처_폴더를_골라도_tf2를_찾는다() {
    let d = tempfile::tempdir().unwrap();
    let game = d.path().join("SteamLibrary/steamapps/common/Team Fortress 2");
    // gameinfo.txt가 없어도 다른 게임 파일로 알아본다
    put(&game, &[("tf/tf2_misc_dir.vpk", ""), ("tf/custom/x/a.txt", "")]);
    for p in ["", "tf", "tf/custom", "..", "../..", "../../..", "../../../.."] {
        assert_eq!(Tf2::locate(&fs::canonicalize(game.join(p)).unwrap()).unwrap().root(), fs::canonicalize(&game).unwrap(), "{p}");
    }
    let other = tempfile::tempdir().unwrap();
    put(other.path(), &[("Dota/x", "")]);
    let e = Tf2::locate(other.path()).err().unwrap();
    assert!(e.message.contains("Dota") && e.message.contains(&*other.path().to_string_lossy()));
}

#[test]
fn 예전_형식과_다른_설치_이름도_찾는다() {
    let (steam, lib) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    put(lib.path(), &[("steamapps/common/TF2 새폴더/tf/gameinfo.txt", ""), ("steamapps/appmanifest_440.acf", "\"AppState\"{\"installdir\" \"TF2 새폴더\"}")]);
    put(steam.path(), &[("config/libraryfolders.vdf", &format!("\"LibraryFolders\"{{\"1\" \"{}\"}}", lib.path().display()))]);
    assert_eq!(steam::detect_in(steam.path()).unwrap(), lib.path().join("steamapps/common/TF2 새폴더"));
}

#[test]
fn 사이트_데이터를_해석한다() {
    let page = decode_page(include_str!("fixtures/list.json")).unwrap();
    let huds = parse_summaries(&page).unwrap();
    assert_eq!(huds.len(), 12);
    assert_eq!((huds[0].id.as_str(), huds[0].author.as_str()), ("-Middle-Mann", "pothead"));
    assert_eq!(huds[1].cover.as_deref(), Some("https://static.tf2huds.dev/2010-2011-Main-Menu/img/Saxxy%20Awards%20Theme.png"));
    let d = parse_detail(&decode_page(include_str!("fixtures/detail.json")).unwrap()).unwrap();
    assert_eq!(d.download.unwrap().name, "twelvefHUD.zip");
    assert_eq!(d.aspect_ratios, ["16:9"]);
    assert_eq!(decode_page("<html>").unwrap_err().code, "site_changed");
}
