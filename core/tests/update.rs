use sandvich_core::update::*;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, io::{Read, Write}, net::TcpListener};

/// 정해 둔 파일만 돌려주는 작은 서버
fn serve(files: HashMap<String, Vec<u8>>) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut b = [0; 4096];
            let n = s.read(&mut b).unwrap();
            let path = String::from_utf8_lossy(&b[..n]).split(' ').nth(1).unwrap_or("").to_string();
            let (code, body) = files.get(&path).map_or(("404 Not Found", vec![]), |b| ("200 OK", b.clone()));
            let _ = write!(s, "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = s.write_all(&body);
        }
    });
    at
}
fn site(version: &str, exe: &[u8], hash_of: &[u8]) -> Updater {
    let hash: String = Sha256::digest(hash_of).iter().map(|b| format!("{b:02x}")).collect();
    Updater::at(&serve(HashMap::from([
        ("/latest/download/latest.json".into(), format!("{{\"version\":\"{version}\",\"sha256\":\"{hash}\",\"changes\":[{{\"version\":\"{version}\",\"items\":[\"새것\"]}},{{\"version\":\"0.0.1\",\"items\":[\"옛것\"]}}]}}").into_bytes()),
        (format!("/download/v{version}/SANDVICH.exe"), exe.to_vec()),
    ])), false)
}

#[test]
fn 새_버전이면_바꿔_끼우고_예전_것을_치운다() {
    let d = tempfile::tempdir().unwrap();
    let exe = d.path().join("SANDVICH.exe");
    fs::write(&exe, "old").unwrap();
    let u = site("1.10.0", b"new exe", b"new exe");
    assert_eq!(u.check("1.10.0").unwrap(), None);
    assert_eq!(u.check("2.0.0").unwrap(), None);
    let r = u.check("1.9.9").unwrap().unwrap();
    assert_eq!(r.changes.iter().map(|c| c.version.as_str()).collect::<Vec<_>>(), ["1.10.0"]);
    u.install(&r, &exe, &|_, _| {}).unwrap();
    assert_eq!(fs::read(&exe).unwrap(), b"new exe");
    clean(&exe);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

#[test]
fn 파일이_다르거나_릴리스가_없으면_그대로_둔다() {
    let d = tempfile::tempdir().unwrap();
    let exe = d.path().join("SANDVICH.exe");
    fs::write(&exe, "old").unwrap();
    let u = site("9.0.0", b"tampered", b"real");
    let r = u.check("1.0.0").unwrap().unwrap();
    assert_eq!(u.install(&r, &exe, &|_, _| {}).unwrap_err().code, "update");
    assert_eq!((fs::read(&exe).unwrap(), fs::read_dir(d.path()).unwrap().count()), (b"old".to_vec(), 1));
    assert!(Updater::at(&serve(HashMap::new()), false).check("1.0.0").is_err());
    assert!(site("../../x", b"", b"").check("1.0.0").is_err());
}

#[test]
fn 패치_내역은_최신이_먼저이고_앱보다_앞서지_않는다() {
    let v = |s: &str| s.split('.').map(|n| n.parse::<u32>().unwrap()).collect::<Vec<_>>();
    let log = changelog();
    assert!(v(&log[0].version) <= v(&version()));
    assert!(log.windows(2).all(|w| v(&w[0].version) > v(&w[1].version)));
    assert!(log.iter().all(|c| !c.items.is_empty()));
}
