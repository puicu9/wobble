//! 포모도로 집중 & 휴식 타이머 스레드 및 상태 관리

use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::fullscreen;
use crate::license::EntitlementState;
use crate::pet::{self, PetMood};
use crate::settings::{self, SettingsState};

/// 프론트엔드와 공유하는 포모도로 타이머 스냅샷
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PomodoroSnapshot {
    /// 현재 단계 ("idle" | "focus" | "break")
    pub phase: String,
    /// 타이머 동작 중 여부
    pub running: bool,
    /// 남은 시간 (초)
    pub remaining_secs: u64,
    /// 현재 단계 전체 시간 (초)
    pub total_secs: u64,
    /// 누적 완료 집중 세션 수
    pub completed_sessions: u32,
}

impl Default for PomodoroSnapshot {
    fn default() -> Self {
        Self {
            phase: "idle".into(),
            running: false,
            remaining_secs: 25 * 60,
            total_secs: 25 * 60,
            completed_sessions: 0,
        }
    }
}

/// 포모도로 전역 상태 (Tauri managed state)
pub struct PomodoroState {
    inner: Mutex<PomodoroSnapshot>,
}

impl PomodoroState {
    pub fn new(work_min: u32) -> Self {
        let secs = u64::from(work_min.clamp(5, 90)) * 60;
        Self {
            inner: Mutex::new(PomodoroSnapshot {
                phase: "idle".into(),
                running: false,
                remaining_secs: secs,
                total_secs: secs,
                completed_sessions: 0,
            }),
        }
    }

    pub fn snapshot(&self) -> PomodoroSnapshot {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// 포모도로 백그라운드 1초 틱 스레드를 시작한다.
pub fn init(app: &AppHandle) {
    let app_handle = app.clone();
    thread::spawn(move || run_loop(app_handle));
}

/// 현재 포모도로 상태 조회
#[tauri::command]
pub fn get_pomodoro_state(state: State<'_, PomodoroState>) -> PomodoroSnapshot {
    state.snapshot()
}

/// 포모도로 시작 또는 일시정지 해제
#[tauri::command]
pub fn start_pomodoro(
    app: AppHandle,
    state: State<'_, PomodoroState>,
    settings: State<'_, SettingsState>,
) -> Result<PomodoroSnapshot, String> {
    let pet_cfg = settings.pet_settings();
    let work_secs = u64::from(pet_cfg.pomodoro_work_min.clamp(5, 90)) * 60;

    let (snapshot, mood) = {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.phase == "idle" {
            guard.phase = "focus".into();
            guard.total_secs = work_secs;
            guard.remaining_secs = work_secs;
        }
        guard.running = true;
        let mood = if guard.phase == "break" {
            PetMood::Stretch
        } else {
            PetMood::Focus
        };
        (guard.clone(), mood)
    };

    pet::apply_mood(mood);
    let _ = app.emit("pet-pomodoro", &snapshot);
    Ok(snapshot)
}

/// 포모도로 일시정지
#[tauri::command]
pub fn pause_pomodoro(
    app: AppHandle,
    state: State<'_, PomodoroState>,
) -> Result<PomodoroSnapshot, String> {
    let snapshot = {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.running = false;
        guard.clone()
    };

    pet::apply_mood(PetMood::Idle);
    let _ = app.emit("pet-pomodoro", &snapshot);
    Ok(snapshot)
}

/// 포모도로 초기화 (대기 상태로 복귀)
#[tauri::command]
pub fn reset_pomodoro(
    app: AppHandle,
    state: State<'_, PomodoroState>,
    settings: State<'_, SettingsState>,
) -> Result<PomodoroSnapshot, String> {
    let pet_cfg = settings.pet_settings();
    let work_secs = u64::from(pet_cfg.pomodoro_work_min.clamp(5, 90)) * 60;

    let snapshot = {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.phase = "idle".into();
        guard.running = false;
        guard.total_secs = work_secs;
        guard.remaining_secs = work_secs;
        guard.clone()
    };

    pet::apply_mood(PetMood::Idle);
    let _ = app.emit("pet-pomodoro", &snapshot);
    Ok(snapshot)
}

fn run_loop(app: AppHandle) {
    let mut wellness_elapsed_secs: u64 = 0;
    let mut last_interval_min: u32 = 0;
    let mut last_briefing_date = String::new();
    // v0.7 F51: 워크플로우 예약 트리거 하루 1회 발동 기록 (workflow_id → 날짜)
    let mut workflow_fired: std::collections::HashMap<String, String> = std::collections::HashMap::new();

    loop {
        thread::sleep(Duration::from_secs(1));
        let Some(pomo_state) = app.try_state::<PomodoroState>() else {
            continue;
        };
        let Some(settings_state) = app.try_state::<SettingsState>() else {
            continue;
        };

        let is_pro = app
            .try_state::<EntitlementState>()
            .map(|e| e.is_pro())
            .unwrap_or(false);
        let pet_cfg = settings_state.effective_pet_settings(is_pro);
        let work_secs = u64::from(pet_cfg.pomodoro_work_min.clamp(5, 90)) * 60;
        let break_secs = u64::from(pet_cfg.pomodoro_break_min.clamp(1, 30)) * 60;

        let outcome = {
            let mut guard = pomo_state.inner.lock().unwrap_or_else(|e| e.into_inner());
            tick_one_second(&mut guard, work_secs, break_secs)
        };

        match outcome {
            TickOutcome::Unchanged => {}
            TickOutcome::Ticked(snapshot) => {
                let _ = app.emit("pet-pomodoro", &snapshot);
            }
            TickOutcome::Completed {
                completed_phase,
                snapshot,
            } => {
                if completed_phase == "focus" {
                    settings::increment_pomodoro_sessions(&app);
                }
                pet::apply_mood(PetMood::Cheer);
                let _ = pet::show_bubble_window(&app);
                let _ = app.emit(
                    "pet-pomodoro-complete",
                    json!({
                        "completed_phase": completed_phase,
                        "next_phase": snapshot.phase,
                        "completed_sessions": snapshot.completed_sessions,
                    }),
                );
                let _ = app.emit("pet-pomodoro", &snapshot);
            }
        }

        // Pro 웰니스 리마인더 주기 체크 (기본 0=OFF, 전체 화면 중에는 방해하지 않고 건너뜀)
        let interval_min = pet_cfg.wellness_interval_min;
        if interval_min > 0 && is_pro {
            if interval_min != last_interval_min {
                wellness_elapsed_secs = 0;
                last_interval_min = interval_min;
            }
            wellness_elapsed_secs += 1;
            if wellness_elapsed_secs >= u64::from(interval_min) * 60 {
                wellness_elapsed_secs = 0;
                // 전체 화면·고스트 모드가 아니면 숨겨진 말풍선을 먼저 띄워 알림 누락을 막는다 (F40)
                if !fullscreen::is_active() && !pet::get_ghost_mode() {
                    pet::apply_mood(PetMood::Stretch);
                    let _ = pet::show_bubble_window(&app);
                    let _ = app.emit(
                        "pet-wellness-reminder",
                        json!({ "interval_min": interval_min }),
                    );
                }
            }
        } else {
            wellness_elapsed_secs = 0;
            last_interval_min = 0;
        }

        // v0.7 F51: 예약 트리거 워크플로우 (Pro, HH:MM 도달 시 하루 1회 `workflow-trigger` — 실행은 프론트 러너가 HIL·보류 알림 처리)
        if is_pro {
            let local_ts = crate::ai::format_local_timestamp();
            if let Some((date_part, time_part)) = local_ts.split_once(' ') {
                if time_part.len() >= 5 && !fullscreen::is_active() && !pet::get_ghost_mode() {
                    let due = due_scheduled_workflows(&settings_state.ai_settings(), &time_part[..5], date_part, &workflow_fired);
                    for id in due {
                        workflow_fired.insert(id.clone(), date_part.to_string());
                        crate::emit_workflow_trigger(&app, &id, "schedule");
                    }
                }
            }
        }

        // 자동 스케줄 AX 브리핑 알림 (지정된 HH:MM 도달 시 하루 1회 알림)
        let briefing_time = settings_state.ai_settings().daily_briefing_time;
        if is_pro && !briefing_time.is_empty() {
            let local_ts = crate::ai::format_local_timestamp();
            if let Some((date_part, time_part)) = local_ts.split_once(' ') {
                if time_part.len() >= 5
                    && &time_part[..5] == briefing_time.as_str()
                    && last_briefing_date != date_part
                    && !fullscreen::is_active()
                    && !pet::get_ghost_mode()
                {
                    last_briefing_date = date_part.to_string();
                    pet::apply_mood(PetMood::Cheer);
                    // 예약 브리핑 도달 시 숨겨진 말풍선 자동 표시 (F40)
                    let _ = pet::show_bubble_window(&app);
                    let _ = app.emit(
                        "pet-daily-briefing-reminder",
                        json!({ "time": &time_part[..5], "date": date_part }),
                    );
                }
            }
        }
    }
}

/// v0.7 F51: 지금(`hhmm`) 발동해야 할 예약 워크플로우 ID 목록 (오늘 이미 발동한 것 제외)
/// `schedule_time`이 비어 있으면 `daily_briefing_time`을 공유한다.
pub(crate) fn due_scheduled_workflows(
    ai: &crate::settings::AiSettings,
    hhmm: &str,
    date: &str,
    fired: &std::collections::HashMap<String, String>,
) -> Vec<String> {
    ai.ax_workflows
        .iter()
        .filter(|w| w.schedule_enabled)
        .filter(|w| {
            let t = w
                .schedule_time
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .unwrap_or(ai.daily_briefing_time.as_str());
            !t.is_empty() && t == hhmm
        })
        .filter(|w| fired.get(&w.id).map(|d| d != date).unwrap_or(true))
        .map(|w| w.id.clone())
        .collect()
}

enum TickOutcome {
    Unchanged,
    Ticked(PomodoroSnapshot),
    Completed {
        completed_phase: String,
        snapshot: PomodoroSnapshot,
    },
}

fn tick_one_second(
    guard: &mut PomodoroSnapshot,
    work_secs: u64,
    break_secs: u64,
) -> TickOutcome {
    if !guard.running {
        return TickOutcome::Unchanged;
    }

    if guard.remaining_secs > 1 {
        guard.remaining_secs -= 1;
        return TickOutcome::Ticked(guard.clone());
    }

    let completed_phase = guard.phase.clone();
    if completed_phase == "focus" {
        guard.completed_sessions += 1;
        guard.phase = "break".into();
        guard.total_secs = break_secs;
        guard.remaining_secs = break_secs;
        guard.running = true;
    } else {
        guard.phase = "idle".into();
        guard.total_secs = work_secs;
        guard.remaining_secs = work_secs;
        guard.running = false;
    }

    TickOutcome::Completed {
        completed_phase,
        snapshot: guard.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_transitions_focus_to_break_and_break_to_idle() {
        let mut snap = PomodoroSnapshot {
            phase: "focus".into(),
            running: true,
            remaining_secs: 2,
            total_secs: 2,
            completed_sessions: 0,
        };

        // 2 -> 1
        assert!(matches!(
            tick_one_second(&mut snap, 1500, 300),
            TickOutcome::Ticked(_)
        ));
        assert_eq!(snap.remaining_secs, 1);

        // 1 -> focus 완료 → break 시작
        match tick_one_second(&mut snap, 1500, 300) {
            TickOutcome::Completed {
                completed_phase,
                snapshot,
            } => {
                assert_eq!(completed_phase, "focus");
                assert_eq!(snapshot.phase, "break");
                assert_eq!(snapshot.remaining_secs, 300);
                assert_eq!(snapshot.completed_sessions, 1);
                assert!(snapshot.running);
            }
            _ => panic!("expected focus completion"),
        }

        // break 마지막 1초 → idle 복귀
        snap.remaining_secs = 1;
        match tick_one_second(&mut snap, 1500, 300) {
            TickOutcome::Completed {
                completed_phase,
                snapshot,
            } => {
                assert_eq!(completed_phase, "break");
                assert_eq!(snapshot.phase, "idle");
                assert_eq!(snapshot.remaining_secs, 1500);
                assert!(!snapshot.running);
            }
            _ => panic!("expected break completion"),
        }
    }

    #[test]
    fn scheduled_workflows_fire_once_per_day_f51() {
        use crate::settings::{AiSettings, AxWorkflow};
        let mut ai = AiSettings::default();
        ai.daily_briefing_time = "09:00".into();
        ai.ax_workflows = vec![
            AxWorkflow { id: "a".into(), schedule_enabled: true, schedule_time: Some("08:30".into()), ..Default::default() },
            AxWorkflow { id: "b".into(), schedule_enabled: true, schedule_time: None, ..Default::default() },
            AxWorkflow { id: "c".into(), schedule_enabled: false, schedule_time: Some("08:30".into()), ..Default::default() },
        ];
        let mut fired = std::collections::HashMap::new();
        assert_eq!(due_scheduled_workflows(&ai, "08:30", "2026-12-18", &fired), vec!["a".to_string()]);
        assert_eq!(due_scheduled_workflows(&ai, "09:00", "2026-12-18", &fired), vec!["b".to_string()]);
        fired.insert("a".to_string(), "2026-12-18".to_string());
        assert!(due_scheduled_workflows(&ai, "08:30", "2026-12-18", &fired).is_empty());
        assert_eq!(due_scheduled_workflows(&ai, "08:30", "2026-12-19", &fired), vec!["a".to_string()]);
    }
}
