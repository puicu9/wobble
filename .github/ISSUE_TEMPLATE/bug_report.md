---
name: 버그 신고 (Bug Report)
about: Wobble이 기대대로 동작하지 않거나 오류가 발생할 때 제보해 주세요.
title: "[Bug] "
labels: bug
assignees: ''
---

<!-- ⚠️ 민감정보 주의: API 키(sk-..., AIza..., ghp_...), STT 키, MCP 시크릿 환경변수, 원격 MCP Bearer 토큰, 라이선스 키(WOB1.), 웹훅 URL(.wobblepack 내부 포함), 개인·사내 문서(PDF/DOCX/XLSX) 내용, 스크린샷 속 민감 화면, Windows 사용자 계정명은 반드시 가리고 올려 주세요. -->

## 1. 어떤 문제가 발생했나요?
<!-- 한두 문장으로 증상을 적어 주세요.
예: 로컬 전용 모드에서 원격 호출 시 E30이 예상과 다르게 동작합니다. / 스캔 PDF 로컬 OCR 실행 시 E31이 뜹니다. / 원격 Streamable HTTP MCP 연결에서 E32가 발생합니다. / .wobblepack 가져오기 시 E33이 뜹니다. -->

## 2. 기대한 동작
<!-- 원래 어떻게 동작해야 한다고 생각하셨나요? -->

## 3. 환경 정보
- **Windows 버전:** <!-- 예: Windows 11 24H2 (시작 → 설정 → 시스템 → 정보) -->
- **Wobble 버전:** <!-- 예: 0.7.0 (설정 창 > Pro / 정보 탭 또는 설치 파일명 Wobble_<버전>_x64-setup.exe 확인) -->
- **라이선스 상태:** [ ] Free  [ ] 7일 무료 체험  [ ] Pro
- **사용 중인 AI 프로바이더 / 라우팅 구성:**
  - [ ] Gemini (BYOK)  [ ] OpenAI (BYOK)  [ ] Claude (BYOK)  [ ] Ollama (로컬)  [ ] OpenAI 호환 (`openai_compat`)
  - [ ] AI 기능 미사용 (커서·스포트라이트·물결·펫·설치)
  - **프라이버시 모드:** [ ] `standard`  [ ] `local_preferred`  [ ] `local_only`
  - **로컬→클라우드 폴백 허용(`allow_cloud_fallback`):** [ ] OFF (기본)  [ ] ON
  - **사용 모델명 / 체인 순서 (해당 시):** <!-- 예: 1순위 Ollama llama3.2 → 2순위 Gemini 2.5 Flash -->
- **문제가 발생한 v0.7 기능 영역 (해당 항목 체크):**
  - [ ] 백그라운드 지식 역색인(`knowledge_index.json`) · 한국어 검색 · PDF 서브프로세스 격리
  - [ ] 멀티 프로바이더 스마트 라우팅 · 자동 폴백 · `local_only` 로컬 전용 모드 · 히스토리 압축
  - [ ] 앱 인식 컨텍스트(프로필/차단 목록) · 멀티 이미지(`/compare`) · OS 내장 로컬 OCR
  - [ ] MCP 2.0 (네이티브 병렬 툴콜 · 원격 Streamable HTTP · `claude_desktop_config.json` 가져오기 · 세션 허용)
  - [ ] `.wobblepack` 내보내기/가져오기(`ed25519` 배지 · 권한 요약) · 5단계/트리거 워크플로우
  - [ ] 기존 기능 (음성 STT/TTS · 세션 내보내기 · 시크릿 가드 · 단축키 · 커서 · 펫 · 다국어)
- **세부 환경 (해당 영역 문제 시 기입):**
  - **지식 색인 / PDF 격리 문제 시:** <!-- 폴더 파일 수, 문제 파일 확장자/크기, 설정 실패 목록 표시 내용 -->
  - **로컬 OCR 문제 시:** <!-- 스캔 PDF 페이지 수, Windows 설치 언어/OCR 언어팩 상태, 첨부 OCR vs 지식 폴더 OCR -->
  - **원격/로컬 MCP 문제 시:** <!-- stdio vs Streamable HTTP, 프로바이더명, `claude_desktop_config.json` 가져오기 여부, `[🔄 재시작]` 시도 여부 -->
  - **`.wobblepack` / 워크플로우 문제 시:** <!-- 공식 서명 팩 여부, 단계 수·포함 단계(`knowledge_search`/`mcp_tool`/`ocr_file`), 수동 vs 단축키/예약 트리거 -->
- **모니터 / 배율 (화면·멀티 캡처·펫 문제 시):** <!-- 예: 2대, 100% + 150% -->

## 4. 재현 절차
1.
2.
3.

- **발생 빈도:** [ ] 항상  [ ] 가끔  [ ] 한 번만

## 5. 화면에 표시된 오류 코드 (해당 항목 체크)
- [ ] `E10` (Pro 전환 안내) / `E11`~`E18` (라이선스·AI 연결·스트리밍 오류)
- [ ] `E19` (단축키 중복/금지 — 워크플로우 트리거 포함) / `E20` (AI 스트리밍 타임아웃)
- [ ] `E21` (URL 스킴 오류 — AI · STT · 원격 MCP `https://`) / `E22` (웹훅 오류)
- [ ] `E23` (파일 첨부/경로·용량 오류) / `E24` (시크릿 감지 경고 — OCR·폴백·원격 MCP 인자·워크플로우 포함)
- [ ] `E25` (오피스 추출 실패 · 스캔 PDF · 암호화 · 매크로 · 손상)
- [ ] `E26` (로컬 MCP 실행·통신·타임아웃 오류) / `E27` (MCP 툴 거절 · 최대 라운드 초과)
- [ ] `E28` (마이크 권한·장치·STT 오류) / `E29` (세션 내보내기 · 워크플로우 설정/실행 오류)
- [ ] `E30` (`local_only` 로컬 전용 모드에서 원격 요청 차단)
- [ ] `E31` (OS 내장 로컬 OCR 언어팩 미설치 · WinRT OCR 실패)
- [ ] `E32` (원격 Streamable HTTP MCP 연결 · Bearer 인증 실패)
- [ ] `E33` (`.wobblepack` 형식 · 스키마 · 서명 오류)
- [ ] `E34` (지식 폴더 백그라운드 색인 일부 파일 스킵/실패)
- [ ] `[연결 테스트]` AI 진단 코드: <!-- 예: ollama_unreachable / ollama_model_missing / auth_failed / proxy_or_tls / rate_limit -->
- [ ] `[툴 목록 테스트]` MCP 진단 코드: <!-- 예: command_not_found / spawn_failed / timeout / protocol_error -->
- [ ] 오류 코드 없음

### 오류 문구 / 스크린샷
<!-- 배너 문구를 그대로 복사하거나, 민감정보를 가린 스크린샷을 첨부해 주세요. -->

## 6. 추가 정보
<!-- 함께 실행 중인 프로그램(VPN/사내 프록시, 백신, 로컬 Ollama/Whisper 버전, 원격 MCP 서버 종류, 한글 IME, 단축키 앱 등)을 적어 주시면 원인 파악에 큰 도움이 됩니다. -->
