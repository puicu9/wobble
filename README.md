# Wobble

<!-- 데모 GIF 자리: v0.7.0 실앱 촬영 후 docs/images/demo-v07.gif 파일을 추가하고 아래 주석을 해제합니다.
<p align="center">
  <img src="docs/images/demo-v07.gif" alt="Wobble v0.7.0 데모" width="760">
</p>
-->

Windows에서 업무 문서를 AI에 연결하려다 임베딩 모델 오류나 외부 OCR 서버 장애로 검색이 멈추고, 화면 문맥을 읽히는 도구는 백그라운드 상시 캡처에 따른 프라이버시와 시스템 부담이 걱정돼 망설이신 적 있으신가요?

2026년 12월 확인 기준(미국 USD, 한국 원화 공식가 미확인), Cherry Studio는 Community Edition이 $0 무료·오픈소스(AGPL-3.0)이고 60+ 프로바이더 생태계를 제공하지만 Windows 지식베이스 파일 추가 오류(`#25409`), 구 임베딩 모델 ID 불일치 404(`#18232`), 다중 KB 선택 회귀(`#23369`), 스캔 PDF 외부 PaddleOCR HTTP 500·422 및 강제 OCR 미지원(`#16897`, `#12931`) 이슈가 보고됐고([Cherry Studio GitHub](https://github.com/CherryHQ/cherry-studio), [공식 홈페이지](https://www.cherry-ai.com/), [GitHub #25409](https://github.com/CherryHQ/cherry-studio/issues/25409), [GitHub #18232](https://github.com/CherryHQ/cherry-studio/issues/18232), [GitHub #23369](https://github.com/CherryHQ/cherry-studio/issues/23369), [GitHub #16897](https://github.com/CherryHQ/cherry-studio/issues/16897), [GitHub #12931](https://github.com/CherryHQ/cherry-studio/issues/12931)), Pieces for Developers 역시 온디바이스 기본 저장과 앱 거부 목록·RAM 최적화 옵션을 제공하지만 상시 백그라운드 화면 캡처(`PiecesOS`)로 인한 리소스 급증(`#762`, `#162`)과 로컬·클라우드 데이터 경계 질의(`#390`)가 반복 제기되고 있습니다([프라이버시 문서](https://docs.pieces.app/products/privacy-security-your-data), [LTM 설정 문서](https://docs.pieces.app/products/desktop/configuration/long-term-memory), [GitHub #762](https://github.com/pieces-app/support/issues/762), [GitHub #162](https://github.com/pieces-app/support/discussions/162), [GitHub #390](https://github.com/pieces-app/support/discussions/390)).

**Wobble v0.7.0은 서브프로세스 PDF 격리와 한국어 검색을 갖춘 백그라운드 증분 지식 엔진, 기본 OFF·오픈 시 1회 조회 앱 인식과 최대 4장 화면 비교(`/compare`)·Windows OS 내장 로컬 OCR, `local_only` 전면 차단과 첫 토큰 전 스마트 라우팅 자동 폴백, 네이티브/원격 Streamable HTTP MCP 2.0과 `claude_desktop_config.json` 가져오기, 서명·권한 검증 `.wobblepack` 워크플로우까지 한 말풍선에 통합한 Windows 전용 AI/AX 워크스페이스입니다.**

## 설치

1. [릴리스 페이지](https://github.com/puicu9/wobble/releases/latest)의 **Assets**에서 `Wobble_0.7.0_x64-setup.exe`를 내려받습니다.
2. 받은 파일을 실행합니다. 관리자 권한은 필요하지 않습니다.
3. 파란 **"Windows의 PC 보호"** 화면이 나오면 **추가 정보 → 실행**을 누릅니다.
4. 설치가 끝나면 Wobble이 실행되며, 이후에는 트레이 아이콘이나 단축키(`Ctrl+Alt+A` 말풍선, `Ctrl+Alt+Q` 클립보드 AX)로 바로 호출할 수 있습니다.

> **왜 Windows SmartScreen 경고가 나오나요?**  
> Wobble 설치 파일에는 아직 코드 서명이 없어 Windows SmartScreen이 "알 수 없는 게시자"로 안내할 수 있습니다. 반드시 이 GitHub 공식 릴리스 페이지에서 직접 내려받은 파일인지 확인한 뒤 실행 여부를 판단해 주세요. 자세한 안내: [자주 묻는 질문](docs/FAQ.md)

**끄기 · 삭제:** 창 닫기(X)는 창만 숨깁니다. 완전히 종료하려면 트레이 아이콘 우클릭 → **종료**를 누릅니다. 삭제는 Windows **설정 → 앱 → 설치된 앱**에서 진행하며, 설정·대화 기록(`chat_sessions.json`)·영속 지식 역색인(`knowledge_index.json`)·저장한 이미지(`%APPDATA%\com.wobble.app`)의 보존 또는 삭제를 선택할 수 있습니다.

## Free vs Pro 비교

> 핵심 연결과 기본 체험은 영구 무료(Free)로 개방하고, 다중 확장 기능은 일회성 영구 라이선스(Pro, 7일 무료 체험 제공 · 판매가는 정식 출시 시 공개)로 제공합니다.

| 영역 | Free (영구 무료) | Pro (일회성 영구 라이선스 · 7일 무료 체험) |
| :--- | :--- | :--- |
| **백그라운드 지식 & PDF 격리 (`F47`)** | 말풍선 직접 첨부 요약 시 서브프로세스 PDF 격리 파서 적용(`.pdf`/`.docx`/`.xlsx`) | 지식 폴더 3개 백그라운드 영속 역색인 · `ReadDirectoryChangesW` 감시 · 한국어 하이브리드 검색 · 선택적 로컬 Ollama(`127.0.0.1`) 임베딩 |
| **스마트 라우팅 & 로컬 전용 (`F48`)** | 5종 프로바이더 무료 연결 + 첫 토큰 전 1단계 자동 폴백 + `local_only` 로컬 전용 모드 | 최대 3단계 폴백 체인 + 작업별 라우팅 규칙(비전·대용량·민감→로컬) + 12메시지 초과 히스토리 로컬 요약 압축 |
| **앱 인식 · 멀티비전 · 로컬 OCR (`F49`)** | 앱 인식 추천(기본 OFF, 내장 프로필 5종, 차단 목록 강제) · 이미지 1장 · 첨부 OS 로컬 OCR 1문서(최대 5페이지) | 사용자 정의 앱 프로필 · 멀티 이미지 최대 4장 `/compare` 비교 · 지식 폴더 스캔 PDF 백그라운드 로컬 OCR |
| **MCP 2.0 (`F50`)** | 로컬 stdio MCP 1서버 · 네이티브 툴콜(+ 브리지 폴백) · `claude_desktop_config.json` 가져오기(1개) | 로컬 3서버 + 원격 Streamable HTTP 2서버(`https://`+DPAPI Bearer) · 5라운드 · 병렬 묶음 승인 · 로컬 읽기 전용 세션 허용 |
| **`.wobblepack` & 워크플로우 (`F51`)** | `.wobblepack` 가져오기(스킬 최대 4개) · 내장 워크플로우 3종 · 선형 최대 3단계 | 팩 내보내기 · 스킬 12개(2,000자) · 워크플로우 12개(선형 5단계) · 단축키/예약 트리거 · `knowledge_search`/`mcp_tool`/`ocr_file` 단계 |
| **음성 · 기존 AX · 커서/펫** | 말풍선 음성 입력(로컬 Whisper/BYOK STT, 60초)·수동 로컬 TTS·시크릿 가드(`E24`)·고양이 펫·커서·`innerHTML` 0건 | 음성 120초·전역 단축키·자동 로컬 TTS·6턴 맥락/20세션·Quick Todo·웹훅·동물 6종 펫·15종 캐릭터 커서 |

## 프라이버시 및 데이터 전송 원칙 (3단계 구분)

Wobble은 데이터 전송 경계를 아래 3단계로 구분해 공개합니다.

1. **Wobble 자체 서버 수집 없음(무텔레메트리):** 사용 통계, 대화 로그, 오류 리포트, 개인 설정을 Wobble 자체 서버로 수집하지 않습니다. 설정·DPAPI 암호화 키/토큰·대화 세션(`chat_sessions.json`)·영속 역색인(`knowledge_index.json`)은 내 PC의 `%APPDATA%\com.wobble.app`에만 보관됩니다.
2. **로컬 전용 모드(`local_only`) 및 로컬 기능 실행 시 PC 밖 전송 없음:** `local_only` 모드(원격 요청 전면 `E30` 차단) 또는 로컬 Ollama, 로컬 영속 역색인, OS 내장 WinRT 로컬 OCR, 로컬 Whisper(`127.0.0.1`), 로컬 Windows TTS, 로컬 stdio MCP 실행 시 질문·문서·음성·도구 입출력이 PC 밖으로 전송되지 않습니다.
3. **클라우드 BYOK(LLM·STT)·원격 MCP·웹훅은 실행/승인 시 선택한 대상으로 직접 전송:** 클라우드 API 키, 원격 Streamable HTTP MCP 서버, 클라우드 STT, `https://` 웹훅은 사용자가 실행(또는 승인)할 때만 지정한 엔드포인트로 직접 전송됩니다. 로컬 실패 시 클라우드 자동 폴백은 기본 차단(`allow_cloud_fallback=false`)되며, 모든 원격 전송·폴백·원격 MCP 인자 전송 직전 `E24` 시크릿 검사가 선행됩니다.

## 지원 범위 및 동작 기준 (먼저 알아 두실 점)

| 항목 | v0.7.0 지원 범위 및 안전 기준 |
| :--- | :--- |
| **증분 지식 엔진 (`F47`)** | `.pdf`(텍스트 레이어)·`.docx`·`.xlsx` 3종 + 텍스트·코드 19종 로컬 영속 역색인(`wobble.exe --extract-office` 서브프로세스 PDF 격리) · 한국어 조사 제거/2-gram · Pro 선택 시 로컬 `127.0.0.1` Ollama 임베딩 재순위 한정 |
| **라우팅 · 폴백 (`F48`)** | 첫 토큰 전 오류(`E20`·429·5xx·미실행)에만 자동 폴백(`S-21`) · 첫 토큰 이후 끊김은 부분 응답 보존 + `[다른 모델로 이어서]` 수동 전환 · `allow_cloud_fallback=false` 기본 · `local_only` 시 원격 요청 전부 `E30` 차단 |
| **앱 인식 · OCR (`F49`)** | 앱 인식은 기본 `OFF`이며 말풍선 오픈 시 1회 포그라운드 exe명만 조회(1Password·Bitwarden·KeePass·은행·`mstsc` 내장 차단) · 로컬 OCR은 OS 내장 WinRT(`Windows.Data.Pdf`+`Windows.Media.Ocr`)로 HIL 확인 후 실행(언어팩 미설치 PC는 `E31` 안내) |
| **MCP 2.0 (`F50`)** | 4대 프로바이더 네이티브 툴콜(+ 브리지 폴백) · 원격 Streamable HTTP는 `https://` + DPAPI 암호화 Bearer 토큰 전용 · `[이 세션 동안 허용]`은 `readOnlyHint == true` 로컬 읽기 전용 툴 한정(재시작 시 소멸) · destructive·원격 툴은 매 호출 필수 승인 및 원격 인자 `E24` 검사 |
| **`.wobblepack` (`F51`)** | 로컬 JSON 파일 교환 · 공식 팩 `ed25519` 서명 검증(`"✓ 검증됨"` 배지) · 가져온 외부 팩의 웹훅 URL·MCP 참조는 기본 비활성 유입 후 권한 요약 확인을 거쳐 수동 활성화 · 선형 3단계(Free)/5단계(Pro) 실행 |

## 시스템 요구 사항

| 항목 | 내용 |
| :--- | :--- |
| **운영체제** | Windows 10 / 11 (64비트) 전용 |
| **화면 언어** | 한국어 / English (전 모듈 한/영 지원) |
| **관리자 권한** | 필요 없음 |
| **로컬 OCR 전제** | 스캔 PDF 로컬 OCR 사용 시 Windows 해당 언어팩(OCR 기능 포함) 설치 필요(미설치 시 `E31` 안내) |
| **네트워크** | 로컬 전용 모드·로컬 Ollama·역색인·OS 로컬 OCR·로컬 Whisper·로컬 stdio MCP 사용 시 외부 연결 불필요 / 클라우드 BYOK·원격 MCP·웹훅 사용 시 인터넷 필요 |

## 문제 신고 · 제안

버그 신고나 기능 제안은 [Issues](https://github.com/puicu9/wobble/issues)에 남겨 주세요. 백그라운드 색인, `local_only` 모드, Windows OCR 언어팩, 원격 MCP 연결, `.wobblepack` 보안 안내는 [자주 묻는 질문](docs/FAQ.md)에서 먼저 확인하실 수 있습니다.

## 라이선스

<!-- 라이선스 확정 후 이 절을 갱신하고 저장소 루트에 LICENSE 파일을 추가합니다. -->
라이선스: **(정식 공개 전 확정 예정)**

Wobble에 포함된 타사 구성 요소 고지는 [THIRD_PARTY_NOTICES.txt](public/THIRD_PARTY_NOTICES.txt)에서 확인할 수 있습니다.

---

<sub>Wobble은 CherryHQ(Cherry Studio), LM Studio, Pieces for Developers, Anthropic, OpenAI, Google, Microsoft와 관련 없는 독립 개인 프로젝트입니다.</sub>
