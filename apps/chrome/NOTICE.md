# 고지

Chrome 확장 프로그램 "국한문 렌즈"에 든 것과 그 이용 조건이다. 소스는
<https://github.com/channprj/gukhanmun-lens>에 있다. 아래에 다른 라이선스를 적은 것 말고는 GPL-3.0-only이고, 전문은
확장 프로그램의 `vendor/LICENSE`와 [저장소의 LICENSE](https://github.com/channprj/gukhanmun-lens/blob/main/LICENSE)에 있다.

| 파일 | 만든 곳 | 라이선스 | 고친 점 |
|---|---|---|---|
| `vendor/gukhanmun_wasm.js`, `vendor/gukhanmun_wasm_bg.wasm` | [Gukhanmun 0.3.2](https://github.com/dahlia/gukhanmun/tree/0.3.2)([소스](https://github.com/dahlia/gukhanmun/archive/refs/tags/0.3.2.tar.gz)), © Hong Minhee(洪民憙) | GPL-3.0-only | 없음 |
| `vendor/stdict.fst` | 국립국어원 [표준국어대사전](https://stdict.korean.go.kr/) | [CC BY-SA 2.0 KR](https://creativecommons.org/licenses/by-sa/2.0/kr/) | Gukhanmun이 2026년 11월 6일 자료에서 한자어와 독음을 뽑아 이진 형식으로 바꿨다 |
| `icon.png` | [Gukhanmun 로고](https://github.com/dahlia/gukhanmun/tree/main/artwork), © 2026 Hong Minhee(洪民憙) | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) | 글자 안쪽을 흰색으로 채우고 PNG로 바꿨다 |

Gukhanmun 로고와 이름은 변환기의 출처를 나타낸다. Gukhanmun 프로젝트가 이 확장 프로그램을 보증한다는 뜻은 아니다.

`vendor/gukhanmun_wasm_bg.wasm`에는 [THIRD-PARTY.txt](THIRD-PARTY.txt)에 적은 크레이트와 아래의 것이 함께 들어 있다.

- Rust 표준 라이브러리(© The Rust Project Contributors)와 그 안의 dlmalloc(© 2014 Alex Crichton), hashbrown(© 2016 Amanieu
  d'Antras). 셋은 Apache-2.0으로 쓰며 전문은 THIRD-PARTY.txt에 있다.
- 유니코드 17.0.0의 Unihan 자료로 만든 한자 표. 라이선스는 아래와 같다.

```
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2027 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.
```
