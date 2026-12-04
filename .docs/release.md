# Wobble 릴리스 및 코드 서명 가이드

## 1. 자동 빌드 파이프라인 (`.github/workflows/release.yml`)
* **트리거:** `v*` 태그 푸시 또는 GitHub Actions 화면에서 수동 실행(`workflow_dispatch`)
* **산출물:** *(v0.1은 Windows만 지원하므로 macOS 빌드는 중단됨)*
  | 플랫폼 | 러너 | 사용자에게 건넬 파일 |
  | :--- | :--- | :--- |
  | Windows | `windows-latest` | `Wobble_X.Y.Z_x64-setup.exe` (NSIS, 관리자 권한 불필요) |
  | macOS (Apple Silicon + Intel) | *(v0.1 빌드 중단)* | `Wobble_X.Y.Z_universal.dmg` (추후 지원 시 재개) |
* 번들 대상은 `tauri.conf.json`의 `bundle.targets: ["nsis", "dmg"]`로 유지한다. (Windows 작업에서는 `.exe`만 생성되며, macOS 행은 `.github/workflows/release.yml`에서 제외함)
* macOS는 `bundle.macOS.signingIdentity: "-"`로 임시(ad-hoc) 서명한다. 정식 서명이 아니지만 미서명 앱의 "손상되었기 때문에 열 수 없습니다" 차단을 줄인다.
* Windows의 `src-tauri/target/release/wobble.exe` 단독 실행도 가능하나(프론트엔드·모델 내장), 자동 시작이 exe 경로를 등록하므로 파일 이동 시 깨지고 제거 기능이 없다. 배포는 setup.exe를 쓴다.
* macOS 빌드는 Windows에서 할 수 없으므로 CI(또는 Mac)에서만 만든다(v0.1은 중단).
* 빌드가 끝나면 `Wobble vX.Y.Z` 이름의 **릴리스 초안**이 만들어지고 설치 파일이 Assets에 올라간다. 내용을 확인한 뒤 직접 "Publish"한다.
* 태그 이름은 `tauri.conf.json`의 `version`으로 정해진다(`v__VERSION__`).

## 2. 릴리스 절차

### 2.1. 처음 한 번 (저장소 준비)
로컬 git 저장소(`main`)는 만들어져 있으므로 GitHub 원격 저장소를 연결해 올린다(비공개 저장소도 가능).
```powershell
git remote add origin https://github.com/<계정>/wobble.git
git push -u origin main
```
* `public/models/u2netp.onnx`(약 4.5MB)도 함께 커밋해야 누끼 기능이 빌드에 포함된다.
* `node_modules`, `dist`, `src-tauri/target`은 `.gitignore`로 제외된다.

### 2.2. 매 릴리스
1. 버전 올리기: `src-tauri/tauri.conf.json`, `package.json`, `src-tauri/Cargo.toml`의 `version`을 같은 값으로 수정
2. 커밋 후 태그 푸시
   ```powershell
   git commit -am "v0.1.1"
   git tag v0.1.1
   git push origin main --tags
   ```
3. GitHub → Actions에서 빌드 확인 → Releases에서 초안 확인 후 게시

## 3. 코드 서명 · 공증 검토

### 3.1. 서명하지 않고 배포할 때 사용자 경험
| OS | 화면 | 사용자 조치 |
| :--- | :--- | :--- |
| Windows | SmartScreen "Windows의 PC 보호" 경고 | "추가 정보" → "실행" |
| macOS | "확인되지 않은 개발자" / "손상되었기 때문에 열 수 없습니다" | 시스템 설정 → 개인정보 보호 및 보안 → "그래도 열기". "손상됨"이 계속되면 터미널에서 `xattr -cr /Applications/Wobble.app` 실행. 최신 macOS일수록 절차가 번거롭다 |

### 3.2. Windows 코드 서명
* **선택지**
  * **Azure Trusted Signing**(월 구독형 클라우드 서명): CI에서 쓰기 쉽다. 개인 개발자 신원 확인 요건이 있다.
  * **OV 코드 서명 인증서**: 최근 규정상 개인 키를 하드웨어 토큰이나 클라우드 HSM에 보관해야 하므로, CI에서는 클라우드 HSM 서명 서비스가 필요하다.
  * EV 인증서의 SmartScreen 즉시 신뢰 혜택은 사라져, 서명 후에도 다운로드 평판이 쌓일 때까지 경고가 남을 수 있다.
* **Tauri 연동:** `tauri.conf.json`의 `bundle.windows.signCommand`에 서명 도구 명령을 지정한다(Trusted Signing은 `trusted-signing-cli` 사용).
* 가격·신원 요건은 자주 바뀌므로 신청 시점에 공식 문서로 다시 확인한다.

### 3.3. macOS 서명 · 공증
* **필요 조건:** Apple Developer Program 가입(연 $99), "Developer ID Application" 인증서
* **GitHub 시크릿** (등록 후 `release.yml`의 주석 해제)
  | 시크릿 | 내용 |
  | :--- | :--- |
  | `APPLE_CERTIFICATE` | 인증서 `.p12`를 base64로 인코딩한 값 |
  | `APPLE_CERTIFICATE_PASSWORD` | `.p12` 내보내기 비밀번호 |
  | `APPLE_SIGNING_IDENTITY` | 예: `Developer ID Application: 이름 (TEAMID)` |
  | `APPLE_ID` | 공증에 쓸 Apple ID 이메일 |
  | `APPLE_PASSWORD` | Apple ID 앱 전용 비밀번호(appleid.apple.com에서 발급) |
  | `APPLE_TEAM_ID` | 개발자 팀 ID |
* **제약:** `macOSPrivateApi: true`(투명 창)와 비공개 API를 쓰므로 **Mac App Store 제출은 불가**하다. 직접 배포용 Developer ID 서명·공증은 가능하다.

### 3.4. 권장 순서
1. 초기: 서명 없이 GitHub Releases로 배포하고, 릴리스 본문에 3.1의 설치 안내를 적는다.
2. 사용자가 늘면 macOS 공증부터 적용한다(macOS의 미서명 차단이 더 강함).
3. 그다음 Windows 서명(Trusted Signing)을 적용한다.
4. 서명 체계가 갖춰지면 자동 업데이트(`tauri-plugin-updater`, 별도 업데이트 서명 키 필요)를 검토한다.

## 4. 알려진 확인 필요 사항
* macOS 빌드는 아직 한 번도 실행되지 않았다. 첫 CI 실행에서 macOS 전용 코드(`app_icon.rs`의 `cfg(target_os = "macos")` 등) 컴파일 오류가 나올 수 있다.
* 클릭 물결 효과는 Windows(`GetAsyncKeyState`)에서만 동작한다. macOS는 `mouse.rs`의 `is_left_down`이 `None`을 반환하므로 `CGEventSourceButtonState` 구현이 필요하다.
* 스포트라이트 전역 단축키는 macOS에서 실기기 확인이 필요하다. (전체 화면 Space 위 표시, 다른 앱과의 단축키 충돌)
