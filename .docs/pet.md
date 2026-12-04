# 데스크톱 펫(돌아다니는 캐릭터) 설계안

## 1. 개요
* **목적:** 기존 커서 강조 기능에 더해, 오리지널 동물 캐릭터가 화면 하단(작업표시줄 위)을 걸어 다니고, 마우스를 흔들면 커서 쪽으로 달려오는 "데스크톱 펫" 기능을 추가한다.
* **범위:** Windows / macOS 공통. 기존 오버레이(커서 강조)와 독립적으로 켜고 끌 수 있다.
* **저작권 원칙:**
  * 앱에는 **직접 만든 캐릭터만** 넣는다. 지금 있는 `cat | dog | rabbit | bear | fox | panda` SVG를 확장해서 쓴다.
  * 포켓몬 같은 타사 캐릭터의 이미지, 이름, 스프라이트는 번들에 넣지 않고, 예시나 프리셋으로도 쓰지 않는다.
  * 사용자 이미지 모드는 사용자가 직접 올린 파일만 쓴다. 설정 화면에 "직접 권리를 가진 이미지만 사용하세요"라는 안내 문구를 넣는다.

---

## 2. 핵심 요구사항

### 2.1. 행동
| 상태 | 설명 | 전이 조건 |
| :--- | :--- | :--- |
| `idle` | 제자리에서 숨쉬기(살짝 위아래로 움직임), 가끔 눈 깜빡임 | 2~6초 뒤 무작위로 `walk` / `sit` |
| `walk` | 목표 X 좌표를 향해 걸음. 이동 방향에 따라 좌우 반전 | 목표에 도착하면 `idle` |
| `sit` | 앉아서 쉼 | 4~10초 뒤 `idle`, 일정 확률로 `sleep` |
| `sleep` | 눈 감고 "Zzz" 표시 | 커서가 다가오거나 흔들기가 감지되면 `idle` |
| `run` | 흔들기가 감지되면 커서 아래 X 좌표로 빠르게 이동 | 도착하면 `cheer` |
| `cheer` | 제자리 점프 1~2회 | 1초 뒤 `idle` |
| `held` | 마우스로 잡혀 목덜미를 잡힌 듯 커서에 매달림 (커서 흔들기 강조 중지) | 버튼을 떼면 `fall` |
| `dizzy` | 잡은 채 흔들면 휘청거림 (흔들기 후 0.4초 유지) | 흔들기를 멈추면 `held`, 떼면 `fall` |
| `fall` | 놓은 자리에서 중력으로 바닥선까지 낙하 | 바닥에 닿으면 `land` |
| `land` | 착지하며 납작해졌다 복원 | 0.3초 뒤 `idle` |

* 평소 이동은 **바닥선**(현재 모니터 작업 영역의 아래 끝) 위에서 X축으로만 한다. 벽타기는 넣지 않는다.
* **잡기(P4):** 커서가 펫 몸통 위에 있을 때만 클릭 통과를 풀고, 그 외에는 클릭 통과를 유지한다. 다른 모니터에 놓으면 그 모니터에 머문다(펫을 숨기면 초기화). 놓기는 펫 창 `pointerup`과 Windows 버튼 상태(`mouse.rs`)로 이중 감지한다.
* 펫 창은 클릭 통과 상태를 유지하므로 사용자 작업을 방해하지 않는다.

### 2.2. 설정 항목 (설정 창 "펫" 섹션)
| 필드 | 타입 / 범위 | 기본값 | 설명 |
| :--- | :--- | :--- | :--- |
| `pet_enabled` | bool | `false` | 펫 표시 여부 |
| `pet_kind` | `cat \| dog \| rabbit \| bear \| fox \| panda \| image` | `cat` | 캐릭터 종류 (`image` = 사용자 이미지, `panda`는 털 색상과 무관하게 흑백 고정) |
| `pet_color` | `#rrggbb` | `#f4a259` | 털 색상 (음영은 `shadecolor`로 자동 계산) |
| `pet_size` | u32, 48~160 | 96 | 표시 크기 (논리 px) |
| `pet_speed` | u32, 1~10 | 5 | 걷기 속도 단계 |
| `pet_follow_shake` | bool | `true` | 흔들기를 감지하면 커서 쪽으로 달려올지 |

* 필드는 기존 규칙대로 snake_case로 짓는다.
* **구현 결정 (P1):** 커서 설정(`AppSettings`)에 섞지 않고 별도 `PetSettings`로 분리해 같은 저장소 파일의 `pet` 키에 저장한다(`get_pet_settings` / `save_pet_settings` 커맨드, `pet-settings-changed` 이벤트).
  * 이유 1: 설정 창의 `readform()`은 숫자가 아닌 값을 모두 문자열로 바꾸므로, bool 필드(`pet_enabled`)가 섞이면 저장할 때 역직렬화가 실패한다.
  * 이유 2: 트레이에서 펫을 켜고 끈 뒤 설정 창이 예전 값을 다시 저장하면 그 변경이 덮어써진다.
* P1에서 `pet_enabled`, `pet_kind`, `pet_color`, `pet_size`, `pet_speed`를, P2에서 `pet_follow_shake`를, P3에서 `pet_image_file`, `pet_hide_fullscreen`(기본 true)을 구현했다. (`pet_monitor`는 P3에서 추가했다가 다중 모니터 이동 구현 후 제거)
* 설정 창 "펫" 탭은 커서 폼과 별도 폼(`pet-form`)으로 저장하며, bool 필드는 체크박스로 읽는다(`settings/pet/pet-panel.ts`).

### 2.3. 트레이 메뉴
* "펫 보이기" 체크 메뉴를 추가한다. `pet_enabled`와 연동해 저장하고 `settings-changed` 이벤트를 보낸다.
* 기존 "일시정지"는 커서 강조만 멈춘다. 펫까지 멈출지는 3.6절을 참고한다.

---

## 3. 아키텍처 설계

### 3.1. 방식 선택: 작은 창 이동 vs 전체 화면 오버레이
| 방식 | 장점 | 단점 |
| :--- | :--- | :--- |
| **A. 작은 펫 전용 창을 이동** (채택) | 기존 overlay와 같은 패턴. 투명 영역이 작아서 GPU와 합성 비용이 낮음. 다중 모니터 사이 이동이 자연스러움 | 프레임마다 `set_position`을 호출해야 함 |
| B. 모니터마다 전체 화면 투명 창 + CSS로 이동 | 애니메이션이 매끄러움 | 모니터 수만큼 창이 필요. 큰 투명 창은 Windows DWM 비용이 큼. 전체 화면 앱과 충돌 가능 |

→ 기존 `overlay.rs`와 같은 구조인 **A안**을 쓴다. 이동은 30fps로 하고, 걷는 동작 자체는 CSS 애니메이션이 담당하므로 30fps로도 부드럽게 보인다.

### 3.2. 창 구성 (`tauri.conf.json`)
```json
{
  "label": "pet",
  "url": "pet.html",
  "width": 160,
  "height": 160,
  "decorations": false,
  "transparent": true,
  "alwaysOnTop": true,
  "skipTaskbar": true,
  "resizable": false,
  "focusable": false,
  "shadow": false,
  "visible": false
}
```
* `capabilities/default.json`의 `windows`에 `"pet"`을 추가한다.
* `vite.config.ts`의 `build.rolldownOptions.input`에 `pet: "pet.html"`을 추가한다.
* 창 크기는 `pet_size`(논리 px)에 현재 모니터의 `scale_factor`를 곱한 물리 px로 맞춘다. 점프 여유를 위해 높이에 약 20%를 더한다.

### 3.3. 역할 분담 (Rust ↔ Frontend)
* **Rust (`pet.rs`)가 위치의 기준을 갖는다.** 상태 기계, 좌표 계산, 창 이동을 맡는다.
* **Frontend (`src/pet/main.ts`)는 보여주기만 한다.** `pet-state` 이벤트를 받아 `data-state`, `data-facing` 속성을 바꾸고, 그에 맞는 CSS 애니메이션을 재생한다.

```
[pet.rs 스레드, 33ms 주기]
  설정 확인(enabled/size/speed) ─┐
  흔들기 신호 확인(overlay.rs) ──┤→ 상태 기계 갱신 → 좌표 계산 → pet 창 set_position
  커서 위치 확인(sleep 해제용) ──┘                 └→ 상태가 바뀔 때만 emit_to("pet", "pet-state", {state, facing})
```

### 3.4. Rust 모듈 구조 (`src-tauri/src/pet.rs`)
```rust
/// 펫 행동 상태
enum PetState {
    Idle { until: Instant },
    Walk { target_x: f64 },
    Sit { until: Instant },
    Sleep,
    Run { target_x: f64 },
    Cheer { until: Instant },
}

/// 펫 위치/방향 (물리 px, 바닥선 기준)
struct PetBody {
    x: f64,          // 펫 중심 X
    facing: i8,      // -1 왼쪽, 1 오른쪽
}

const PET_LABEL: &str = "pet";
const TICK: Duration = Duration::from_millis(33);

pub fn init(app: &AppHandle) -> tauri::Result<()>;   // 클릭 통과 설정, 스레드 시작
pub fn notify_shake(cursor: PhysicalPosition<f64>);  // overlay.rs에서 흔들기 감지 시 호출
fn run_loop(app: AppHandle, pet: WebviewWindow);
fn floor_rect(app: &AppHandle, mode: &str) -> Option<PhysicalRect>; // 대상 모니터의 작업 영역
fn next_state(...) -> PetState;                       // 무작위 전이 (간단한 xorshift 사용, 외부 crate 없음)
```
* **흔들기 연동:** `overlay.rs`의 `Idle → Active` 전이 지점에서 `pet::notify_shake(cursor)`를 호출한다. 내부는 `static SHAKE: Mutex<Option<PhysicalPosition<f64>>>`에 저장하고, 펫 루프가 `take()`로 소비한다. 흔들기 판별 로직은 새로 만들지 않고 기존 것을 그대로 쓴다.
* **바닥선:** Tauri v2 `Monitor::work_area()`(작업표시줄을 뺀 영역)의 아래 끝을 쓴다. API를 쓸 수 없는 환경에서는 `monitor.size()` 높이에서 48px를 뺀 값을 쓴다.
* **이동 속도:** `speed_px_per_sec = 40 + 16 * pet_speed`(논리 px)에 scale_factor를 곱한다. `run` 상태는 그 3배로 한다. 달려오는 중 계속 흔들면(마지막 흔들기 알림 후 300ms 이내) 2배 더 빠른 `dash`(전력 질주) 상태가 되고, 흔드는 위치를 옮기면 목적지도 따라간다. (구현·실기기 확인 완료)
* **경계 처리:** X는 `[rect.x + w/2, rect.x + rect.width - w/2]` 범위로 clamp한다. 펫은 놓아 둔(또는 걸어가 도착한) 모니터에 머문다. 위치는 저장소 `pet_home` 키에 저장해 재시작 후에도 유지하고, 그 모니터가 없으면 주 모니터를 쓴다. 다른 모니터에서 흔들면 좌우 배치는 화면 끝까지 달려가 옆 모니터 가장자리로 넘어가고, 위아래 배치는 대상 모니터 위쪽에서 떨어진다. (좌우 배치 듀얼 모니터 실기기 확인 완료)
* **설정 반영:** `SettingsState`에 `pet_params()`를 추가하고 루프에서 매 주기 읽는다(`shake_params()`와 같은 패턴). `pet_enabled = false`가 되면 창을 숨기고 상태를 `Idle`로 초기화한다.

### 3.5. Frontend 구조
| 파일 | 역할 |
| :--- | :--- |
| `pet.html` | `<div id="pet" class="pet" data-state="idle" data-facing="1"></div>` |
| `src/pet/main.ts` | 설정과 `pet-state` 이벤트를 받아 DOM 속성만 갱신 |
| `src/shared/pet.ts` | `renderpet(kind, color)`: 몸통·다리·꼬리·머리를 파츠 그룹(`<g class="pet-leg-front">` 등)으로 나눈 전신 SVG. 얼굴은 `animals.ts`의 `face()`와 색상 유틸을 export해서 재사용 |
| `src/shared/pet.css` | 상태별 키프레임(숨쉬기, 다리 흔들기, 점프, Zzz). 펫 창과 설정 미리보기가 함께 쓰므로 `shared/`에 둔다 |

* **좌우 반전:** `[data-facing="-1"] svg { transform: scaleX(-1); }`
* **다리 애니메이션 예시:**
  ```css
  /* 걷기: 앞/뒤 다리를 엇갈려 흔든다 */
  .pet[data-state="walk"] .pet-leg-front { animation: pet-swing 0.4s ease-in-out infinite alternate; }
  .pet[data-state="walk"] .pet-leg-back  { animation: pet-swing 0.4s ease-in-out infinite alternate-reverse; }
  .pet[data-state="run"]  .pet-leg-front,
  .pet[data-state="run"]  .pet-leg-back  { animation-duration: 0.15s; }
  ```
* **`image` 모드:** 파츠가 없으므로 통통 튀기, 좌우 반전, 잠잘 때 살짝 어두워지기만 적용한다. 기존 `$APPDATA/cursors` 경로를 공유하면 커서 이미지가 바뀔 때 펫도 같이 바뀐다. 펫 이미지를 따로 쓰려면 `images.rs`의 단일 파일 정리 로직을 `cursor-*`, `pet-*` 접두사별로 나눠야 한다(2차 범위).
* **애니메이션 기준점:** SVG의 바닥 중앙(50,100)이 창의 바닥 중앙에 오도록 한다. Rust가 계산하는 창 좌표는 `(x - w/2, floor_y - h)`이다.

### 3.6. 기존 기능과의 관계
| 항목 | 처리 |
| :--- | :--- |
| 트레이 "일시정지" | 커서 강조만 멈춘다. 펫은 "펫 보이기"로 따로 제어한다 |
| 커서 강조와 겹침 | 두 창 모두 클릭 통과·항상 위 설정이라 서로 간섭하지 않는다. 강조 창이 펫 위에 오도록 overlay 창을 표시할 때 `set_always_on_top`을 다시 호출해 순서를 보장한다 |
| 설정 미리보기 | 설정 창 "펫" 섹션에 `renderpet` + `pet.css`로 미리보기를 넣고, 상태 버튼(걷기/잠자기 등)으로 애니메이션을 확인할 수 있게 한다 |

---

## 4. 크로스플랫폼 고려사항
| 항목 | 대응 |
| :--- | :--- |
| macOS Spaces / 전체 화면 | overlay와 같이 `CanJoinAllSpaces` + `FullScreenAuxiliary`를 적용한다 |
| 전체 화면 앱(게임, 영상) | 1차 범위에서는 항상 표시한다. 2차 범위에서 전경 창이 전체 화면이면 숨기는 옵션을 추가한다(Windows `SHQueryUserNotificationState`, macOS `NSApplicationPresentationOptions`) |
| 다중 모니터 DPI | 모든 계산은 물리 px로 하고, 크기와 속도만 해당 모니터의 `scale_factor`로 변환한다 |
| 작업표시줄 위치 | `work_area()`를 쓰므로 하단 외 위치(좌·우·상단)나 자동 숨김도 따라간다. 자동 숨김이면 화면 맨 아래가 바닥선이 된다 |
| 성능 | 상태가 `idle`/`sit`/`sleep`이면 `set_position`을 호출하지 않는다. 이벤트는 상태가 바뀔 때만 보낸다 |

---

## 5. 변경 대상 파일
| 구분 | 파일 | 내용 |
| :--- | :--- | :--- |
| 신규 | `src-tauri/src/pet.rs` | 상태 기계, 이동 루프, `notify_shake` |
| 신규 | `pet.html`, `src/pet/main.ts` | 펫 창 |
| 신규 | `src/shared/pet.ts`, `src/shared/pet.css` | 전신 SVG 렌더링, 애니메이션 (펫 창과 설정 미리보기 공용) |
| 수정 | `src-tauri/src/lib.rs` | `mod pet;`, `pet::init()` 호출 |
| 수정 | `src-tauri/src/overlay.rs` | 흔들기 시작 시 `pet::notify_shake()` 호출 |
| 수정 | `src-tauri/src/settings.rs` | `pet_*` 필드, 보정, `pet_params()` |
| 수정 | `src-tauri/src/tray.rs` | "펫 보이기" 체크 메뉴 |
| 수정 | `src/shared/settings.ts` | `AppSettings`에 `pet_*` 필드 추가 |
| 수정 | `src/shared/animals.ts` | `face()`, `shadecolor()` export |
| 수정 | `src/settings/main.ts`, `index.html` | "펫" 설정 섹션 + 미리보기 |
| 수정 | `tauri.conf.json`, `capabilities/default.json`, `vite.config.ts` | pet 창 등록 |

* 새 crate 의존성은 없다. 무작위 값은 `Instant` 시드 기반의 xorshift로 만든다.

---

## 6. 단계별 로드맵
| 단계 | 내용 | 완료 기준 |
| :--- | :--- | :--- |
| **P1. 걷는 펫** (구현됨) | pet 창, 상태 `idle/walk`, 주 모니터 바닥선, 4종 동물 전신 SVG, `PetSettings`, 트레이 "펫 보이기" | 트레이에서 켜면 펫이 작업표시줄 위를 좌우로 걷다가 쉬기를 반복함 |
| **P2. 행동 확장** (구현됨) | `sit/sleep/run/cheer`, 흔들기 연동(`overlay.rs` → `pet::notify_shake`), 설정 창 "펫" 탭과 미리보기·동작 버튼(`index.html`, `settings/pet/pet-panel.ts`), 잠든 펫은 커서 접근 시 깨어남 | 흔들면 커서 아래로 달려오고, 오래 두면 잠듦. 설정 창에서 종류·색·크기·속도를 바꿀 수 있음 |
| **P3. 확장** (구현됨, 쓰다듬기 보류) | `image` 모드(`pet_image_file`, `save_pet_image`, 커서·펫 이미지 접두사 분리), 놓아 둔 모니터 기억·다른 모니터로 걸어가기(`pet_home`), 전체 화면 앱에서 숨기기(`pet_hide_fullscreen`, `fullscreen.rs` — macOS는 TODO), (선택·보류) 마우스를 올리면 클릭 통과를 잠시 풀고 쓰다듬기 반응 → P4 잡기로 대체 | 다중 모니터·전체 화면 환경 검증 완료 |
| **P4. 잡기·낙하** (구현됨) | `held/dizzy/fall/land`, 몸통 위 클릭 통과 해제, 잡은 동안 커서 흔들기 중지(`overlay.rs` ← `pet::is_held`), 놓은 모니터에 머물기 | 펫을 잡아 흔들면 휘청이고, 놓으면 떨어져 착지함 |

---

## 7. 검증 체크리스트
* [x] 펫이 있는 자리를 클릭해도 아래 창이 정상적으로 클릭된다(클릭 통과).
* [x] 125%, 150% 배율 모니터에서 크기와 바닥선 위치가 맞다.
* [x] 작업표시줄을 좌·우·상단에 두거나 자동 숨김으로 바꿔도 바닥선을 따라간다. (Windows 11은 위치 변경 불가 → 자동 숨김으로 확인)
* [x] 흔들기 강조와 펫 달려오기가 동시에 동작하고, 강조 창이 위에 보인다.
* [x] 펫을 끄면 창이 숨고 CPU 사용률이 0%에 가깝다. (꺼짐 상태 250ms 주기 확인)
* [x] 트레이 "펫 보이기"와 설정 창 펫 표시가 서로 동기화된다. (트레이는 실제 상태 기준으로 전환)
* [x] `idle`일 때 `set_position` 호출과 이벤트 전송이 없다. (코드 확인: 위치 변화·표시 변화가 있을 때만 호출)
* [ ] macOS 전체 화면 Space에서도 표시된다.
* [x] 번들에 타사 캐릭터 에셋이 없다. (펫은 코드로 직접 그림. 커서 캐릭터는 Fluent Emoji MIT 고지 `public/characters/LICENSE.txt` 포함, 누끼 모델·엔진 고지는 `public/models/LICENSE.txt`, `public/THIRD_PARTY_NOTICES.txt`)
* [x] 놓아 둔 모니터에 머물고, 다른 모니터에서 흔들면 그 모니터까지 걸어간다. (커서 모니터 따라가기 모드 제거)
* [x] 달려오는 중 계속 흔들면 전력 질주(`dash`)로 빨라지고, 멈추면 원래 달리기 속도로 돌아온다.
* [x] 개선된 펫 그림(옆모습 몸통 + 정면 얼굴, 여우 `fox` 추가)이 모든 종류·동작(걷기·잠자기·잡힘·낙하·전력 질주 등)에서 어긋나지 않는다.
