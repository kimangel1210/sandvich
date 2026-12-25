fn main() {
    // scripts/build-windows.sh 참고: unrar_sys가 크로스 빌드에서 빠뜨리는 오브젝트
    println!("cargo:rerun-if-env-changed=SANDVICH_EXTRA_OBJ");
    if let Ok(obj) = std::env::var("SANDVICH_EXTRA_OBJ") {
        println!("cargo:rustc-link-arg-bins={obj}");
        for lib in ["powrprof", "kernel32"] {
            println!("cargo:rustc-link-arg-bins=-l{lib}");
        }
    }
    // exe에 넣을 WebView2Loader.dll (src/webview2.rs)
    println!("cargo:rerun-if-env-changed=SANDVICH_WEBVIEW2_DLL");
    if let Ok(dll) = std::env::var("SANDVICH_WEBVIEW2_DLL") {
        println!("cargo:rustc-env=SANDVICH_WEBVIEW2_DLL={dll}");
    }
    tauri_build::build()
}
