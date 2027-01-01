# 개인정보처리방침

브라우저 확장 프로그램 "국한문 렌즈"가 다루는 정보와 쓰는 방법이다.

- **다루는 정보:** 켜진 페이지의 글과 켠 사이트의 도메인이다. 페이지는 도구 막대의 버튼이나 단축키를 누르면 켜진다. 전에 켠
  사이트와 설정에 적은 도메인의 페이지는 열 때 저절로 켜진다. 켜지지 않은 페이지의 글은 읽지 않는다. 켜진 뒤에는 그 페이지에
  새로 더해지는 글도 끌 때까지 읽는다. 켜진 페이지에서 다른 페이지로 옮기면 그 주소가 켠 사이트인지 확인한다.
- **쓰는 곳:** 한자를 한글로 바꿔 그 페이지에 보여 주는 데만 쓴다. 입력란에 쓴 글은 바꾸지 않는다.
- **보내는 곳:** 없다. 변환은 모두 브라우저 안에서 한다. 확장 프로그램은 외부 서버에 연결하지 않고, 사용 통계나 오류 정보도
  모으지 않는다.
- **보관:** 켠 사이트의 도메인과 설정만 이 기기의 브라우저에 저장한다. 도메인은 그 사이트에서 끄거나 설정에서 지우면 없어지고,
  확장 프로그램을 지우면 모두 없어진다. 목록에 있는 도메인의 하위 도메인에서 끄면 꺼 두었다는 표시를 저장한다. 시크릿 창에서 켠
  사이트와 페이지의 글은 저장하지 않는다. 원래 글은 되돌릴 수 있도록 그 페이지를 닫을 때까지 메모리에만 둔다.
- **나누거나 파는 일:** 없다. 사람이 읽는 일도 없다.

권한은 네 가지를 쓴다.

- `scripting`: 켜진 페이지에서 글자를 바꾸는 코드를 실행한다.
- 모든 사이트 접근: 켠 사이트를 누르지 않아도 켠다. 코드는 켠 사이트의 페이지에서만 실행한다.
- `activeTab`: 브라우저에서 사이트 접근을 제한해 두어도 버튼을 누른 탭에서는 쓸 수 있게 한다.
- `storage`: 켠 사이트의 도메인과 설정을 저장한다.

국한문 렌즈는 [Chrome 웹 스토어 사용자 데이터 정책](https://developer.chrome.com/docs/webstore/program-policies/user-data-faq)을
지키며, 제한적 사용(Limited Use) 요건도 따른다.

물어볼 것이 있으면 [이슈](https://github.com/channprj/gukhanmun-lens/issues)에 남긴다.

## In English

The extension reads the text of a page only when you turn it on with the button or the shortcut, or when the page belongs to a
site you turned on before or a domain you typed in the settings. It uses the text only to show the hanja of that page in
hangul. Everything happens inside the browser. It stores the domains of those sites and your settings on this device, never the
text of a page, and nothing from a private window. It sends nothing to any server, and shares or sells nothing. Its use of information complies with the Chrome Web Store User Data Policy, including the Limited Use requirements.
