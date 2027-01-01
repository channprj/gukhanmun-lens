# Gukhanmun Lens

국한문 혼용 화면을 그 자리에서 한글로 읽게 해 주는 데스크톱 렌즈입니다. 화면 위에 렌즈를 올리면 그 아래의 한자만
한글로 바꿔 그립니다. 인터넷 연결 없이 동작합니다.

```
國漢文混用으로 쓴 大韓民國의 歷史  →  국한문혼용으로 쓴 대한민국의 역사
```

설계 단계이며 실행할 수 있는 앱은 아직 없습니다. macOS를 먼저 만들고 Windows와 Linux로 넓힙니다.

- [기술 스택](docs/STACK.md): 무엇을 왜 골랐는지, 측정값과 남은 위험
- [작업 계획](docs/PLAN.md): 작업 단위, 순서, 단위별 통과 조건

## 측정 재현

Apple silicon Mac과 Python 3.11~3.14가 필요합니다. 3.15에는 아직 onnxruntime 휠이 없습니다. 모델과 바이너리는 처음 한 번만 내려받고 해시를 확인합니다.

```sh
python3 -m venv .venv
.venv/bin/pip install onnxruntime numpy pillow opencv-python-headless
.venv/bin/python experiments/bench.py text
.venv/bin/python experiments/bench.py ocr --rec int8 --threads 2
```

## 참고

- [Mwoyeo](https://github.com/midagedev/mwoyeo)
- [Gukhanmun](https://gukhanmun.org/)
- [Qota-OCR](https://huggingface.co/atonlee/Qota-OCR)
- [PaddleOCR](https://www.paddleocr.ai/)
- [ONNX Runtime](https://onnxruntime.ai/)
