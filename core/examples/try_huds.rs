//! 실제 사이트에서 허드를 받아 임시 TF2 폴더에 적용해 본다.
//! cargo run -p sandvich-core --example try_huds -- budhud 7HUD
use sandvich_core::{catalog::Site, custom::Tf2, play::*, Result};

struct NoGame;
impl Game for NoGame {
    fn running(&self) -> bool { false }
    fn close(&self) -> Result<()> { Ok(()) }
    fn launch(&self) -> Result<()> { Ok(()) }
}

fn main() {
    let root = std::env::temp_dir().join(format!("sandvich-try-{}", std::process::id()));
    std::fs::create_dir_all(root.join("tf")).unwrap();
    std::fs::write(root.join("tf/gameinfo.txt"), "").unwrap();
    let tf2 = Tf2::open(&root).unwrap();
    for id in std::env::args().skip(1) {
        let mut req = Request { target: Target::Hud { id: id.clone(), update: false }, launch: true, close_game: false, variant: None, tune: false };
        let mut out = play(&tf2, &Site::default(), &NoGame, &req, &|_| {});
        if let Ok(Outcome::ChooseVariant { names }) = &out {
            println!("{id}: 변형 {names:?}");
            req.variant = Some(names[0].clone());
            out = play(&tf2, &Site::default(), &NoGame, &req, &|_| {});
        }
        let on: Vec<_> = tf2.list().unwrap().into_iter().filter(|i| i.enabled).map(|i| (i.name, i.bytes, i.outdated)).collect();
        println!("{id}: {out:?} {on:?}");
    }
    std::fs::remove_dir_all(root).unwrap();
}
