//! 실제 허드 zip으로 편집을 검증한다: 덧씌운 뒤 다시 읽은 결과가 계산과 같은지,
//! 되돌리면 파일이 원래와 똑같은지.
//! cargo run -p sandvich-core --example try_edit -- [--json 폴더] a.zip b.zip
use sandvich_core::{archive, assets::GameFiles, custom::Tf2, edit::*};
use std::{collections::BTreeMap, fs, path::Path};

fn tree(d: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for e in fs::read_dir(d).unwrap().flatten() {
        if e.path().is_dir() { tree(&e.path(), out) } else { out.insert(e.path().display().to_string(), fs::read(e.path()).unwrap()); }
    }
}
const W: f32 = 480. * 16. / 9.;
fn mains(s: &Scene, id: &str) -> Vec<(String, [f32; 4], f32, [u8; 4])> {
    let e = s.elements.iter().find(|e| e.id == id).unwrap();
    e.parts.iter().filter(|p| p.main || id == "killfeed").map(|p| {
        let tall = p.font.as_ref().and_then(|f| s.fonts.get(f)).map_or(0., |f| f.tall);
        (p.name.clone(), [p.rect.x.0 * W + p.rect.x.1, p.rect.y, p.rect.w.0 * W + p.rect.w.1, p.rect.h], tall, p.color)
    }).collect()
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let json = (args[0] == "--json").then(|| { args.remove(0); args.remove(0) });
    let mut bad = 0;
    for zip in args {
        let root = std::env::temp_dir().join(format!("sandvich-edit-{}", std::process::id()));
        fs::create_dir_all(root.join("tf/custom")).unwrap();
        fs::write(root.join("tf/gameinfo.txt"), "").unwrap();
        archive::extract(Path::new(&zip), &root.join("x")).unwrap();
        let hud = archive::find_huds(&root.join("x"), "hud").unwrap().remove(0);
        let dir = root.join("tf/custom").join(&hud.name);
        fs::rename(&hud.path, &dir).unwrap();
        let tf2 = Tf2::open(&root).unwrap();
        let game = GameFiles::open(&tf2);
        let before = scene(&tf2, &game).unwrap();
        println!("== {}", hud.name);
        for e in &before.elements {
            println!("  {:9} {} parts {:2} main {} images {} pivot {:?} colors {:?}", e.id, if e.locked.is_some() { "잠김" } else { "ok  " }, e.parts.len(),
                e.parts.iter().filter(|p| p.main).count(), e.parts.iter().filter(|p| p.image.is_some()).count(), e.pivot, e.colors);
        }
        if let Some(d) = &json {
            fs::write(Path::new(d).join(format!("{}.json", hud.name)), serde_json::to_vec(&before).unwrap()).unwrap();
        }
        let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
        tree(&dir, &mut a);
        let (dx, dy, k) = (37., -52., 1.5);
        let mut t = Tweaks::new();
        for e in before.elements.iter().filter(|e| e.locked.is_none()) {
            t.insert(e.id.into(), Tweak { dx, dy, scale: Some(k), colors: [("normal".into(), [1, 2, 3, 255]), ("low".into(), [9, 8, 7, 255])].into(), ..Default::default() });
        }
        save(&tf2, &before.key, t).unwrap();
        let skipped = sync(&tf2, true).unwrap();
        // 기록을 치우면 덧씌운 결과를 게임처럼 읽게 된다
        let j = dir.join(".sandvich_edit.json");
        fs::rename(&j, root.join("j")).unwrap();
        let after = scene(&tf2, &game).unwrap();
        fs::rename(root.join("j"), &j).unwrap();
        for e in before.elements.iter().filter(|e| e.locked.is_none()) {
            let (m0, m1) = (mains(&before, e.id), mains(&after, e.id));
            if m0.len() != m1.len() { bad += 1; println!("  !! {} 부품 수 {} -> {}", e.id, m0.len(), m1.len()); continue; }
            for (p, q) in m0.iter().zip(&m1) {
                let kk = if p.1[2] >= W * 0.8 { 1. } else { k };
                let [cx, cy] = e.pivot;
                let want = [if kk == 1. { p.1[0] + dx } else { cx + k * (p.1[0] - cx) + dx }, cy + k * (p.1[1] - cy) + dy, p.1[2] * kk, p.1[3] * k];
                let off = want.iter().zip(q.1).map(|(a, b)| (a - b).abs()).fold(0., f32::max);
                let tall = (p.2 * k - q.2).abs();
                let color = e.id == "killfeed" || q.3 == [1, 2, 3, 255];
                if (off > 2.5 && e.id != "killfeed") || tall > 1. || !color { bad += 1; println!("  !! {} {} want {want:?} got {:?} tall {} -> {} color {:?}", e.id, p.0, q.1, p.2, q.2, q.3); }
            }
        }
        save(&tf2, &before.key, Tweaks::new()).unwrap();
        sync(&tf2, false).unwrap();
        tree(&dir, &mut b);
        if a != b { bad += 1; println!("  !! 되돌린 결과가 원본과 다름: {:?}", a.keys().filter(|k| a.get(*k) != b.get(*k)).chain(b.keys().filter(|k| !a.contains_key(*k))).take(5).collect::<Vec<_>>()); }
        println!("  건너뜀 {skipped:?}");
        fs::remove_dir_all(root).unwrap();
    }
    println!("문제 {bad}개");
}
