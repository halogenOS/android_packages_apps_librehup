// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::{Duration, Instant};

const HEALTHY_WINDOW: Duration = Duration::from_secs(60);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const MAX_BACKOFF_SHIFT: u32 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecoveryDecision {
    RestartNow,
    RetryAfter(Duration),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RecoveryLimiter {
    consecutive_restarts: u32,
    last_restart: Option<Instant>,
}

impl RecoveryLimiter {
    #[must_use]
    pub fn in_recovery_window(&mut self, now: Instant) -> bool {
        let Some(last) = self.last_restart else {
            return false;
        };
        if now.saturating_duration_since(last) >= HEALTHY_WINDOW {
            self.consecutive_restarts = 0;
            self.last_restart = None;
            return false;
        }
        true
    }

    #[must_use]
    pub fn plan_restart(&mut self, now: Instant) -> RecoveryDecision {
        if let Some(last) = self.last_restart {
            let elapsed = now.saturating_duration_since(last);
            if elapsed >= HEALTHY_WINDOW {
                self.consecutive_restarts = 0;
            } else if let Some(remaining) = self.required_wait().checked_sub(elapsed)
                && !remaining.is_zero()
            {
                return RecoveryDecision::RetryAfter(remaining);
            }
        }
        self.consecutive_restarts = self.consecutive_restarts.saturating_add(1);
        self.last_restart = Some(now);
        RecoveryDecision::RestartNow
    }

    #[must_use]
    pub fn delay_after_start_failure(&mut self, now: Instant) -> Duration {
        if self.consecutive_restarts == 0 {
            self.consecutive_restarts = 1;
            self.last_restart = Some(now);
        }
        self.required_wait()
    }

    const fn required_wait(&self) -> Duration {
        let shift = self.consecutive_restarts.saturating_sub(1);
        if shift > MAX_BACKOFF_SHIFT {
            MAX_BACKOFF
        } else {
            Duration::from_secs(1_u64 << shift)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{HEALTHY_WINDOW, MAX_BACKOFF, RecoveryDecision, RecoveryLimiter};

    #[test]
    fn rapid_crashes_escalate_to_max_backoff_without_resetting_and_healthy_window_resets() {
        let mut limiter = RecoveryLimiter::default();
        let mut now = Instant::now();

        assert_eq!(limiter.plan_restart(now), RecoveryDecision::RestartNow);
        assert_eq!(
            limiter.plan_restart(now + Duration::from_millis(500)),
            RecoveryDecision::RetryAfter(Duration::from_millis(500))
        );

        for expected_wait in [1, 2, 4, 8, 16, 30, 30] {
            let wait = Duration::from_secs(expected_wait);
            let early = wait.saturating_sub(Duration::from_millis(100));
            assert_eq!(
                limiter.plan_restart(now + early),
                RecoveryDecision::RetryAfter(Duration::from_millis(100))
            );
            now += wait;
            assert_eq!(limiter.plan_restart(now), RecoveryDecision::RestartNow);
        }
        assert_eq!(limiter.required_wait(), MAX_BACKOFF);

        assert_eq!(
            limiter.plan_restart(now + MAX_BACKOFF.saturating_sub(Duration::from_secs(1))),
            RecoveryDecision::RetryAfter(Duration::from_secs(1))
        );

        let after_healthy = now + HEALTHY_WINDOW;
        assert_eq!(
            limiter.plan_restart(after_healthy),
            RecoveryDecision::RestartNow
        );
        assert_eq!(limiter.consecutive_restarts, 1);
        assert_eq!(
            limiter.plan_restart(after_healthy + Duration::from_millis(500)),
            RecoveryDecision::RetryAfter(Duration::from_millis(500))
        );
    }

    #[test]
    fn start_failure_schedules_backoff_starting_at_one_second() {
        let mut limiter = RecoveryLimiter::default();
        let t0 = Instant::now();

        assert_eq!(
            limiter.delay_after_start_failure(t0),
            Duration::from_secs(1)
        );
        assert_eq!(
            limiter.plan_restart(t0 + Duration::from_secs(1)),
            RecoveryDecision::RestartNow
        );
        assert_eq!(
            limiter.delay_after_start_failure(t0 + Duration::from_secs(1)),
            Duration::from_secs(2)
        );
    }

    #[test]
    fn recovery_window_stays_active_across_recreations_until_healthy_window_elapses() {
        let mut limiter = RecoveryLimiter::default();
        let t0 = Instant::now();

        assert!(!limiter.in_recovery_window(t0));
        assert_eq!(limiter.plan_restart(t0), RecoveryDecision::RestartNow);
        assert!(limiter.in_recovery_window(t0 + Duration::from_secs(10)));
        assert_eq!(limiter.consecutive_restarts, 1);

        assert!(!limiter.in_recovery_window(t0 + HEALTHY_WINDOW));
        assert_eq!(limiter.consecutive_restarts, 0);
        assert_eq!(limiter.last_restart, None);
    }
}
