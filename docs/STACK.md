# 기술 스택

## 요구 사항

1. 인터넷 연결 없이 동작한다.
2. Gukhanmun의 바이너리 빌드로 변환한다.
3. CPU와 메모리를 적게 쓰고 빠르다.
4. 안정적으로 계속 떠 있는다.
5. Windows와 Linux로 넓힐 수 있다.

## 결정

| 부분 | 선택 | 이유 |
|---|---|---|
| 공통 코어 | Rust 워크스페이스 | 세 OS에서 같은 코드를 쓰고, 상주 메모리가 작다 |
| 한글 변환 | Gukhanmun 0.3.2 공식 바이너리를 상주 프로세스로 실행 | 줄당 약 0.2 ms, 9 MiB. 여섯 플랫폼 바이너리가 모두 있다 |
| 글자 위치 찾기 | PP-OCRv6 tiny 검출 모델 (ONNX, 1.8 MB) | small 모델과 결과가 거의 같고 두 배 빠르다 |
| 글자 읽기 | Qota-OCR (ONNX, int8 15 MB) | 한글과 한자를 모델 하나로 읽는다. Apache-2.0 |
| 추론 | ONNX Runtime, CPU 실행 | 세 OS에서 같은 결과. CoreML 실행은 더 느리고 1.3 GB를 쓴다 |
| macOS 앱 | Swift, AppKit, ScreenCaptureKit | 화면이 바뀔 때만 프레임을 받고, 자기 창을 캡처에서 뺄 수 있다 |
| Windows 앱 | Rust, Windows.Graphics.Capture | 코어를 직접 링크하고, 자기 창을 캡처에서 뺄 수 있다(Windows 10 2004 이상) |
| Linux 앱 | Rust, xdg-desktop-portal과 PipeWire | Wayland에서 화면을 받는 표준 경로다 |

코어와 macOS 앱은 C ABI 정적 라이브러리로 잇습니다.

## 동작 흐름

```
화면 캡처(1배율) → 바뀐 줄 찾기 → 줄 읽기(OCR) → 한글 변환(Gukhanmun) → 한자 자리만 덮어 그리기
                        └ 읽은 적 있는 줄은 캐시에서 바로 ┘
```

- **1배율로 읽는다.** 2배율로 읽으면 `國 漢 文`처럼 한자 사이가 벌어지고 오류가 는다.
- **한자 자리만 덮는다.** 한글은 원래 화면을 그대로 두므로 한글 오독이 화면에 드러나지 않고, 그릴 면적도 작다.
- **바뀐 줄만 읽는다.** 가만히 있는 화면에서는 OCR을 돌리지 않는다.
- **실패하면 원문을 보인다.** OCR이나 변환이 죽으면 덮어 그린 것을 지우고 다시 시작한다.
- **가나가 섞인 줄은 바꾸지 않는다.** 일본어로 본다.

## Gukhanmun 바이너리 사용법

```sh
gukhanmun --format text/html --rendering ruby-on-hanja --numerals hangul-phonetic \
  --disambiguation off --first-occurrence off
```

- `--disambiguation off --first-occurrence off`가 없으면 입력이 끝날 때까지 출력을 내지 않는다. 상주시키려면 둘 다
  필요하다.
- HTML ruby 출력은 어느 한자가 어떤 한글이 됐는지를 모호하지 않게 알려 준다. 입력의 `&`, `<`, `>`는 이스케이프한다.
- `--numerals hangul-phonetic`이 없으면 `六月`이 `6월`이 된다.
- 사전이 바이너리에 들어 있어 실행 중에 네트워크를 쓰지 않는다.

| 대상 | SHA-256 |
|---|---|
| `aarch64-apple-darwin.tar.bz2` | `e7b26d1adf9d48cf6d73b74e2f84d3716c26bded19fcf21e8a21ee71db4f52fd` |
| `x86_64-apple-darwin.tar.bz2` | `834621fcd44104922e2cb513724caa5ce4c034152e3e0ec7399d02f2bd824065` |
| `aarch64-pc-windows-msvc.zip` | `8a503c0c113570da85f8965ec214dc664fd8d6c2b646b10d574b7ac9d20e6e50` |
| `x86_64-pc-windows-msvc.zip` | `61aaf6b858ac64bdfa6e17e0c99bddfb2f833dcc8575fc12bd2ccf5b6f1ed0bb` |
| `aarch64-unknown-linux-musl.tar.bz2` | `ac605665646a55e23a6e2a3761f7a239d5b7434461b705f1383d50e4df7e3631` |
| `x86_64-unknown-linux-musl.tar.bz2` | `1efe312d3391f182a6fc2ace01f0eae3714e4884325f95e87d39d6f31c2b0030` |

## 측정

`experiments/bench.py`로 쟀다. 표본은 Gukhanmun의 국한문 README에서 뽑은 24줄(639자, 한자 195자)을 시스템 글꼴로
그린 그림이다. 실제 화면을 캡처한 것이 아니다.

**변환** (Mac mini M6, 3,000줄씩 세 번)

| | |
|---|---|
| 상주 프로세스 왕복 | 중앙값 0.21 ms, 99% 0.30~0.34 ms |
| 줄마다 새로 실행 | 중앙값 3.0 ms, 최대 328 ms |
| 메모리 | 9.2 MiB |
| 5초 대기 중 CPU 시간 | 늘지 않음 |

**OCR** (int8, 스레드 2개)

| 화면 | OCR 오류 | 한글로 바꾼 뒤 오류 | 벌어진 한자 |
|---|---|---|---|
| 1배율 고딕 | 0.9% | 0.5% | 0 |
| 1배율 고딕, 어두운 배경 | 0.9% | 0.6% | 0 |
| 1배율 명조 | 1.4% | 0.8% | 0 |
| 2배율 고딕 | 4.7% | 11.4% | 53 |

| 24줄 한 화면을 처음 읽는 시간 | |
|---|---|
| Mac mini M6 | 0.37~0.82초 (다른 작업이 도는 상태) |
| MacBook M2 | 1.07초 |

**OCR 메모리** (Mac mini M6, Python 포함): 라이브러리 74 MiB, 모델 둘을 불러오면 127 MiB, 첫 화면을 읽으면 406 MiB,
최대 459~469 MiB. 늘어난 약 280 MiB는 추론 중간 버퍼이고 읽기가 끝나도 줄지 않는다.

## 고르지 않은 것

| 대안 | 이유 |
|---|---|
| Apple Vision OCR | 시험한 그림에서 한국어 우선이면 한자가, 중국어나 일본어 우선이면 한글이 깨졌다. macOS 전용이다 |
| 한국어용 PP-OCRv5, 다국어 PP-OCRv6 | Qota-OCR 모델 카드의 측정에서 앞은 중국어 글자를, 뒤는 한글을 거의 읽지 못한다 |
| Gukhanmun 크레이트 직접 링크 | 바이너리로 충분히 빠르고, 프로세스가 나뉘어 있어야 죽어도 앱이 산다 |
| Gukhanmun WebAssembly | 네이티브 바이너리가 여섯 플랫폼에 모두 있다 |
| Electron, Tauri | 작은 덮어 그리기 창에 웹뷰를 상주시킬 이유가 없다 |
| Mwoyeo 포크 | macOS 26 이상 전용이고 번역 엔진, 인페인팅, 프로필처럼 쓰지 않을 코드가 대부분이다. 캡처와 오버레이 방식만 참고한다 |
| 손쉬운 사용 API로 글자 읽기 | OCR보다 가볍지만 권한이 하나 더 필요하고 이미지 속 글자를 못 읽는다. OCR 비용이 목표를 넘으면 다시 본다 |

## 남은 위험

| 위험 | 상태 | 확인하는 단위 |
|---|---|---|
| OCR 메모리가 크다 | 측정함, 미해결 | U1 |
| 실제 화면에서의 정확도 | 미확인 | U1 |
| Rust의 `ort`가 아직 2.0 정식판 전이다. 순수 Rust인 `rten`이 대안이다 | 미비교 | U1 |
| `金氏`를 `금씨`로 읽는다. 사용자 사전(`-d`)으로 고칠 수 있는지 봐야 한다 | 재현함 | U2 |
| GNOME은 화면 위에 창을 고정하는 layer-shell을 지원하지 않는 것으로 보인다. 결과를 별도 창에 보이는 방식이 필요할 수 있다 | 공식 문서로는 미확인 | U7 |
| Linux에서 자기 창을 캡처에서 빼는 방법 | 미확인 | U7 |

## 라이선스

- Gukhanmun 바이너리는 GPL-3.0이고 들어 있는 사전은 CC BY-SA 2.0 KR이다. 배포할 때 라이선스와 고지, 같은 버전의 소스
  위치를 함께 넣는다.
- PP-OCRv6와 Qota-OCR은 Apache-2.0, Mwoyeo는 MIT다. Mwoyeo의 코드를 옮기면 저작권 표시를 남긴다.
- 이 저장소의 라이선스는 정하지 않았다. 처음 배포하기 전에 정한다.
