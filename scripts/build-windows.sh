#!/usr/bin/env bash
# Linux에서 Windows용 zip을 만든다. 결과: dist/SANDVICH.zip
# 필요: rustup target add x86_64-pc-windows-gnu, apt install g++-mingw-w64-x86-64 zip
set -euo pipefail
cd "$(dirname "$0")/.."
T=x86_64-pc-windows-gnu
# unrar 소스가 대소문자가 다른 헤더 이름을 쓴다. C++ 런타임은 exe 안에 넣는다.
export CXXFLAGS_x86_64_pc_windows_gnu="-I$PWD/scripts/mingw-headers"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-C target-feature=+crt-static -C link-args=-static"
# unrar_sys의 build.rs는 대상이 아니라 빌드하는 OS를 보고 isnt.cpp를 뺀다. 직접 컴파일해 연결한다.
crate_dir() {
  cargo metadata --format-version 1 | python3 -c 'import json,sys,os; print(next(os.path.dirname(p["manifest_path"]) for p in json.load(sys.stdin)["packages"] if p["name"]==sys.argv[1]))' "$1"
}
UNRAR=$(crate_dir unrar_sys)
export SANDVICH_WEBVIEW2_DLL="$(crate_dir webview2-com-sys)/x64/WebView2Loader.dll"
OBJ=${CARGO_TARGET_DIR:-$PWD/target}/isnt.o
mkdir -p "$(dirname "$OBJ")"
x86_64-w64-mingw32-g++ -O2 -std=c++14 -w -DRAR_SMP -DRARDLL -Iscripts/mingw-headers -c "$UNRAR/vendor/unrar/isnt.cpp" -o "$OBJ"
export SANDVICH_EXTRA_OBJ=$OBJ
cargo build --release -p sandvich --target $T --features tauri/custom-protocol
OUT=${CARGO_TARGET_DIR:-target}/$T/release
rm -rf dist && mkdir -p dist/SANDVICH
cp "$OUT/sandvich.exe" dist/SANDVICH/SANDVICH.exe
# DLL이 exe에 합쳐졌는지 확인한다. 남아 있으면 exe만으로는 켜지지 않는다.
if x86_64-w64-mingw32-objdump -p dist/SANDVICH/SANDVICH.exe | grep -qi 'DLL Name: WebView2Loader'; then
  echo "WebView2Loader.dll이 아직 필요합니다" >&2; exit 1
fi
(cd dist && zip -qr SANDVICH.zip SANDVICH)
# 앱이 업데이트를 확인할 때 읽는 파일
cp dist/SANDVICH/SANDVICH.exe dist/SANDVICH.exe
VERSION=$(python3 -c 'import json; print(json.load(open("app/tauri.conf.json"))["version"])')
python3 - "$VERSION" "$(sha256sum dist/SANDVICH.exe | cut -d" " -f1)" <<'PY'
import json, sys
log = json.load(open("changelog.json"))
assert log[0]["version"] == sys.argv[1], "changelog.json에 새 버전을 적어주세요"
json.dump({"version": sys.argv[1], "sha256": sys.argv[2], "changes": log[:20]}, open("dist/latest.json", "w"), ensure_ascii=False)
open("dist/notes.md", "w").write("".join(f"- {i}\n" for i in log[0]["items"]))
PY
ls -la dist
