# Wobble

<!-- 데모 GIF 자리: v0.5.0 실앱 촬영 후 docs/images/demo-v05.gif 파일을 추가하고 아래 주석을 해제합니다.
<p align="center">
  <img src="docs/images/demo-v05.gif" alt="Wobble v0.5 데모" width="760">
</p>
-->

내 API 키나 로컬 Ollama로 AI를 쓰고 싶을 뿐인데도 매달 AI 구독료를 내야 하거나, Gemini·OpenAI·Claude·로컬 모델을 오갈 때마다 앱과 브라우저 창을 번갈아 열어야 해서 번거로우셨나요?

2026년 12월 확인 기준(미국 USD 기준, 한국 원화 공식가 미확인), Raycast for Windows는 v2.2부터 BYOK와 로컬 Ollama를 지원하지만 무료 플랜에는 AI가 없고 개인 API 키·로컬 모델 연결에도 월 $10 Pro 구독이 필수이며([Raycast 요금제](https://www.raycast.com/pricing), [BYOK 매뉴얼](https://manual.raycast.com/ai/bring-your-own-key), [Windows v2.2](https://www.raycast.com/changelog/windows/2-2)), ChatGPT Desktop($8~$20+/월)과 Microsoft Copilot(Microsoft 365 $9.99~$30/월) 역시 각사 유료 구독에 묶여 있습니다([ChatGPT 요금제](https://learn.chatgpt.com/docs/pricing), [Copilot 개인 요금제](https://www.microsoft.com/en/copilot/pricing/individuals)).

**Wobble v0.5는 무료 버전에서도 5종 AI 프로바이더(Gemini·OpenAI·Claude·로컬 Ollama·OpenAI 호환)를 실시간 스트리밍·DPAPI 키 분리·원인별 연결 진단과 함께 바로 연결하고, 옵트인 로컬 폴더 텍스트·코드 검색·시크릿 가드·슬래시(`/`) 명령·영구 대화 세션·할 일·데일리 브리핑·웹훅·커서/펫 유틸리티까지 한 흐름으로 묶어 주는 Windows 전용 AI/AX 데스크톱 워크스페이스입니다.**

## 설치

1. [릴리스 페이지](https://github.com/puicu9/wobble/releases/latest)의 **Assets**에서 `Wobble_0.5.0_x64-setup.exe`를 내려받습니다.
2. 받은 파일을 실행합니다. 관리자 권한은 필요하지 않습니다.
3. 파란 **"Windows의 PC 보호"** 화면이 나오면 **추가 정보 → 실행**을 누릅니다.
4. 설치가 끝나면 Wobble이 실행되며, 이후에는 화면 오른쪽 아래 알림 영역(트레이)의 Wobble 아이콘이나 단축키(`Ctrl+Alt+A` 말풍선, `Ctrl+Alt+Q` 클립보드 AX)로 바로 호출할 수 있습니다.

> **왜 Windows SmartScreen 경고가 나오나요?**  
> Wobble 설치 파일에는 아직 코드 서명(개발자 신원을 증명하는 디지털 서명)이 없어 Windows SmartScreen이 "알 수 없는 게시자"로 안내할 수 있습니다. 파일이 위험하다는 뜻이 아니라 Windows가 이 게시자를 아직 모른다는 뜻입니다. 반드시 이 GitHub 저장소의 릴리스 페이지에서 직접 받은 파일인지 확인한 뒤 실행 여부를 판단해 주세요. 자세한 안내: [자주 묻는 질문](docs/FAQ.md)

**끄기 · 삭제:** 창 닫기(X)는 창만 숨깁니다. 완전히 종료하려면 트레이 아이콘 우클릭 → **종료**를 누릅니다. 삭제는 Windows **설정 → 앱 → 설치된 앱**에서 진행합니다. 사용자 설정·대화 기록(`chat_sessions.json`)·저장한 이미지(`%APPDATA%\com.wobble.app`)는 기본적으로 보존되며, 함께 지우려면 제거 화면에서 **"사용자 설정·대화 기록·저장한 이미지"** 삭제 옵션을 선택하거나 해당 폴더를 직접 삭제합니다.

## Free vs Pro 비교

> Wobble은 핵심 AI 연결·스트리밍·프라이버시 가드를 영구 무료(Free)로 개방하고, 로컬 지식 폴더·다중 세션·AX 자동화 확장을 일회성 영구 라이선스(Pro, 7일 무료 체험 제공 · 판매가는 정식 출시 시 공개)로 제공합니다.

| 영역 | Free (영구 무료) | Pro (일회성 영구 라이선스 · 7일 무료 체험) |
| :--- | :--- | :--- |
| **AI 연결 & 스트리밍** | 5종 프로바이더(Gemini·OpenAI·Claude·Ollama·OpenAI 호환) 무료 연결, DPAPI 키 분리·마스킹, 원인별 연결 진단, 실시간 스트리밍·즉시 중단·실패 원문 복원·표/인용구·IME 안전 | Free 전체 + 말풍선 상단 빠른 프로바이더/모델 원클릭 전환기 |
| **프라이버시 · 명령 · 단축키** | 화면/영역 캡처, 클립보드 4대 액션, 클라우드 시크릿 감지·마스킹 가드, 내장 슬래시(`/`) 7종, 전역 클립보드 단축키(`Ctrl+Alt+Q` 질문 대기), 단축키 충돌 경고 | Free 전체 + 커스텀 퀵 스킬 4개 슬래시 통합, 클립보드 단축키 즉시 자동 실행(요약/번역/에러) |
| **대화 맥락 & 세션** | 1:1 단발성 질문, 최근 1세션 열람 | 다턴 대화 맥락(6턴/12메시지) + 영구 다중 대화 세션(최대 20세션 검색·전환) |
| **파일 첨부 & 로컬 지식** | 말풍선 직접 파일 첨부 1개, 기본 로컬 노트(`Wobble_Notes.md`) 저장·미리보기 | 파일 첨부 최대 3개, 지정 로컬 폴더(최대 3폴더) 텍스트·코드 온디바이스 BM25 검색 + 출처 배지, 노트 프로필 4종 + 노트 참고 |
| **AX 워크플로우** | 로컬 템플릿 기반 수동 데일리 브리핑 생성·노트 저장 | 전문 역할 4종, Quick Todo(인라인 수정·완료 비우기·AI 추출), AI 데일리 브리핑 + 예약 알림, Slack/Discord `https://` 웹훅 전송·테스트, 웰니스 리마인더 |
| **커서 · 발표 · 데스크톱 펫** | 흔들기 커서·도형·단일 이모지·스포트라이트(`Ctrl+Alt+F`)·좌클릭 물결·고양이 펫·포모도로·고스트 모드(`Ctrl+Shift+G`) | 15종 캐릭터 순환·내 이미지/로컬 배경 제거·멀티 클릭 물결·동물 6종/털색/사진 펫·프리셋·앱 아이콘 4종 |

## 프라이버시 및 데이터 전송 원칙 (3단계 구분)

Wobble은 데이터 흐름을 3단계로 명확히 구분해 공개합니다.

1. **Wobble 자체 서버 수집 없음(무텔레메트리):** 사용 통계, 대화 로그, 오류 리포트, 개인 설정을 Wobble 개발자 서버로 수집하지 않습니다. 설정·DPAPI 암호화 API 키·대화 세션(`chat_sessions.json`)은 내 PC의 `%APPDATA%\com.wobble.app`에만 저장되며, 대화 기록 저장은 설정에서 끌 수 있고 원클릭 전체 삭제도 지원합니다.
2. **로컬 Ollama 사용 시 PC 밖 전송 없음:** 로컬 Ollama와 온디바이스 BM25 로컬 폴더 검색을 사용할 때는 질문·문서 인덱싱·검색이 모두 내 PC 안에서만 처리됩니다.
3. **클라우드 BYOK/웹훅은 사용자가 실행할 때만 선택한 대상(API/웹훅)으로 직접 전송:** Gemini·OpenAI·Claude·원격 OpenAI 호환 API와 Slack/Discord 웹훅은 사용자가 명시적으로 실행할 때만 해당 대상 주소로 직접 전송됩니다. 원격 전송 직전 API 키·인증 토큰·개인키 패턴이 감지되면 경고를 띄워 마스킹 후 전송하거나 로컬 Ollama로 전환할 수 있게 돕습니다.

## 지원 범위 및 알아 두실 점

- **로컬 지식 폴더 검색 범위:** 지정한 로컬 폴더(Pro 최대 3폴더)의 **텍스트·코드 19종 확장자**(`.md`, `.txt`, `.ts`, `.tsx`, `.js`, `.jsx`, `.rs`, `.py`, `.java`, `.go`, `.json`, `.yaml`, `.yml`, `.toml`, `.csv`, `.log`, `.html`, `.css`, `.sql`)만 온디바이스 BM25로 검색합니다(PDF·DOCX·HWP 미지원).
- **시크릿 감지 가드(`E24`) 범위:** 원격 클라우드 전송 전 API 키·인증 토큰·개인키 패턴을 사전 감지해 마스킹을 제안하는 경량 보호 기능입니다(이미지 OCR 검출·엔터프라이즈 DLP 아님).
- **프라이버시 전송 경계:** 위 3단계 원칙에 따라 Wobble 자체 서버 수집은 없으며, 클라우드 BYOK·웹훅 사용 시에는 사용자가 실행할 때 선택한 대상(API/웹훅)으로 직접 전송됩니다.

## 시스템 요구 사항

| 항목 | 내용 |
| :--- | :--- |
| **운영체제** | Windows 10 / 11 (64비트) |
| **화면 언어** | 한국어 / English |
| **관리자 권한** | 필요 없음 |
| **네트워크** | 커서·펫·로컬 Ollama 사용 시 외부 연결 불필요 / 클라우드 BYOK·웹훅 사용 시 인터넷 필요 |
| **macOS · Linux** | 지원하지 않음 |

## 문제 신고 · 제안

버그 신고나 기능 제안은 [Issues](https://github.com/puicu9/wobble/issues)에 남겨 주세요. 먼저 [자주 묻는 질문](docs/FAQ.md)에서 Ollama 연결 진단·SmartScreen·단축키 설정 안내를 확인하실 수 있습니다.

## 라이선스

<!-- 라이선스 확정 후 이 절을 갱신하고 저장소 루트에 LICENSE 파일을 추가합니다. -->
라이선스: **(정식 공개 전 확정 예정)**

Wobble에 포함된 타사 구성 요소 고지는 [THIRD_PARTY_NOTICES.txt](public/THIRD_PARTY_NOTICES.txt)에서 확인할 수 있습니다.

---

<sub>Wobble은 Microsoft, OpenAI, Raycast와 관련 없는 독립 개인 프로젝트입니다.</sub>
