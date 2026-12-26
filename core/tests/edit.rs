use sandvich_core::{assets::*, crosshair, custom::*, edit::*, kv};
use std::{collections::BTreeMap, fs, path::Path};

fn put(root: &Path, files: &[(&str, &str)]) {
    for (p, body) in files {
        let p = root.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
}
fn game() -> (tempfile::TempDir, Tf2) {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), &[
        ("tf/gameinfo.txt", ""),
        ("tf/custom/h/info.vdf", "\"h\"{\"ui_version\" \"3\"}"),
        ("tf/custom/h/scripts/HudLayout.res", "#base \"base.res\"\n\"R\"{ HudWeaponAmmo { \"xpos\" \"r100\" [$WIN32] \"xpos\" \"1\" [$X360] ypos r80 wide 90 tall 40 } Dot { ControlName CExLabel labelText x visible 1 } MyCrosshair { ControlName CExLabel labelText x visible 1 } }"),
        ("tf/custom/h/scripts/base.res", "\"R\"{ HudPlayerStatus { xpos 0 ypos 0 wide f0 tall 480 } HudDeathNotice { xpos r640 ypos 10 wide 628 tall 400 TextFont F } }"),
        ("tf/custom/h/resource/ui/hudplayerhealth.res", "\"R\"{ HudPlayerHealth { xpos c-200 ypos r120 wide 100 tall 50 } PlayerStatusHealthValue { ControlName CExLabel labelText %Health% font F fgcolor White xpos 10 ypos 0 wide 80 tall 50 textAlignment center } }"),
        ("tf/custom/h/resource/ui/hudammoweapons.res", "\"R\"{ AmmoInClip { ControlName CExLabel visible 0 labelText %Ammo% font F xpos 0 ypos 0 wide 60 tall 40 } }"),
        ("tf/custom/h/resource/clientscheme.res", "Scheme{ Colors{ White \"255 255 255 255\" Red \"200 0 0 255\" } Fonts{ F{ 1{ name Foo tall 40 } } } }"),
        ("tf/custom/h/scripts/hudanimations_manifest.txt", "m{ file scripts/a.txt }"),
        ("tf/custom/h/scripts/mod_textures.txt", "m{ TextureData{ a{ file b } } }"),
        ("tf/custom/h/scripts/a.txt", "event HudHealthDyingPulse\n{\n Animate PlayerStatusHealthValue FgColor \"Red\" Linear 0.0 0.1\n RunEvent X 0.1\n}\nevent Other { Animate PlayerStatusHealthValue FgColor Red Linear 0 1 }"),
    ]);
    let t = Tf2::open(d.path()).unwrap();
    (d, t)
}
fn tree(d: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for e in fs::read_dir(d).unwrap().flatten() {
        if e.path().is_dir() { tree(&e.path(), out) } else { out.insert(e.path().display().to_string(), fs::read(e.path()).unwrap()); }
    }
}
fn read(d: &Path, p: &str) -> String { fs::read_to_string(d.join("tf/custom/h").join(p)).unwrap() }

#[test]
fn 덧씌우고_다시_바꾸고_완전히_되돌린다() {
    let (d, t) = game();
    let g = GameFiles::open(&t);
    let hud = d.path().join("tf/custom/h");
    let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
    tree(&hud, &mut a);
    let s = scene(&t, &g).unwrap();
    assert_eq!(s.elements[0].colors["low"], [200, 0, 0, 255]);
    assert!(s.elements.iter().find(|e| e.id == "uber").unwrap().locked.is_some());
    let font = Some(FontRef { family: "Bebas Neue".into(), source: "bundled".into() });
    let tw = |dx| Tweaks::from([
        ("health".to_string(), Tweak { dx, dy: -10., scale: Some(2.), font: font.clone(), colors: [("low".to_string(), [1, 2, 3, 255])].into(), ..Default::default() }),
        ("ammo".to_string(), Tweak { hidden: true, ..Default::default() }),
        ("uber".to_string(), Tweak { dx: 5., ..Default::default() }),
    ]);
    save(&t, &s.key, tw(30.)).unwrap();
    assert_eq!(sync(&t, true).unwrap(), ["uber"]);
    let health = read(d.path(), "resource/ui/hudplayerhealth.res");
    assert!(health.contains("\"xpos\"\t\"c-220\"") && health.contains("#base \"hudplayerhealth_sandvich_original.res\""), "{health}");
    let layout = read(d.path(), "scripts/HudLayout.res");
    assert!(layout.contains("9999") && layout.contains("MyCrosshair") && !layout.contains("\"Dot\""));
    // 허드에 mod_textures가 있으면 거기에도 끼운다
    let tex = read(d.path(), "scripts/mod_textures.txt");
    assert!(tex.contains("#base \"../../../cfg/sandvich_crosshair.txt\"\r\n#base \"mod_textures_sandvich_original.txt\""), "{tex}");
    let scheme = read(d.path(), "resource/clientscheme.res");
    assert!(scheme.contains("Bebas Neue") && scheme.contains("\"tall\"\t\"80\""), "{scheme}");
    assert!(hud.join("resource/sandvich/BebasNeue.ttf").is_file());
    let anim = read(d.path(), "scripts/sandvich_hudanimations.txt");
    assert!(anim.contains("FgColor \"1 2 3 255\" Linear") && anim.contains("RunEvent X 0.1") && !anim.contains("Other"), "{anim}");
    // 다시 읽어도 원본 기준이라 수정이 겹쳐 쌓이지 않는다
    assert_eq!(scene(&t, &g).unwrap().elements[0].pivot, s.elements[0].pivot);
    save(&t, &s.key, tw(40.)).unwrap();
    sync(&t, true).unwrap();
    assert!(read(d.path(), "resource/ui/hudplayerhealth.res").contains("c-210"));
    save(&t, &s.key, Tweaks::new()).unwrap();
    sync(&t, false).unwrap();
    tree(&hud, &mut b);
    assert_eq!(a, b);
}

#[test]
fn 이상한_값은_저장하지_않는다() {
    let (_d, t) = game();
    let bad = |tw: Tweak| save(&t, "h", Tweaks::from([("health".to_string(), tw)])).is_err();
    assert!(bad(Tweak { dx: f32::NAN, ..Default::default() }));
    assert!(bad(Tweak { scale: Some(0.), ..Default::default() }));
    assert!(bad(Tweak { font: Some(FontRef { family: "a\"\n}".into(), source: "system".into() }), ..Default::default() }));
}

fn vpk(files: &[(&str, &str, &str, &[u8])]) -> Vec<u8> {
    let (mut tree, mut data): (Vec<u8>, Vec<u8>) = (vec![], vec![]);
    for (ext, dir, name, body) in files {
        tree.extend(format!("{ext}\0{dir}\0{name}\0").bytes());
        tree.extend([0u8; 6]);
        tree.extend(0x7fffu16.to_le_bytes());
        tree.extend((data.len() as u32).to_le_bytes());
        tree.extend((body.len() as u32).to_le_bytes());
        tree.extend(0xffffu16.to_le_bytes());
        tree.extend(b"\0\0");
        data.extend(*body);
    }
    tree.push(0);
    let mut v = [0x55aa1234u32, 1, tree.len() as u32].iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
    v.extend(tree);
    v.extend(data);
    v
}

#[test]
fn 무기별_크로스헤어를_만들고_찾고_지운다() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let (d, t) = game();
    let weapon = b"WeaponData { \"damage\" \"90\" TextureData { \"crosshair\" { file sprites/crosshairs x 32 } \"weapon\" { file a } } }";
    let red: Vec<u8> = [255, 0, 0, 128].repeat(64 * 64);
    let art = encode_vtf(&Image { w: 64, h: 64, rgba: red.clone() });
    fs::write(d.path().join("tf/tf2_misc_dir.vpk"), vpk(&[
        ("txt", "scripts", "tf_weapon_shotgun_pyro", weapon), ("txt", "scripts", "tf_weapon_knife", weapon),
        ("txt", "scripts", "mod_textures", b"m { TextureData { crosshair_default { file old } other { file keep } } }"),
        ("vtf", "materials/vgui/crosshairs", "crosshair5", &art),
    ])).unwrap();
    put(d.path(), &[("tf/cfg/scout.cfg", "bind x y; cl_crosshair_file \"crosshair5\" // c\ncl_crosshair_red 100\n")]);
    let big = vec![200u8; 256 * 256 * 4];
    let c = |id: &str| crosshair::Crosshair { id: id.into(), name: id.into(), spec: "{}".into(), rgba: STANDARD.encode(&red) };
    let mut s = crosshair::Store { list: vec![c("a"), crosshair::Crosshair { rgba: STANDARD.encode(&big), ..c("b") }], enabled: true, default: Some("a".into()), weapons: [("tf_weapon_knife".to_string(), "b".to_string())].into(), keys: Default::default() };
    put(d.path(), &[("tf/cfg/config.cfg", "bind \"F7\" \"exec sandvich_live\"\nbind \"F5\" \"screenshot\"\n")]);
    crosshair::save(&t, &s).unwrap();
    crosshair::sync(&t).unwrap();
    let pack = d.path().join("tf/custom").join(crosshair::PACK);
    let script = |w: &str| fs::read_to_string(pack.join(format!("scripts/{w}.txt"))).unwrap();
    assert!(!script("tf_weapon_shotgun_pyro").to_lowercase().contains("crosshair") && script("tf_weapon_shotgun_pyro").contains("\"weapon\"") && script("tf_weapon_knife").contains("sandvich/sandvich_b_"));
    assert!(script("tf_weapon_knife").contains("\"damage\"\t\"90\"") && !script("tf_weapon_knife").contains("sprites/crosshairs"));
    assert!(script("tf_weapon_knife").contains("\"width\"\t\"256\""));
    let cfg = |n: &str| fs::read_to_string(pack.join(format!("cfg/{n}.cfg"))).unwrap();
    let main = cfg("sandvich_crosshair");
    assert!(main.contains("bind F8 \"exec sandvich_live\"") && main.contains("bind F9 \"sandvich_next\"") && main.contains("unbind F7") && !main.contains("F5"), "{main}");
    assert!(main.contains("cl_crosshair_scale 32"));
    let live = || fs::read_to_string(d.path().join("tf/cfg/sandvich_crosshair.txt")).unwrap();
    assert!(live().contains("sandvich_a_") && live().contains("width 64"));
    // 게임처럼 #base를 따라 읽으면 우리 그림이 이기고 나머지는 원본 그대로다
    let game_reads = || {
        let read = |p: &str| fs::read(if p.starts_with("cfg/") { d.path().join("tf").join(p) } else { pack.join(p) }).ok();
        let top = kv::decode(&read("scripts/mod_textures.txt").unwrap());
        let mut out = kv::Block::default();
        for b in kv::parse(&top).1 {
            assert!(fs::canonicalize(pack.join("scripts").join(&b)).is_ok(), "{b}");
            let f = kv::load(&read, &if b.contains("cfg/") { format!("cfg/{}", b.rsplit('/').next().unwrap()) } else { format!("scripts/{b}") }).unwrap();
            for (k, v) in f.root.block("TextureData").unwrap().blocks() {
                if out.block(k).is_none() { *out.block_mut(k) = v.clone(); }
            }
        }
        (out.block("crosshair_default").unwrap().text("file").unwrap().to_string(), out.block("other").unwrap().text("file").unwrap().to_string())
    };
    assert!(game_reads().0.contains("sandvich_a_") && game_reads().1 == "keep");
    assert!(cfg("sandvich_live").contains("sandvich_x0"));
    assert_eq!(crosshair::taken(&t).keys().collect::<Vec<_>>(), ["F5"]);
    let arts = || -> Vec<std::path::PathBuf> { fs::read_dir(pack.join("materials/vgui/crosshairs")).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().unwrap() == "vtf").collect() };
    let art_of = |n: &str| arts().into_iter().find(|p| p.file_name().unwrap().to_string_lossy().starts_with(n)).unwrap();
    let back = decode_vtf(&fs::read(art_of("sandvich_a_")).unwrap()).unwrap();
    assert_eq!(back.rgba, red);
    // 게임이 켜진 채로 고치고 추가: 예전 그림은 두고 새 이름으로 넣는다
    let old = arts();
    s.list[0].rgba = STANDARD.encode([9u8, 9, 9, 255].repeat(32 * 32));
    s.list.push(c("c"));
    crosshair::save(&t, &s).unwrap();
    assert!(crosshair::live(&t, Some("a")).unwrap());
    assert!(old.iter().all(|p| p.exists()) && arts().len() == 4, "{:?}", arts());
    let list = cfg("sandvich_list");
    // 이름이 가리키는 곳에 실제로 그림이 있어야 한다
    for w in list.split_whitespace().filter(|w| w.starts_with("vgui/")) {
        let p = pack.join("materials").join(w);
        assert!(p.with_extension("vmt").is_file() && p.with_extension("vtf").is_file(), "{}", p.display());
    }
    let new = arts().into_iter().filter(|p| !old.contains(p)).map(|p| p.file_stem().unwrap().to_string_lossy().into_owned()).find(|n| n.starts_with("sandvich_a_")).unwrap();
    let want = format!("x{{TextureData{{crosshair_default{{file vgui/replay/thumbnails/sandvich/{new} x 0 y 0 width 32 height 32}}}}}}");
    assert!(list.contains(&format!("alias sandvich_x0 \"sandvich_open; echo {want}; exec sandvich_done; alias sandvich_next sandvich_x1\"")), "{list}");
    assert!(list.contains("alias sandvich_next sandvich_x0\"") && list.ends_with("alias sandvich_next sandvich_x1\r\n"));
    assert_eq!(live(), want);
    assert!(game_reads().0.ends_with(&new) && cfg("sandvich_live").contains("sandvich_x0"));
    s.keys.next = "F8".into();
    assert!(crosshair::save(&t, &s).is_err());
    s.keys.next = "a; quit".into();
    assert!(crosshair::save(&t, &s).is_err());
    s.keys.next = "F9".into();
    let f = crosshair::find(&t);
    assert_eq!((f.len(), f[0].source.as_str()), (1, "cfg/scout.cfg"));
    s.enabled = false;
    crosshair::save(&t, &s).unwrap();
    crosshair::sync(&t).unwrap();
    assert!(!pack.exists() && !d.path().join("tf/cfg/sandvich_crosshair.txt").exists());
    s.list[0].id = "../x".into();
    assert!(crosshair::save(&t, &s).is_err());
}

/// 게임 VPK 안의 기본 허드와 비슷한 파일
fn default_hud() -> Vec<(&'static str, &'static str, &'static str, &'static [u8])> {
    vec![
        ("res", "scripts", "hudlayout", b"\"Resource/HudLayout.res\"{ HudPlayerStatus { fieldName HudPlayerStatus visible 1 enabled 1 xpos 0 ypos 0 wide f0 tall 480 } HudWeaponAmmo { visible 1 xpos r95 xpos_minmode r85 ypos r55 ypos_minmode r36 wide 94 tall 45 } HudMedicCharge { visible 1 xpos r265 ypos r55 wide 160 tall 50 } HudDeathNotice { visible 1 xpos r640 ypos 16 wide 628 tall 468 LineHeight 16 IconScale 0.35 TextFont Default } CDamageAccountPanel { visible 1 xpos 0 ypos 0 wide f0 tall 480 } }"),
        ("res", "resource/ui", "hudplayerhealth", b"\"Resource/UI/HudPlayerHealth.res\"{ HudPlayerHealth { ControlName EditablePanel fieldName HudPlayerHealth xpos 0 ypos r120 wide 250 tall 120 visible 1 } PlayerStatusHealthImage { ControlName ImagePanel xpos 75 ypos 35 wide 51 tall 51 zpos 4 visible 1 } PlayerStatusHealthValue { ControlName CExLabel xpos 76 ypos 52 zpos 5 wide 50 tall 18 visible 1 labelText %Health% textAlignment center font HudClassHealth fgcolor TanDark } }"),
        ("res", "resource/ui", "hudammoweapons", b"R{ AmmoInClip { ControlName CExLabel font HudFontGiantBold fgcolor TanLight xpos 4 ypos 0 zpos 5 wide 55 tall 40 visible 0 labelText %Ammo% textAlignment south-east } }"),
        ("res", "resource/ui", "hudmediccharge", b"R{ ChargeLabel { ControlName CExLabel font HudFontSmallest xpos 25 ypos 12 zpos 2 wide 100 tall 15 visible 1 labelText #TF_Ubercharge textAlignment left fgcolor TanLight } ChargeMeter { ControlName ContinuousProgressBar xpos 25 ypos 23 wide 90 tall 12 visible 1 } }"),
        ("res", "resource/ui", "huddamageaccount", b"R{ DamageAccountValue { ControlName CExLabel xpos c-119 ypos 312 wide 100 tall 26 visible 1 labelText %metal% font HudFontMedium fgcolor TanLight } }"),
        ("res", "resource", "clientscheme", b"Scheme{ Colors{ TanDark \"117 107 94 255\" TanLight \"235 226 202 255\" } Fonts{ HudClassHealth{ 1{ name \"TF2 Build\" tall 18 } } HudFontGiantBold{ 1{ name \"TF2 Build\" tall 44 } } HudFontSmallest{ 1{ name TF2 tall 11 } } HudFontMedium{ 1{ name \"TF2 Build\" tall 24 } } Default{ 1{ name Verdana tall 12 } } } }"),
    ]
}

#[test]
fn tf2_기본_허드를_편집하고_순정으로_돌아간다() {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), &[("tf/gameinfo.txt", "")]);
    let pak = d.path().join("tf/tf2_misc_dir.vpk");
    fs::write(&pak, vpk(&default_hud())).unwrap();
    let before = fs::read(&pak).unwrap();
    let t = Tf2::open(d.path()).unwrap();
    assert_eq!(scene(&t, &GameFiles::open(&t)).err().unwrap().code, "no_hud");
    start_default(&t).unwrap();
    let hud = d.path().join("tf/custom/sandvich_default_hud");
    let files = |out: &mut BTreeMap<String, Vec<u8>>| tree(&hud, out);
    let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
    files(&mut a);
    let s = scene(&t, &GameFiles::open(&t)).unwrap();
    assert_eq!((s.hud.as_str(), s.key.as_str()), ("TF2 기본 허드", DEFAULT_HUD));
    assert!(s.elements.iter().all(|e| e.locked.is_none()), "{:?}", s.elements.iter().filter(|e| e.locked.is_some()).map(|e| e.id).collect::<Vec<_>>());
    let all: Tweaks = s.elements.iter().map(|e| (e.id.to_string(), Tweak { dx: 20., dy: -30., ..Default::default() })).collect();
    save(&t, &s.key, all).unwrap();
    assert!(sync(&t, false).unwrap().is_empty());
    let read = |p: &str| fs::read_to_string(hud.join(p)).unwrap();
    let health = read("resource/ui/hudplayerhealth.res");
    assert!(health.contains("\"xpos\"\t\"20\"") && health.contains("\"ypos\"\t\"330\""), "{health}");
    assert!(read("resource/ui/hudplayerhealth_sandvich_original.res").contains("HudClassHealth"));
    // minmode에서도 고친 자리에 나온다
    let layout = read("scripts/hudlayout.res");
    assert!(layout.contains("\"xpos\"\t\"r75\"") && layout.contains("\"xpos_minmode\"\t\"r75\""), "{layout}");
    save(&t, &s.key, Tweaks::new()).unwrap();
    sync(&t, false).unwrap();
    files(&mut b);
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    // 끄면 순정, 다시 시작하면 새로 만들지 않고 이어서 쓴다
    t.disable_all_huds().unwrap();
    assert!(t.active_hud().unwrap().is_none() && !hud.exists());
    start_default(&t).unwrap();
    assert_eq!(t.list().unwrap().len(), 1);
    assert_eq!(start_default(&t).unwrap_err().code, "conflict");
    assert_eq!(fs::read(&pak).unwrap(), before);
}
