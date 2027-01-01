# Screen fixtures

Real captured screens with exact ground truth. `NN-<slug>.png` is what the lens would see (ScreenCaptureKit, or a
screenshot of headless Chrome for 14; 1 pixel per point, RGB without alpha); `NN-<slug>.txt` is every character visible
in it, one line per visual line, and the columns of 14 from right to left.

| File | Category | App / engine | Font, size | Source | License / why free to use |
|---|---|---|---|---|---|
| 01-wikisource-constitution-1948 | gothic | WKWebView (WebKit) | page sans-serif, 16 px | [대한민국헌법 (제1호) 국한문](https://ko.wikisource.org/w/index.php?oldid=418801) | Constitution: not protected (Korean Copyright Act art. 7) |
| 02-gukhanmun-design | gothic | Google Chrome 159 (Chromium) | page font stack (Inter, system Korean fallback), 16 px | [Gukhanmun design docs, ko-Kore](https://gukhanmun.org/ko-Kore/internals/design) | GPL-3.0, © Hong Minhee ([dahlia/gukhanmun](https://github.com/dahlia/gukhanmun)) |
| 03-textview-february-8-declaration | gothic | AppKit NSTextView (TextKit 1), own window | Apple SD Gothic Neo, 15 pt | [2·8 독립선언서](https://ko.wikisource.org/w/index.php?oldid=430651) (1919) | Public domain: 1919 text, author 李光洙 died 1950 |
| 04-wikisource-march-1-declaration-myungjo | myungjo | WKWebView (WebKit) | AppleMyungjo (forced), 16 px | [3·1 독립 선언서](https://ko.wikisource.org/w/index.php?oldid=459928) (1919) | Public domain: 1919 text, drafter 崔南善 died 1957 |
| 05-textview-reconstruction-essay-myungjo | myungjo | AppKit NSTextView (TextKit 1), own window | Nanum Myeongjo, 16 pt | [民族改造論](https://ko.wikisource.org/w/index.php?oldid=469410) (1922) | Public domain: 李光洙 died 1950 |
| 06-gukhanmun-design-dark | dark | Google Chrome 159 (Chromium), `prefers-color-scheme: dark` | page font stack, 16 px | [Gukhanmun design docs, ko-Kore](https://gukhanmun.org/ko-Kore/internals/design) | GPL-3.0, © Hong Minhee |
| 07-wikisource-constitution-1960-dark | dark | WKWebView (WebKit), Wikisource night theme | page sans-serif, 16 px | [대한민국헌법 (제5호) 국한문](https://ko.wikisource.org/w/index.php?oldid=407860) | Constitution: not protected (art. 7) |
| 08-law-civil-act-small | small | WKWebView (WebKit) | page font stack (SystemHanja, Pretendard GOV), 13 px (restyled) | [민법, 국한문 view, law.go.kr](https://www.law.go.kr/LSW/lsInfoP.do?lsiSeq=284415&chrClsCd=010201) | Statute: not protected (art. 7) |
| 09-wikisource-reconstruction-essay-small | small | Google Chrome 159 (Chromium) | page sans-serif, 11 px (restyled) | [民族改造論](https://ko.wikisource.org/w/index.php?oldid=469410) (1922) | Public domain: 李光洙 died 1950 |
| 10-gwanbo-1965-education-officials-scan | scan | PDFKit (Quartz), own view, zoom 2.4 | letterpress scan, glyphs about 16 px | [官報 第4181號, 1965-10-28, p. 1](https://commons.wikimedia.org/wiki/File:%EA%B4%80%EB%B3%B4%EC%A0%9C4181%ED%98%B8%281965%EB%85%8410%EC%9B%9428%EC%9D%BC%29.pdf): 敎育公務員法中改正法律 | Public domain (Commons); statute: not protected (art. 7) |
| 11-gwanbo-1963-lodging-rule-scan | scan | PDFKit (Quartz), own view, zoom 2.4 | letterpress scan, glyphs about 16 px | [官報 號外, 1963-05-11, p. 1](https://commons.wikimedia.org/wiki/File:%EA%B4%80%EB%B3%B4%28%ED%98%B8%EC%99%B8%29%281963%EB%85%845%EC%9B%9411%EC%9D%BC%29.pdf): 保健社會部令第109號 | Public domain (Commons); ordinance: not protected (art. 7) |
| 12-gwanbo-1965-tuition-rule-scan | scan | PDFKit (Quartz), own view, zoom 2.6 | letterpress scan on yellowed paper, glyphs about 19 px | [官報 號外, 1965-04-01, p. 1](https://commons.wikimedia.org/wiki/File:%EA%B4%80%EB%B3%B4%28%ED%98%B8%EC%99%B8%29%281965%EB%85%844%EC%9B%941%EC%9D%BC%29.pdf): 文敎部令第161號 | Public domain (Commons); ordinance: not protected (art. 7) |
| 13-gwanbo-1963-gangwon-ordinance-scan | scan | PDFKit (Quartz), own view, zoom 2.4 | letterpress scan, glyphs about 16 px | [官報 號外, 1963-05-11, p. 1](https://commons.wikimedia.org/wiki/File:%EA%B4%80%EB%B3%B4%28%ED%98%B8%EC%99%B8%29%281963%EB%85%845%EC%9B%9411%EC%9D%BC%29.pdf): 江原道條例 | Public domain (Commons); ordinance: not protected (art. 7) |
| 14-march-1-declaration-columns | columns | Google Chrome 159 (Chromium), headless | Nanum Myeongjo, 20 px, `writing-mode: vertical-rl` | [columns.html](../columns.html), text of the [3·1 독립 선언서](https://ko.wikisource.org/w/index.php?oldid=459928) (1919) | Public domain: 1919 text, drafter 崔南善 died 1957 |

Count by category: `awk -F'|' '/^\| [0-9]/{print $3}' fixtures/screens/SOURCES.md | sort | uniq -c`

## Changes made to real pages

Only what is listed here; the exact CSS is in [capture.swift](../capture.swift).

- 01: floated photo, list bullets and section edit links hidden.
- 02, 06: the CSS-generated `↗` after external links hidden.
- 04: every font forced to AppleMyungjo.
- 07: section edit links hidden.
- 08: per-article buttons and checkboxes hidden, article margins removed, text set to 13 px.
- 09: text set to 11 px, section edit links hidden.
- 14: not a page of its own; parts of the text, one paragraph per column.
- 03, 05: not web pages; the pinned Wikisource wikitext with markup removed, set in a plain text view.

## Ground truth rules

- Digital images: taken from the DOM or the text view's line fragments, then compared with the image by eye.
- Scans: typed from enlarged renders of the page, never from an OCR engine. What is printed is kept, in the
  ordinary Korean code points (敎, 揷, 脫, 淸, 內, 戶). Scan specks are not transcribed.
  10 was also checked against the hangul text of 법률 제1713호 on law.go.kr; 11 to 13 had no published
  transcription to check against.
- The scans have about 12 source pixels per glyph. 候 in 10 and 揷 in 10 are fixed by the word (候補, 揷入),
  not by every stroke being visible.
- NFC, so no compatibility hanja. Runs of spaces, including ideographic spaces, are one space; indentation is dropped.
  Score without whitespace: justified and old print has irregular gaps.
- 04 holds `ㅣ` (U+3163), the particle 이 as this 1919 text writes it.

## Reproducing

`swift fixtures/capture.swift [NN ...]` needs screen-recording permission, a 2x display, Google Chrome, the fonts
above and the network. Wikisource revisions and gazette PDFs are pinned; gukhanmun.org and law.go.kr are live pages
and may change, so check a recapture against its `.txt` before keeping it.

14 needs only Google Chrome and the font, and opens no window:

```sh
"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless --hide-scrollbars \
  --force-device-scale-factor=1 --window-size=856,764 \
  --screenshot="$PWD/fixtures/screens/14-march-1-declaration-columns.png" "file://$PWD/fixtures/columns.html"
```
