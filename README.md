# SANDVICH

[tf2huds.dev](https://tf2huds.dev)의 허드를 골라 클릭 한 번으로 적용하고 TF2를 실행하는 Windows 앱.

## 쓰는 법

1. `SANDVICH.zip`을 풀고 `SANDVICH.exe`를 실행합니다.
2. Team Fortress 2 폴더 관리를 허용합니다.
3. 허드를 고르고 **플레이**를 누릅니다. 카드를 두 번 눌러도 됩니다. **다운로드**는 받아서 보관만 하고, 적용하거나 게임을 켜지 않습니다.

**편집** 탭에서는 적용한 허드의 체력, 탄약, 우버 게이지, 피해량, 킬 로그를 끌어서 옮기고 크기, 색, 글꼴을 바꾸거나 숨길 수 있습니다. 크로스헤어도 만들어 무기별로 쓸 수 있습니다. 원본 파일은 그대로 남아 언제든 되돌릴 수 있습니다.

기존 허드는 지우지 않고 `Team Fortress 2\tf\sandvich\stash`에 보관합니다. "내 custom" 탭에서 다시 켤 수 있습니다.

## 개발

| 위치 | 내용 |
|---|---|
| `core/` | 카탈로그, 압축, 커스텀 폴더, 플레이 흐름 (화면과 무관) |
| `app/` | Tauri 앱. 화면과 `core`를 잇는다 |
| `ui/` | HTML/CSS/JS 화면 |
| `GLOSSARY.md` | 용어집 |

```bash
cargo test
```

```bash
node ui-test/run.js
```

```bash
node ui-test/editor.js
```

허드 zip으로 편집 결과를 검증합니다.

```bash
cargo run -p sandvich-core --example try_edit -- 허드.zip
```

```bash
scripts/build-windows.sh
```

### 새 버전 내기

`app/Cargo.toml`과 `app/tauri.conf.json`의 버전을 같이 올리고 `changelog.json` 맨 위에 바뀐 점을 적어(작은 수정은 생략 가능) `main`에 푸시합니다. GitHub Actions가 테스트하고 exe를 만들어 릴리스로 올리면, 켜져 있던 버전과 상관없이 앱을 켤 때 "업데이트 있음"이 뜹니다. 버전을 올리지 않은 푸시는 릴리스를 만들지 않습니다.

앱이 릴리스를 읽으려면 저장소가 공개여야 합니다.

tf2huds.dev에는 공개 API가 없어 사이트 내부 JSON을 읽습니다. 사이트가 바뀌면 `core/src/catalog.rs`를 고치세요.
