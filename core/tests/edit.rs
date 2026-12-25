use sandvich_core::{assets::*, crosshair, custom::*, edit::*};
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
    // 게임이 쓰는 파일이 먼저, 기본값(안 보임)이 다음, 원본이 마지막
    let bases: Vec<&str> = layout.lines().filter(|l| l.starts_with("#base")).collect();
    assert_eq!(bases, ["#base \"../../../cfg/sandvich_hud.txt\"", "#base \"sandvich_crosshair.res\"", "#base \"hudlayout_sandvich_original.res\""]);
    assert_eq!(fs::canonicalize(hud.join("scripts/../../../cfg")).ok(), None);
    fs::create_dir_all(d.path().join("tf/cfg")).unwrap();
    assert_eq!(fs::canonicalize(hud.join("scripts/../../../cfg")).unwrap(), fs::canonicalize(d.path().join("tf/cfg")).unwrap());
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
        ("vtf", "materials/vgui/crosshairs", "crosshair5", &art),
    ])).unwrap();
    put(d.path(), &[("tf/cfg/scout.cfg", "bind x y; cl_crosshair_file \"crosshair5\" // c\ncl_crosshair_red 100\n")]);
    let big = vec![200u8; 128 * 128 * 4];
    let c = |id: &str| crosshair::Crosshair { id: id.into(), name: id.into(), spec: "{}".into(), rgba: STANDARD.encode(&red) };
    let mut s = crosshair::Store { list: vec![c("a"), crosshair::Crosshair { rgba: STANDARD.encode(&big), ..c("b") }], enabled: true, default: Some("a".into()), weapons: [("tf_weapon_knife".to_string(), "b".to_string())].into(), keys: Default::default() };
    put(d.path(), &[("tf/cfg/config.cfg", "bind \"F7\" \"exec sandvich_live\"\nbind \"F5\" \"screenshot\"\n")]);
    crosshair::save(&t, &s).unwrap();
    crosshair::sync(&t).unwrap();
    let pack = d.path().join("tf/custom").join(crosshair::PACK);
    let script = |w: &str| fs::read_to_string(pack.join(format!("scripts/{w}.txt"))).unwrap();
    assert!(script("tf_weapon_shotgun_pyro").contains("sandvich/sandvich_a_") && script("tf_weapon_knife").contains("sandvich/sandvich_b_"));
    assert!(script("tf_weapon_knife").contains("\"damage\"\t\"90\"") && !script("tf_weapon_knife").contains("sprites/crosshairs"));
    assert!(script("tf_weapon_knife").contains("\"width\"\t\"128\"") && script("tf_weapon_shotgun_pyro").contains("\"width\"\t\"64\""));
    let cfg = |n: &str| fs::read_to_string(pack.join(format!("cfg/{n}.cfg"))).unwrap();
    let main = cfg("sandvich_crosshair");
    assert!(main.contains("bind F8 \"exec sandvich_live\"") && main.contains("bind F9 \"sandvich_next\"") && main.contains("unbind F7") && !main.contains("F5"), "{main}");
    assert!(main.contains("cl_crosshair_scale 32"));
    let hud = || fs::read_to_string(d.path().join("tf/cfg/sandvich_hud.txt")).unwrap();
    assert_eq!(hud(), "");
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
    for w in list.split_whitespace().filter(|w| w.starts_with("replay/")) {
        let p = pack.join("materials/vgui").join(w);
        assert!(p.with_extension("vmt").is_file() && p.with_extension("vtf").is_file(), "{}", p.display());
    }
    let new = arts().into_iter().filter(|p| !old.contains(p)).map(|p| p.file_stem().unwrap().to_string_lossy().into_owned()).find(|n| n.starts_with("sandvich_a_")).unwrap();
    // 1080에서 32칸 그림: 칸은 15(=33픽셀), 그림 가운데가 화면 가운데
    let want = format!("x{{SandvichCrosshair{{visible 1 image replay/thumbnails/sandvich/{new} wide 15 tall 15 xpos cs-0.4848 ypos cs-0.4848}}}}");
    assert!(list.contains(&format!("alias sandvich_x0 \"sandvich_open; echo {want}; sandvich_show; alias sandvich_next sandvich_x1\"")), "{list}");
    assert_eq!(hud(), want);
    assert!(list.contains("alias sandvich_next sandvich_weapon\"") && cfg("sandvich_live").contains("sandvich_x0"));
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
    assert!(!pack.exists() && !d.path().join("tf/cfg/sandvich_hud.txt").exists() && t.data().join(crosshair::RESTORE).exists());
    s.list[0].id = "../x".into();
    assert!(crosshair::save(&t, &s).is_err());
}
