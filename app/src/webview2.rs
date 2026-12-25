//! WebView2Loader.dll을 exe 안에 넣는다.
//!
//! MinGW 빌드는 Microsoft의 정적 라이브러리(MSVC용)를 쓸 수 없어 원래 DLL 파일이
//! 옆에 있어야 한다. 여기서 같은 이름의 함수를 정의하면 링커가 DLL 대신 이 함수를
//! 쓰고, 첫 호출 때 내장한 DLL을 앱 데이터 폴더에 풀어 넘겨준다.
#![allow(non_snake_case)]
use std::{ffi::c_void, fs, os::windows::ffi::OsStrExt, path::PathBuf, sync::OnceLock};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

static DLL: &[u8] = include_bytes!(env!("SANDVICH_WEBVIEW2_DLL"));
const E_FAIL: i32 = 0x8000_4005_u32 as i32;

fn unpack() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("dev.sandvich.launcher");
    let file = dir.join("WebView2Loader.dll");
    // 내용이 조금이라도 다르면 믿지 않고 다시 쓴다.
    if fs::read(&file).ok().as_deref() != Some(DLL) {
        fs::create_dir_all(&dir).ok()?;
        fs::write(&file, DLL).ok()?;
    }
    Some(file)
}

fn module() -> Option<usize> {
    static MODULE: OnceLock<Option<usize>> = OnceLock::new();
    *MODULE.get_or_init(|| {
        let path: Vec<u16> = unpack()?.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: 널로 끝나는 절대 경로다.
        let m = unsafe { LoadLibraryW(path.as_ptr()) };
        (!m.is_null()).then_some(m as usize)
    })
}

macro_rules! forward {
    ($($name:ident($($arg:ident: $ty:ty),*);)*) => {$(
        #[no_mangle]
        unsafe extern "system" fn $name($($arg: $ty),*) -> i32 {
            let Some(m) = module() else { return E_FAIL };
            match GetProcAddress(m as _, concat!(stringify!($name), "\0").as_ptr()) {
                // SAFETY: WebView2.h에 선언된 시그니처와 같다.
                Some(f) => std::mem::transmute::<_, unsafe extern "system" fn($($ty),*) -> i32>(f)($($arg),*),
                None => E_FAIL,
            }
        }
    )*};
}

forward! {
    CreateCoreWebView2EnvironmentWithOptions(folder: *const u16, data: *const u16, options: *mut c_void, handler: *mut c_void);
    CreateCoreWebView2Environment(handler: *mut c_void);
    GetAvailableCoreWebView2BrowserVersionString(folder: *const u16, version: *mut *mut u16);
    GetAvailableCoreWebView2BrowserVersionStringWithOptions(folder: *const u16, options: *mut c_void, version: *mut *mut u16);
    CompareBrowserVersions(a: *const u16, b: *const u16, result: *mut i32);
}
