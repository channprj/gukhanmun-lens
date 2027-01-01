# 고지

이 폴더의 모델은 공개된 가중치를 [coreml.py](../../../experiments/coreml.py)로 바꾼 것이다. 둘 다 Apache-2.0이고 전문은
[LICENSE](LICENSE)에 있다.

| 폴더 | 만든 곳 | 고친 점 |
|---|---|---|
| `find.mlmodelc` | PaddlePaddle [PP-OCRv6_tiny_det](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_safetensors) | Core ML 형식으로 바꾸고, 입력 크기를 하나로 정하고, 16비트 소수로 줄였다 |
| `read.mlmodelc` | atonlee [Qota-OCR](https://huggingface.co/atonlee/Qota-OCR) | 위와 같고, 글자마다의 점수 대신 점수가 가장 높은 글자를 낸다 |

Qota-OCR은 AI-Hub(www.aihub.or.kr)의 [OCR 데이터(공공)](https://www.aihub.or.kr/aihubdata/data/view.do?dataSetSn=71299)와
[다중언어 OCR 데이터](https://www.aihub.or.kr/aihubdata/data/view.do?dataSetSn=71730)로 배웠다고 밝힌다.
