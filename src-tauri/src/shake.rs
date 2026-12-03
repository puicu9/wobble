use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// 흔들기 판별 설정값 (Phase 3에서 설정 화면의 슬라이더와 연동 예정)
#[derive(Clone, Copy)]
pub struct ShakeConfig {
    /// 판별 구간 (최근 이 시간 동안의 좌표만 사용)
    pub window: Duration,
    /// 흔들기로 인정할 최소 방향 반전 횟수
    pub min_reversals: usize,
    /// 구간 내 최소 누적 이동 거리 (물리 px)
    pub min_distance: f64,
    /// 반전으로 인정할 최소 반대 방향 이동량 (손떨림 제거용, 물리 px)
    pub min_segment: f64,
}

impl ShakeConfig {
    /// 민감도(1~10)로 판별 기준을 만든다. 민감할수록 적게 흔들어도 감지된다.
    /// (5 = 반전 4회 / 800px, 10 = 반전 2회 / 300px, 1 = 반전 6회 / 1200px)
    pub fn from_sensitivity(sensitivity: u32) -> Self {
        let level = sensitivity.clamp(1, 10);
        Self {
            window: Duration::from_millis(500),
            min_reversals: (7 - (level as usize + 1) / 2).max(2),
            min_distance: 1300.0 - 100.0 * level as f64,
            min_segment: 40.0,
        }
    }
}

/// 슬라이딩 윈도우 기반 흔들기 감지기.
/// X축 방향이 반전된 횟수와 누적 이동 거리가 모두 임계값을 넘으면 흔들기로 판정한다.
pub struct ShakeDetector {
    config: ShakeConfig,
    samples: VecDeque<(Instant, f64, f64)>,
}

impl ShakeDetector {
    pub fn new(config: ShakeConfig) -> Self {
        Self {
            config,
            samples: VecDeque::new(),
        }
    }

    /// 새 좌표를 추가하고 현재 흔들기 중인지 반환한다.
    pub fn push(&mut self, now: Instant, x: f64, y: f64) -> bool {
        self.samples.push_back((now, x, y));
        // 판별 구간을 벗어난 오래된 좌표 제거
        while let Some(&(t, _, _)) = self.samples.front() {
            if now.duration_since(t) > self.config.window {
                self.samples.pop_front();
            } else {
                break;
            }
        }
        if self.samples.len() < 3 {
            return false;
        }

        let mut total_distance = 0.0;
        let mut reversals = 0;
        let mut direction = 0.0_f64; // 현재 진행 방향 (-1, 0, 1)
        let mut extreme = self.samples[0].1; // 현재 방향의 최극단 X 좌표
        let mut prev = (self.samples[0].1, self.samples[0].2);

        for &(_, x, y) in self.samples.iter().skip(1) {
            total_distance += ((x - prev.0).powi(2) + (y - prev.1).powi(2)).sqrt();
            prev = (x, y);

            let delta = x - extreme;
            if direction == 0.0 {
                if delta.abs() >= self.config.min_segment {
                    direction = delta.signum();
                    extreme = x;
                }
            } else if delta * direction > 0.0 {
                // 같은 방향으로 계속 이동 중이면 최극단 갱신
                extreme = x;
            } else if delta.abs() >= self.config.min_segment {
                // 최극단에서 반대로 충분히 이동하면 반전으로 인정
                reversals += 1;
                direction = -direction;
                extreme = x;
            }
        }

        reversals >= self.config.min_reversals && total_distance >= self.config.min_distance
    }

    /// 판별 기준 변경 (설정 변경 시 호출)
    pub fn set_config(&mut self, config: ShakeConfig) {
        self.config = config;
    }

    /// 누적 좌표 초기화
    pub fn reset(&mut self) {
        self.samples.clear();
    }
}
