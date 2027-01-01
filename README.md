# Gukhanmun Lens

국한문 혼용 글을 그 자리에서 한글로 읽게 해 줍니다. 한자만 한글로 바꾸고, 인터넷 연결 없이 동작합니다.

```
國漢文混用으로 쓴 大韓民國의 歷史  →  국한문혼용으로 쓴 대한민국의 역사
```

| | 상태 |
|---|---|
| Chrome 확장 프로그램 | 웹 페이지의 한자를 바꿉니다. 아래 방법으로 설치해 쓸 수 있습니다 |
| 데스크톱 렌즈 | 화면 위에 올려 이미지와 다른 앱의 글자까지 바꿉니다. 글자를 읽고 한글로 바꾸는 부분까지 만들었고 앱은 아직 없습니다 |

- [기술 스택](docs/STACK.md): 무엇을 왜 골랐는지, 측정값과 남은 위험
- [작업 계획](docs/PLAN.md): 작업 단위, 순서, 단위별 통과 조건

## Chrome 확장 프로그램

Rust 1.94 이상이 필요합니다. 변환기와 사전은 처음 한 번만 내려받고 해시를 확인합니다.

```sh
cargo run -p lens-assets
```

1. Chrome에서 `chrome://extensions`를 열고 **개발자 모드**를 켭니다.
2. **압축해제된 확장 프로그램을 로드합니다**를 눌러 `apps/chrome` 폴더를 고릅니다.
3. 국한문 페이지에서 도구 막대의 아이콘이나 `Alt+Shift+H`를 누릅니다. 다시 누르면 원래 글자로 돌아갑니다.

## 화면 글자 읽기

`lens-cli`는 PNG 그림에서 줄마다 글자와 위치, 한자를 읽은 한글을 찾아 JSON으로 냅니다.

```sh
cargo run --release -p lens-cli -- read 그림.png
```

## 측정 재현

정확도는 실제 화면 13장으로 확인합니다.

```sh
cargo test -p lens-cli -- --nocapture
```

시간과 최대 메모리는 macOS에서 이렇게 잽니다. 그림을 여러 장 넘기면 한 프로세스가 이어서 읽습니다.

```sh
cargo build --release
/usr/bin/time -l target/release/lens-cli read fixtures/screens/*.png > /dev/null
```

확장 프로그램은 실제 Chrome에서 확인합니다.

```sh
node --test apps/chrome/test.mjs
```

변환기의 속도는 Apple silicon Mac에서 이렇게 잽니다.

```sh
python3 experiments/bench.py text
```

## 기여

AI를 써서 기여할 때는 먼저 [AI 사용 정책](AI_POLICY.md)을 읽어 주세요. 어떤 도구를 얼마나 썼는지 밝히고, 받아들여진 이슈에
대해서만 직접 확인한 변경을 보내야 합니다.

## 라이선스

[GPL-3.0](LICENSE)(`GPL-3.0-only`)입니다. 시험용 화면의 출처와 이용 조건은 [SOURCES.md](fixtures/screens/SOURCES.md)에 있습니다.

확장 프로그램에 든 것의 출처와 라이선스는 [NOTICE.md](apps/chrome/NOTICE.md)에, 다루는 정보는 [개인정보처리방침](PRIVACY.md)에
있습니다.

확장 프로그램의 아이콘은 [Gukhanmun 로고](https://github.com/dahlia/gukhanmun/tree/main/artwork)입니다. © 2026 Hong Minhee(洪民憙),
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). 어두운 도구 막대에서도 보이도록 글자 안쪽을 흰색으로 채우고
PNG로 바꿨습니다.

## 참고

- [Mwoyeo](https://github.com/midagedev/mwoyeo)
- [Gukhanmun](https://gukhanmun.org/)
- [Qota-OCR](https://huggingface.co/atonlee/Qota-OCR)
- [PaddleOCR](https://www.paddleocr.ai/)
- [ONNX Runtime](https://onnxruntime.ai/)
