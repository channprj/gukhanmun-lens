# Gukhanmun Lens

국한문 혼용 글을 그 자리에서 한글로 읽게 해 줍니다. 한자만 한글로 바꾸고, 인터넷 연결 없이 동작합니다.

```
國漢文混用으로 쓴 大韓民國의 歷史  →  국한문혼용으로 쓴 대한민국의 역사
```

| | 상태 |
|---|---|
| 브라우저 확장 프로그램 | 웹 페이지의 한자를 바꿉니다. Chromium 기반 브라우저, Firefox, Mac의 Safari에서 아래 방법으로 설치해 쓸 수 있습니다 |
| 데스크톱 렌즈 | 화면 위에 올려 이미지와 다른 앱의 글자까지 바꿉니다. macOS에서 아래 방법으로 직접 빌드해 쓸 수 있습니다. 내려받는 파일은 아직 없습니다 |

- [기술 스택](docs/STACK.md): 무엇을 왜 골랐는지, 측정값과 남은 위험
- [작업 계획](docs/PLAN.md): 작업 단위, 순서, 단위별 통과 조건

## 브라우저 확장 프로그램

Chrome, Brave, Edge, 웨일처럼 Chromium을 바탕으로 만든 120 버전 이상의 브라우저와 Firefox 153 이상, Mac의 Safari 18.4 이상을
지원합니다.

Node 24 이상과 pnpm이 필요합니다.

```sh
cd apps/extension
pnpm install
pnpm build
```

**Chrome 계열**

1. 브라우저에서 `chrome://extensions`를 열고 **개발자 모드**를 켭니다.
2. **압축해제된 확장 프로그램을 로드합니다**를 눌러 `apps/extension/dist/chrome` 폴더를 고릅니다.

**Firefox**

1. 브라우저에서 `about:debugging#/runtime/this-firefox`를 엽니다.
2. **임시 부가 기능 로드…**를 눌러 `apps/extension/dist/firefox` 폴더의 `manifest.json`을 고릅니다.

Firefox는 Mozilla가 서명하지 않은 확장 프로그램을 끌 때 지우므로, 다시 켜면 한 번 더 불러와야 합니다.

**Safari**

1. **Safari > 설정 > 고급**에서 **웹 개발자를 위한 기능 보기**를 켭니다.
2. 새로 생긴 개발자 탭에서 **임시 확장 프로그램 추가…**를 눌러 `apps/extension/dist/safari` 폴더를 고르고 암호로 확인합니다.
3. 누르지 않아도 켜지게 하려면 **확장 프로그램** 탭에서 국한문 렌즈에 **모든 웹사이트에서 항상 허용…**을 누릅니다.

Safari는 이렇게 넣은 확장 프로그램을 끌 때, 또는 24시간 뒤에 지웁니다.

### 쓰는 법

국한문 페이지에서 도구 막대의 아이콘이나 `Alt+Shift+H`를 누릅니다. 다시 누르면 원래 글자로 돌아갑니다. Firefox에서는 아이콘이
퍼즐 조각 모양의 **확장 기능** 버튼 안에 있습니다.

한 번 켠 사이트는 기억합니다. 새로고침하거나 다른 페이지로 옮기거나 다음에 다시 와도 켜져 있고, 그 사이트에서 끄면 잊습니다.
글자를 바꾸면 화면 위 가운데에 3초 동안 알림이 뜹니다. 마우스를 올려 두면 사라지지 않고, 원래 글자로 되돌리는 버튼이 나옵니다.

도구 막대의 아이콘을 오른쪽 클릭하고 **옵션**을 누르면 설정이 열립니다. Firefox에서는 **확장 기능 관리**를 누르고
점 세 개 메뉴에서 **설정**을 고릅니다. Safari에서는 **Safari > 설정 > 확장 프로그램**에서 국한문 렌즈를 고르면 설정을 여는
버튼이 있습니다.

- 사이트를 기억하는 기능과 알림을 따로 켜고 끕니다.
- 도메인을 적으면 그 도메인과 하위 도메인에서 저절로 켜집니다.
- 기억한 사이트를 하나씩 끄거나 지웁니다.

누르지 않아도 켜려면 모든 사이트에 접근하는 권한이 필요합니다. 글자를 바꾸는 코드는 켠 사이트의 페이지에서만 실행합니다.

## 데스크톱 렌즈

Apple silicon Mac과 macOS 14 이상이 필요합니다. 빌드하려면 [Rust](https://rustup.rs)와 Xcode 명령줄 도구(`xcode-select --install`)도
있어야 합니다. 아래 명령은 앱을 만들어 응용 프로그램 폴더에 넣고 엽니다.

```sh
sh apps/macos/install.sh
```

1. **시스템 설정 > 개인정보 보호 및 보안 > 화면 및 시스템 오디오 녹음**에서 **Gukhanmun Lens**를 켭니다. 화면을 읽으려면 이
   권한이 있어야 합니다. 읽은 화면은 저장하지도, 밖으로 보내지도 않습니다.
2. 앱을 다시 열고 국한문이 있는 곳을 드래그합니다. 그 자리에 렌즈가 놓이고 한자가 한글로 바뀝니다.

렌즈는 이렇게 씁니다.

- **옮기기:** 렌즈 위의 머리줄을 드래그합니다. 움직이는 동안에도 한글이 보입니다.
- **크기 바꾸기:** 테두리나 모서리를 드래그합니다. 마우스를 올리면 테두리 색이 바뀝니다.
- **끄기:** 머리줄의 X를 누릅니다. 앱은 메뉴 막대에 남아 있고, 다시 켜면 마지막 자리에 놓입니다. 앱까지 끝내려면 메뉴
  막대의 아이콘에서 **끝내기**를 고릅니다.
- **클릭과 스크롤**은 렌즈 아래의 앱으로 갑니다.

| 단축키 | 하는 일 |
|---|---|
| `⌃⌥H` | 렌즈 켜고 끄기 |
| `⌃⌥A` | 영역 새로 고르기 |

단축키는 다른 앱을 쓰는 중에도 듣습니다. 머리줄의 톱니바퀴나 메뉴 막대의 **설정…**에서 바꾸거나 지울 수 있습니다.

세로로 써서 오른쪽에서 왼쪽으로 읽는 글도 바꿉니다. 한글도 세로로 놓입니다.

설치하거나 새 버전으로 바꾼 뒤 처음 켤 때는 macOS가 글자를 읽는 모델을 준비하느라 첫 글자가 바뀌기까지 몇 초에서 십몇 초가
걸립니다. 그다음부터는 기다리지 않습니다.

서명 인증서가 없는 Mac에서는 다시 빌드할 때마다 권한도 다시 켜야 합니다.

버전은 `{head}.{연도와 주}.{patch}`이고 `.headver2`에 있습니다. `sh scripts/headver2.sh bump`로 올린 뒤 빌드합니다.

## 화면 글자 읽기

`lens-cli`는 PNG 그림에서 줄마다 글자와 위치, 한자를 읽은 한글을 찾아 JSON으로 냅니다.

```sh
cargo run --release -p lens-cli -- read 그림.png
```

## 검사

push하기 전에 이 명령으로 모두 확인합니다. 네 부분을 한꺼번에 돌리고, 실패한 부분은 기록의 끝을 보여 줍니다.
새로 받은 폴더에서는 내려받고 빌드하느라 처음 한 번은 몇 분 걸립니다.

```sh
sh scripts/check.sh
```

| 부분 | 확인하는 것 |
|---|---|
| `rust` | 서식, clippy, 시험 |
| `macos` | 앱 빌드, 단축키와 설정 창 |
| `extension` | 실제 Chrome과 Firefox, Safari가 쓰는 WebKit에서 확장 프로그램 |
| `linux` | x86_64 Linux 컨테이너에서 `rust`와 같은 것. OrbStack이나 Docker가 켜져 있어야 합니다 |

`sh scripts/check.sh extension`처럼 이름을 붙이면 그 부분만 돌립니다. Mac이 아니면 `rust`만 돌립니다. Windows는 이 명령으로
확인하지 못하므로, 거기서 달라질 수 있는 변경은 Windows에서 `cargo test --workspace --locked`로 확인합니다.

push할 때마다 저절로 돌리고 실패하면 멈추게 하려면 한 번 설정해 둡니다. Git 2.54 이상이 필요합니다.

```sh
git config hook.check.event pre-push
git config hook.check.command "sh -c 'sh scripts/check.sh'"
```

## 측정 재현

정확도는 실제 화면 13장과 세로로 쓴 글 한 장으로 확인합니다.

```sh
cargo test -p lens-cli -- --nocapture
```

시간과 최대 메모리는 macOS에서 이렇게 잽니다. 그림을 여러 장 넘기면 한 프로세스가 이어서 읽습니다.

```sh
cargo build --release
/usr/bin/time -l target/release/lens-cli read fixtures/screens/*.png > /dev/null
```

데스크톱 렌즈는 실제 화면에서 확인합니다. 시험용 페이지를 화면 오른쪽 아래에 띄워 그 위에 렌즈를 놓고, 시간과 메모리와 CPU를
재고, 화면을 `target/check-*.png`로 남깁니다. 터미널에 화면 녹음 권한이 있어야 합니다.

```sh
sh apps/macos/build.sh
swiftc -O apps/macos/test/check.swift -o target/check
target/check read
```

`target/check scroll`은 페이지를 저절로 스크롤하면서 렌즈가 화면보다 얼마나 늦는지, 한글이 제 글자와 어긋나지 않는지 잽니다.
뒤에 `large`를 붙이면 렌즈를 1384×1023 포인트로 놓습니다.

`target/check drag`는 렌즈를 옮기고 늘이면서 한글이 렌즈를 따라가는지 잽니다. 마우스는 건드리지 않고 앱에 가짜 이벤트를 넣으므로,
그 일을 하는 라이브러리를 먼저 만듭니다.

```sh
clang -O -fobjc-arc -dynamiclib -framework AppKit -framework QuartzCore apps/macos/test/drag.m -o target/drag.dylib
target/check drag
```

`target/check hold`는 진짜 마우스와 키보드로 렌즈를 옮기고, 크기를 바꾸고, 닫고, 단축키와 설정을 써 봅니다. 터미널에 손쉬운
사용 권한도 있어야 하고, 도는 동안에는 Mac을 만지지 않습니다.

단축키와 설정 창은 화면에 띄우지 않고도 확인합니다.

```sh
swiftc -wmo -swift-version 6 -target arm64-apple-macosx14.0 \
  apps/macos/Shortcuts.swift apps/macos/Settings.swift apps/macos/test/shortcuts.swift -o target/shortcuts
target/shortcuts
```

확장 프로그램은 실제 Chrome과 Firefox, 그리고 Safari가 쓰는 WebKit에서 확인합니다. macOS 15.4 이상이 필요합니다. Safari는 사람이
직접 눌러야 확장 프로그램을 넣을 수 있어서, 작은 프로그램이 WebKit에 넣고 화면 밖의 창에서 돌립니다. Firefox는 시험할 때만 쓸 것을
`node_modules` 안에 내려받습니다. 다른 브라우저는 `CHROME`이나 `FIREFOX`에 실행 파일의 경로를 적습니다.

```sh
cd apps/extension
pnpm test
```

변환기의 속도는 Apple silicon Mac에서 이렇게 잽니다.

```sh
python3 experiments/bench.py text
```

## 기여

AI를 써서 기여할 때는 먼저 [AI 사용 정책](AI_POLICY.md)을 읽어 주세요. 어떤 도구를 얼마나 썼는지 밝히고, 받아들여진 이슈에
대해서만 직접 확인한 변경을 보내야 합니다. 보내기 전에 [검사](#검사)를 통과해야 합니다.

## 라이선스

[GPL-3.0](LICENSE)(`GPL-3.0-only`)입니다. 시험용 화면의 출처와 이용 조건은 [SOURCES.md](fixtures/screens/SOURCES.md)에 있습니다.

macOS에서 글자를 읽는 모델은 Apache-2.0입니다. 출처와 고친 점은 [NOTICE.md](crates/lens-ocr/coreml/NOTICE.md)에 있습니다.

확장 프로그램에 든 것의 출처와 라이선스는 [NOTICE.md](apps/extension/public/NOTICE.md)에, 다루는 정보는 [개인정보처리방침](PRIVACY.md)에
있습니다.

확장 프로그램과 데스크톱 앱의 아이콘은 [Gukhanmun 로고](https://github.com/dahlia/gukhanmun/tree/main/artwork)입니다. © 2026 Hong Minhee(洪民憙),
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). 어두운 도구 막대에서도 보이도록 글자 안쪽을 흰색으로 채우고
PNG로 바꿨습니다.

## 참고

- [Mwoyeo](https://github.com/midagedev/mwoyeo)
- [Gukhanmun](https://gukhanmun.org/)
- [Qota-OCR](https://huggingface.co/atonlee/Qota-OCR)
- [PaddleOCR](https://www.paddleocr.ai/)
- [ONNX Runtime](https://onnxruntime.ai/)
