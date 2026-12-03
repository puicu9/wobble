use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Listener, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow,
};

use crate::fullscreen;
use crate::mouse;
use crate::settings::{self, SettingsState};
use crate::shake::{ShakeConfig, ShakeDetector};

const PET_LABEL: &str = "pet";
/// 놓아 둔 위치 저장 키 (다시 켜거나 재시작해도 같은 모니터에 나타나도록)
const HOME_STORE_KEY: &str = "pet_home";
/// 펫 이동 주기 (약 30fps, 걷는 동작 자체는 CSS 애니메이션이 담당)
const TICK: Duration = Duration::from_millis(33);
/// 펫이 꺼져 있을 때 설정 확인 주기 (켜면 최대 0.25초 뒤 나타남)
const OFF_TICK: Duration = Duration::from_millis(250);
/// 창 높이 비율 (점프 여유를 위해 너비보다 20% 높게)
const HEIGHT_RATIO: f64 = 1.2;
/// 한 번에 걸어갈 거리 범위 (논리 px)
const WALK_MIN: f64 = 120.0;
const WALK_MAX: f64 = 480.0;
/// 대기 시간 범위 (ms)
const IDLE_MIN_MS: u64 = 2000;
const IDLE_MAX_MS: u64 = 6000;
/// 절전·디버깅 등으로 주기가 크게 밀렸을 때 순간 이동을 막기 위한 최대 경과 시간 (초)
const MAX_DT: f64 = 0.1;
/// 앉아 쉬는 시간 범위 (ms)
const SIT_MIN_MS: u64 = 4000;
const SIT_MAX_MS: u64 = 10000;
/// 대기가 끝났을 때 걷기를 고를 확률(%) — 나머지는 앉기
const WALK_CHANCE: u64 = 60;
/// 앉아 있다가 잠들 확률(%)
const SLEEP_CHANCE: u64 = 30;
/// 달리기 속도 배율 (걷기 대비)
const RUN_MULTIPLIER: f64 = 3.0;
/// 흔드는 중으로 보는 시간 (마지막 흔들기 알림 이후)
const DASH_WINDOW: Duration = Duration::from_millis(300);
/// 흔드는 동안 달리기 추가 배율 (달리기 3배 × 2 = 걷기의 6배)
const DASH_MULTIPLIER: f64 = 2.0;
/// 환호(점프) 시간 (pet.css pet-jump 0.5s × 2회와 맞춤)
const CHEER_DURATION: Duration = Duration::from_millis(1000);
/// 잠든 펫을 깨우는 커서 거리 (펫 너비 배수)
const WAKE_DISTANCE_RATIO: f64 = 1.5;
/// 전체 화면 확인 주기 (매 주기 호출하지 않도록)
const FULLSCREEN_CHECK: Duration = Duration::from_secs(1);
/// 낙하 가속도 (논리 px/s², 모니터 배율을 곱해 사용)
const GRAVITY: f64 = 3000.0;
/// 착지 눌림 시간 (pet.css pet-land와 맞춤)
const LAND_DURATION: Duration = Duration::from_millis(300);
/// 잡았을 때 커서가 닿는 위치 (창 위에서부터의 비율, 목덜미)
const HOLD_ANCHOR: f64 = 0.3;
/// 잡은 채 흔든 뒤 휘청임 유지 시간
const DIZZY_HOLD: Duration = Duration::from_millis(400);
/// 잡기 판정 영역 (창 너비 대비 좌우 절반 폭, 창 높이 대비 아래에서부터 높이)
const HIT_HALF_WIDTH: f64 = 0.35;
const HIT_HEIGHT: f64 = 0.75;

/// 펫 창이 다시 로드되어 현재 상태를 다시 보내야 하는지 여부
static RESYNC: AtomicBool = AtomicBool::new(false);
/// overlay.rs가 전달한 흔들기 위치 (물리 px, 펫 루프가 take()로 소비)
static SHAKE_AT: Mutex<Option<PhysicalPosition<f64>>> = Mutex::new(None);
/// 펫을 잡고 있는지 여부 (overlay.rs가 커서 흔들기 감지를 멈추는 데 사용)
static HELD: AtomicBool = AtomicBool::new(false);
/// 펫 창에서 온 잡기·놓기 요청 (펫 루프가 swap으로 소비)
static GRAB: AtomicBool = AtomicBool::new(false);
static RELEASE: AtomicBool = AtomicBool::new(false);

/// 흔들기 감지 시 커서 위치를 전달한다. (overlay.rs에서 호출)
pub fn notify_shake(cursor: PhysicalPosition<f64>) {
    *SHAKE_AT.lock().unwrap() = Some(cursor);
}

/// 펫을 잡고 있으면 true
pub fn is_held() -> bool {
    HELD.load(Ordering::Relaxed)
}

/// 펫 행동 상태
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Idle {
        until: Instant,
    },
    Walk {
        target_x: f64,
    },
    Sit {
        until: Instant,
    },
    Sleep,
    Run {
        target_x: f64,
    },
    Cheer {
        until: Instant,
    },
    /// 마우스로 잡힌 상태 (last_shake: 잡은 채 마지막으로 흔든 시각)
    Held {
        last_shake: Option<Instant>,
    },
    /// 놓아서 떨어지는 중 (velocity: 아래 방향 속도, 물리 px/s)
    Fall {
        velocity: f64,
    },
    Land {
        until: Instant,
    },
}

/// 펫 창에 보내는 표시 상태 (상태 이름과 바라보는 방향)
#[derive(Clone, Copy, PartialEq, Serialize)]
struct PetView {
    state: &'static str,
    facing: i8,
}

/// 대상 모니터 기준 이동 범위 (물리 px)
#[derive(Clone, Copy)]
struct Bounds {
    min_x: f64,
    max_x: f64,
    /// 바닥선 Y (작업 영역 아래 끝)
    floor_y: f64,
    /// 모니터 배율
    scale: f64,
}

/// 바닥선 위에서 움직이는 펫 (좌표는 물리 px)
struct Pet {
    action: Action,
    /// 펫 중심 X
    x: f64,
    /// 펫 발끝 Y (평소에는 바닥선, 잡히거나 떨어질 때만 달라짐)
    y: f64,
    /// 바라보는 방향 (-1 왼쪽, 1 오른쪽)
    facing: i8,
    rng: XorShift,
}

impl Pet {
    /// 바닥선 범위 안의 무작위 위치에서 대기 상태로 시작한다.
    fn new(now: Instant, bounds: &Bounds) -> Self {
        let mut rng = XorShift::seeded();
        let x = rng.range(bounds.min_x, bounds.max_x);
        let until = now + rng.duration_ms(IDLE_MIN_MS, IDLE_MAX_MS);
        Self {
            action: Action::Idle { until },
            x,
            y: bounds.floor_y,
            facing: 1,
            rng,
        }
    }

    /// 잡혀 있거나 떨어지는 중인지 (바닥선 위가 아닌 상태)
    fn is_airborne(&self) -> bool {
        matches!(self.action, Action::Held { .. } | Action::Fall { .. })
    }

    /// 상태 기계를 한 주기 진행한다. 위치가 바뀌었으면 true를 반환한다.
    /// (speed: 초당 물리 px, shake_x: 흔들기 위치, cursor_near: 잠든 펫 근처에 커서가 있는지)
    fn update(
        &mut self,
        now: Instant,
        dt: f64,
        speed: f64,
        bounds: &Bounds,
        shake_x: Option<f64>,
        cursor_near: bool,
    ) -> bool {
        // 흔들기가 오면 커서 아래로 달려간다 (잡혀 있거나 떨어지는 중에는 무시)
        if let Some(x) = shake_x {
            if !self.is_airborne() {
                self.action = Action::Run {
                    target_x: x.clamp(bounds.min_x, bounds.max_x),
                };
            }
        }
        match self.action {
            Action::Idle { until } => {
                if now >= until {
                    self.action = if self.rng.chance(WALK_CHANCE) {
                        Action::Walk {
                            target_x: self.walk_target(bounds),
                        }
                    } else {
                        Action::Sit {
                            until: now + self.rng.duration_ms(SIT_MIN_MS, SIT_MAX_MS),
                        }
                    };
                }
                false
            }
            Action::Sit { until } => {
                if now >= until {
                    self.action = if self.rng.chance(SLEEP_CHANCE) {
                        Action::Sleep
                    } else {
                        self.idle(now)
                    };
                }
                false
            }
            Action::Sleep => {
                if cursor_near {
                    self.action = self.idle(now);
                }
                false
            }
            Action::Walk { target_x } => {
                if self.step_toward(target_x, speed * dt) {
                    self.action = self.idle(now);
                }
                true
            }
            Action::Run { target_x } => {
                if self.step_toward(target_x, speed * RUN_MULTIPLIER * dt) {
                    self.action = Action::Cheer {
                        until: now + CHEER_DURATION,
                    };
                }
                true
            }
            Action::Cheer { until } => {
                if now >= until {
                    self.action = self.idle(now);
                }
                false
            }
            // 잡힌 위치는 run_loop에서 커서를 따라 갱신
            Action::Held { .. } => true,
            Action::Fall { velocity } => {
                let velocity = velocity + GRAVITY * bounds.scale * dt;
                self.y += velocity * dt;
                self.action = if self.y >= bounds.floor_y {
                    self.y = bounds.floor_y;
                    Action::Land {
                        until: now + LAND_DURATION,
                    }
                } else {
                    Action::Fall { velocity }
                };
                true
            }
            Action::Land { until } => {
                if now >= until {
                    self.action = self.idle(now);
                }
                false
            }
        }
    }

    /// 목표 X로 한 걸음 이동한다. 도착하면 true를 반환한다.
    fn step_toward(&mut self, target_x: f64, step: f64) -> bool {
        let remaining = target_x - self.x;
        if remaining.abs() <= step {
            self.x = target_x;
            return true;
        }
        self.facing = if remaining < 0.0 { -1 } else { 1 };
        self.x += remaining.signum() * step;
        false
    }

    /// 무작위 시간만큼 대기하는 상태를 만든다.
    fn idle(&mut self, now: Instant) -> Action {
        Action::Idle {
            until: now + self.rng.duration_ms(IDLE_MIN_MS, IDLE_MAX_MS),
        }
    }

    /// 현재 위치에서 좌우 무작위 방향으로 일정 거리만큼 걸어갈 목표 X
    fn walk_target(&mut self, bounds: &Bounds) -> f64 {
        let distance = self.rng.range(WALK_MIN, WALK_MAX) * bounds.scale;
        let direction = if self.rng.next() % 2 == 0 { -1.0 } else { 1.0 };
        let mut target_x = self.x + direction * distance;
        // 화면 끝을 넘으면 반대 방향으로 돌아선다
        if target_x < bounds.min_x || target_x > bounds.max_x {
            target_x = self.x - direction * distance;
        }
        target_x.clamp(bounds.min_x, bounds.max_x)
    }

    /// 커서 위치가 펫 몸통(잡기 판정 영역) 안인지 (width/height: 창 크기)
    fn hit(&self, cursor: PhysicalPosition<f64>, width: f64, height: f64) -> bool {
        (cursor.x - self.x).abs() <= width * HIT_HALF_WIDTH
            && cursor.y <= self.y
            && cursor.y >= self.y - height * HIT_HEIGHT
    }

    /// 현재 표시 상태 (dashing: 달리는 중 계속 흔들리고 있는지)
    fn view(&self, now: Instant, dashing: bool) -> PetView {
        PetView {
            state: match self.action {
                Action::Idle { .. } => "idle",
                Action::Walk { .. } => "walk",
                Action::Sit { .. } => "sit",
                Action::Sleep => "sleep",
                Action::Run { .. } => {
                    if dashing {
                        "dash"
                    } else {
                        "run"
                    }
                }
                Action::Cheer { .. } => "cheer",
                // 잡은 채 흔든 직후에는 휘청임 표시
                Action::Held { last_shake } => {
                    if last_shake.is_some_and(|shaken| now.duration_since(shaken) < DIZZY_HOLD) {
                        "dizzy"
                    } else {
                        "held"
                    }
                }
                Action::Fall { .. } => "fall",
                Action::Land { .. } => "land",
            },
            facing: self.facing,
        }
    }
}

/// 외부 crate 없이 쓰는 간단한 의사 난수 생성기 (행동 무작위화 용도)
struct XorShift(u64);

impl XorShift {
    /// 현재 시각으로 시드를 만든다.
    fn seeded() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(nanos | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// [min, max) 범위의 실수
    fn range(&mut self, min: f64, max: f64) -> f64 {
        if max <= min {
            return min;
        }
        let unit = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
        min + (max - min) * unit
    }

    /// percent% 확률로 true
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    /// [min_ms, max_ms) 범위의 시간
    fn duration_ms(&mut self, min_ms: u64, max_ms: u64) -> Duration {
        Duration::from_millis(self.range(min_ms as f64, max_ms as f64) as u64)
    }
}

/// 모니터 작업 영역 기준 이동 범위와 펫 창 크기(물리 px 너비·높이)를 계산한다.
fn monitor_bounds(monitor: &Monitor, pet_size: u32) -> (Bounds, f64, f64) {
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    // 창 크기: 설정 크기(논리 px) × 배율, 높이는 점프 여유 포함
    let width = (pet_size as f64 * scale).round();
    let height = (width * HEIGHT_RATIO).round();
    // 바닥선: 작업 영역(작업표시줄 제외)의 아래 끝, X는 창이 화면 밖으로 나가지 않는 범위
    let bounds = Bounds {
        min_x: area.position.x as f64 + width / 2.0,
        max_x: area.position.x as f64 + area.size.width as f64 - width / 2.0,
        floor_y: area.position.y as f64 + area.size.height as f64,
        scale,
    };
    (bounds, width, height)
}

/// 두 모니터 작업 영역이 가로로 겹치는지 (위아래로 놓인 배치)
fn overlaps_x(a: &Monitor, b: &Monitor) -> bool {
    let (a, b) = (a.work_area(), b.work_area());
    let a_end = a.position.x + a.size.width as i32;
    let b_end = b.position.x + b.size.width as i32;
    a.position.x < b_end && b.position.x < a_end
}

/// 옆 모니터의 들어오는 쪽 가장자리에 펫을 놓고 흔든 곳까지 계속 달려가게 한다.
fn enter_monitor(pet: &mut Pet, target: &Monitor, point: PhysicalPosition<f64>, pet_size: u32) {
    let (bounds, _, _) = monitor_bounds(target, pet_size);
    let toward_right = target.position().x as f64 > pet.x;
    pet.x = if toward_right { bounds.min_x } else { bounds.max_x };
    pet.y = bounds.floor_y;
    pet.facing = if toward_right { 1 } else { -1 };
    pet.action = Action::Run {
        target_x: point.x.clamp(bounds.min_x, bounds.max_x),
    };
}

/// 위아래로 놓인 모니터는 걸어갈 길이 없으므로, 대상 모니터 위쪽 흔든 곳에서 떨어지게 한다.
fn drop_in(pet: &mut Pet, target: &Monitor, point: PhysicalPosition<f64>, pet_size: u32) {
    let (bounds, _, height) = monitor_bounds(target, pet_size);
    pet.x = point.x.clamp(bounds.min_x, bounds.max_x);
    pet.y = target.work_area().position.y as f64 + height;
    pet.action = Action::Fall { velocity: 0.0 };
}

/// 놓아 둔 위치를 저장한다. (실패해도 동작에는 영향 없음)
fn save_home(app: &AppHandle, point: PhysicalPosition<f64>) {
    let _ = settings::write_store(app, HOME_STORE_KEY, &(point.x, point.y));
}

/// 펫 창을 클릭 통과로 설정하고 이동 스레드를 시작한다.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let window = app
        .get_webview_window(PET_LABEL)
        .expect("pet 창이 tauri.conf.json에 정의되어 있어야 합니다");
    window.set_ignore_cursor_events(true)?;

    // 펫 창 화면이 준비되면(새로고침 포함) 현재 상태를 다시 보낸다
    app.listen_any("pet-ready", |_| RESYNC.store(true, Ordering::Relaxed));
    // 펫 창에서 누르면 잡기, 떼면 놓기
    app.listen_any("pet-grab", |_| GRAB.store(true, Ordering::Relaxed));
    app.listen_any("pet-release", |_| RELEASE.store(true, Ordering::Relaxed));

    let app_handle = app.clone();
    thread::spawn(move || run_loop(app_handle, window));
    Ok(())
}

/// 펫 설정을 주기적으로 확인하고, 켜져 있으면 대상 모니터 작업 영역 바닥선 위에서 펫을 움직인다.
/// 대상 모니터: 마지막으로 놓은(또는 걸어가 도착한) 모니터, 없으면 주 모니터.
/// 펫 몸통에 커서가 올라가면 클릭 통과를 풀어 잡을 수 있게 하고, 전체 화면 앱 실행 중에는 숨긴다.
fn run_loop(app: AppHandle, window: WebviewWindow) {
    let mut pet: Option<Pet> = None; // None = 숨김 상태
    let mut last_view: Option<PetView> = None;
    let mut last_size: Option<PhysicalSize<u32>> = None;
    let mut last_tick = Instant::now();
    let mut fullscreen = false;
    let mut fullscreen_checked: Option<Instant> = None;
    // 잡은 채 흔드는지 판별 (민감도는 커서 흔들기 설정을 그대로 사용)
    let mut shaker = ShakeDetector::new(ShakeConfig::from_sensitivity(5));
    // 클릭을 받는 중인지 (false = 클릭 통과)
    let mut interactive = false;
    // 마지막으로 놓은 위치 (해당 모니터에 머물기 위함, 저장해 두고 재시작 후에도 사용)
    let mut home_point = settings::read_store::<Option<(f64, f64)>>(&app, HOME_STORE_KEY)
        .map(|(x, y)| PhysicalPosition::new(x, y));
    // 다른 모니터로 가는 중일 때의 목적지 (흔든 위치)
    let mut trip: Option<PhysicalPosition<f64>> = None;
    // 마지막으로 흔들기 알림을 받은 시각 (전력 질주 판단용)
    let mut last_shake_at: Option<Instant> = None;
    let mut tick = TICK;

    loop {
        thread::sleep(tick);
        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f64().min(MAX_DT);
        last_tick = now;
        // 펫이 꺼져 있을 때 들어온 흔들기·잡기·놓기 요청은 버린다 (주기 시작 시 항상 소비)
        let shake = SHAKE_AT.lock().unwrap().take();
        let grab = GRAB.swap(false, Ordering::Relaxed);
        let release = RELEASE.swap(false, Ordering::Relaxed);

        let settings = app.state::<SettingsState>().pet_settings();
        // 전체 화면 앱 실행 중이면 펫을 숨김 (펫이 켜져 있을 때만 1초마다 확인)
        if settings.pet_enabled && settings.pet_hide_fullscreen {
            if fullscreen_checked
                .is_none_or(|checked| now.duration_since(checked) >= FULLSCREEN_CHECK)
            {
                fullscreen = fullscreen::is_active();
                fullscreen_checked = Some(now);
            }
        } else {
            fullscreen = false;
            // 다시 켜면 바로 확인하도록 시각 초기화
            fullscreen_checked = None;
        }
        if !settings.pet_enabled || fullscreen {
            // 꺼져 있으면 느리게 확인 (전체 화면으로 숨긴 동안은 복귀 확인을 위해 기본 주기 유지)
            tick = if settings.pet_enabled { TICK } else { OFF_TICK };
            if pet.take().is_some() {
                let _ = window.hide();
                last_view = None;
            }
            // 잡기 상태·클릭 통과·이동 계획 초기화 (머물던 모니터는 유지)
            HELD.store(false, Ordering::Relaxed);
            trip = None;
            if interactive {
                let _ = window.set_ignore_cursor_events(true);
                interactive = false;
            }
            continue;
        }
        tick = TICK;

        let cursor = app.cursor_position().ok();
        // 펫을 둘 모니터 (놓아 둔 모니터, 못 찾으면 주 모니터)
        let monitor = home_point
            .and_then(|point| app.monitor_from_point(point.x, point.y).ok().flatten())
            .or_else(|| app.primary_monitor().ok().flatten());
        let Some(monitor) = monitor else {
            continue;
        };
        let (bounds, width, height) = monitor_bounds(&monitor, settings.pet_size);
        let scale = bounds.scale;
        let size = PhysicalSize::new(width as u32, height as u32);
        let resized = last_size != Some(size);
        if resized {
            let _ = window.set_size(size);
            last_size = Some(size);
        }

        let appeared = pet.is_none();
        let current = pet.get_or_insert_with(|| Pet::new(now, &bounds));

        // 잡기 요청: 어떤 상태든 잡힘으로 전환
        if grab && !matches!(current.action, Action::Held { .. }) {
            current.action = Action::Held { last_shake: None };
            HELD.store(true, Ordering::Relaxed);
            shaker.reset();
            trip = None;
        }

        let mut jumped = false;
        if let Action::Held { last_shake } = current.action {
            if let Some(cursor) = cursor {
                // 놓기: 놓기 이벤트가 왔거나 버튼이 떼어진 것이 확인되면 그 자리에서 낙하
                if release || mouse::is_button_down() == Some(false) {
                    current.action = Action::Fall { velocity: 0.0 };
                    HELD.store(false, Ordering::Relaxed);
                    home_point = Some(cursor);
                    save_home(&app, cursor);
                } else {
                    // 목덜미를 잡힌 듯 커서에 매달려 따라감 (화면 경계 제한 없음)
                    current.x = cursor.x;
                    current.y = cursor.y + height * (1.0 - HOLD_ANCHOR);
                    shaker.set_config(app.state::<SettingsState>().shake_params().0);
                    let shaking = shaker.push(now, cursor.x, cursor.y);
                    current.action = Action::Held {
                        last_shake: if shaking { Some(now) } else { last_shake },
                    };
                }
            }
        } else {
            // X는 모니터 범위 안으로, 바닥 위 상태면 Y는 바닥선으로 맞춤 (모니터·작업 영역이 바뀐 경우)
            let clamped_x = current.x.clamp(bounds.min_x, bounds.max_x);
            jumped = clamped_x != current.x;
            current.x = clamped_x;
            if !current.is_airborne() && current.y != bounds.floor_y {
                current.y = bounds.floor_y;
                jumped = true;
            }
        }

        let shake = shake.filter(|_| settings.pet_follow_shake && !current.is_airborne());
        if shake.is_some() {
            last_shake_at = Some(now);
        }
        // 달려오는 중 계속 흔들면 전력 질주 (흔들기를 멈추면 원래 달리기 속도)
        let dashing = last_shake_at.is_some_and(|at| now.duration_since(at) < DASH_WINDOW);
        let speed = (40.0 + 16.0 * settings.pet_speed as f64)
            * scale
            * if dashing { DASH_MULTIPLIER } else { 1.0 };
        let mut shake_x = shake.map(|point| point.x);
        if let Some(point) = shake {
            trip = None;
            // 다른 모니터에서 흔들면 그 모니터로 이동
            let target = app
                .monitor_from_point(point.x, point.y)
                .ok()
                .flatten()
                .filter(|target| target.position() != monitor.position());
            if let Some(target) = target {
                if overlaps_x(&target, &monitor) {
                    // 위아래 배치: 대상 모니터 위쪽에서 떨어짐 (다음 주기부터 대상 모니터 기준으로 계산)
                    drop_in(current, &target, point, settings.pet_size);
                    home_point = Some(point);
                    save_home(&app, point);
                    continue;
                }
                // 좌우 배치: 이 모니터의 그쪽 끝까지 달려간 뒤 옆 모니터로 넘어감
                let toward_right = target.position().x > monitor.position().x;
                shake_x = Some(if toward_right { bounds.max_x } else { bounds.min_x });
                trip = Some(point);
            }
        }
        // 잠들어 있을 때 커서가 가까이 오면 깨움
        let cursor_near = matches!(current.action, Action::Sleep)
            && cursor.is_some_and(|cursor| {
                (cursor.x - current.x).abs() < width * WAKE_DISTANCE_RATIO
                    && cursor.y > bounds.floor_y - height * 2.0
            });
        let moved = current.update(now, dt, speed, &bounds, shake_x, cursor_near);

        // 화면 끝에 도착하면(달리기 완료 → 환호) 옆 모니터 가장자리로 넘어가 계속 달림
        if let Some(point) = trip {
            if matches!(current.action, Action::Cheer { .. }) {
                trip = None;
                if let Some(target) = app.monitor_from_point(point.x, point.y).ok().flatten() {
                    enter_monitor(current, &target, point, settings.pet_size);
                    home_point = Some(point);
                    save_home(&app, point);
                    // 창 크기·위치는 다음 주기에 대상 모니터 기준으로 맞춤
                    continue;
                }
            }
        }

        // 정지 중에는 창 이동을 생략해 부하를 줄인다
        if moved || appeared || resized || jumped {
            let pos_x = (current.x - width / 2.0).round() as i32;
            let pos_y = (current.y - height).round() as i32;
            let _ = window.set_position(PhysicalPosition::new(pos_x, pos_y));
        }
        if appeared {
            let _ = window.show();
        }

        // 펫 몸통 위이거나 잡고 있을 때만 클릭을 받고, 그 외에는 클릭 통과 (바뀔 때만 OS 호출)
        let want_interactive =
            is_held() || cursor.is_some_and(|cursor| current.hit(cursor, width, height));
        if want_interactive != interactive {
            let _ = window.set_ignore_cursor_events(!want_interactive);
            interactive = want_interactive;
        }

        // 표시 상태는 바뀌었을 때(또는 창이 다시 준비됐을 때)만 보낸다
        let view = current.view(now, dashing);
        if last_view != Some(view) || RESYNC.swap(false, Ordering::Relaxed) {
            let _ = app.emit_to(PET_LABEL, "pet-state", view);
            last_view = Some(view);
        }
    }
}
