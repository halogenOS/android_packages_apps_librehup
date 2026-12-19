// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::{Duration, Instant};

const HEALTHY_UPTIME: Duration = Duration::from_secs(1);

const INITIAL_RETRY_DELAY: Duration = Duration::from_millis(250);

const MAX_RETRY_DELAY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct EncoderGeneration(u64);

impl EncoderGeneration {
    pub(crate) const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

enum RecoveryState {
    Running {
        started_at: Instant,
        produced_frame: bool,
    },
    WaitingToRetry {
        retry_at: Instant,
    },
    Starting,
}

pub(crate) struct EncoderRecovery {
    state: RecoveryState,
    consecutive_failures: u32,
}

impl EncoderRecovery {
    pub(crate) const fn new(now: Instant) -> Self {
        Self {
            state: RecoveryState::Running {
                started_at: now,
                produced_frame: false,
            },
            consecutive_failures: 0,
        }
    }

    pub(crate) const fn on_frame_encoded(&mut self) {
        if let RecoveryState::Running { produced_frame, .. } = &mut self.state {
            *produced_frame = true;
        }
    }

    pub(crate) const fn on_started(&mut self, now: Instant) {
        self.state = RecoveryState::Running {
            started_at: now,
            produced_frame: false,
        };
    }

    pub(crate) fn on_reclaimed(&mut self, now: Instant) -> Duration {
        let healthy = matches!(
            self.state,
            RecoveryState::Running {
                started_at,
                produced_frame: true,
            } if now.saturating_duration_since(started_at) >= HEALTHY_UPTIME
        );
        if healthy {
            self.consecutive_failures = 0;
            self.state = RecoveryState::WaitingToRetry { retry_at: now };
            Duration::ZERO
        } else {
            self.schedule_backoff(now)
        }
    }

    pub(crate) fn on_start_failed(&mut self, now: Instant) -> Duration {
        self.schedule_backoff(now)
    }

    pub(crate) fn until_retry(&self, now: Instant) -> Option<Duration> {
        match self.state {
            RecoveryState::WaitingToRetry { retry_at } => {
                Some(retry_at.saturating_duration_since(now))
            }
            RecoveryState::Running { .. } | RecoveryState::Starting => None,
        }
    }

    pub(crate) fn take_due(&mut self, now: Instant) -> bool {
        if let RecoveryState::WaitingToRetry { retry_at } = self.state
            && now >= retry_at
        {
            self.state = RecoveryState::Starting;
            return true;
        }
        false
    }

    fn schedule_backoff(&mut self, now: Instant) -> Duration {
        let delay = backoff_delay(self.consecutive_failures);
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        self.state = RecoveryState::WaitingToRetry {
            retry_at: now.checked_add(delay).unwrap_or(now),
        };
        delay
    }
}

fn backoff_delay(failures: u32) -> Duration {
    let factor = 1u32.checked_shl(failures).unwrap_or(u32::MAX);
    INITIAL_RETRY_DELAY
        .saturating_mul(factor)
        .min(MAX_RETRY_DELAY)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{
        EncoderGeneration, EncoderRecovery, HEALTHY_UPTIME, INITIAL_RETRY_DELAY, MAX_RETRY_DELAY,
    };

    fn expected_backoff(step: u32) -> Duration {
        let factor = 1u32.checked_shl(step).unwrap_or(u32::MAX);
        INITIAL_RETRY_DELAY
            .saturating_mul(factor)
            .min(MAX_RETRY_DELAY)
    }

    #[test]
    fn encoder_generation_advances_monotonically() {
        let initial = EncoderGeneration::default();
        let next = initial.next();
        assert_ne!(initial, next);
        assert_ne!(next, next.next());
    }

    #[test]
    fn healthy_encoder_reclaim_retries_immediately() {
        let start = Instant::now();
        let mut recovery = EncoderRecovery::new(start);
        assert_eq!(recovery.until_retry(start), None);
        assert!(!recovery.take_due(start));

        recovery.on_frame_encoded();
        let reclaimed_at = start + HEALTHY_UPTIME;
        assert_eq!(recovery.on_reclaimed(reclaimed_at), Duration::ZERO);
        assert_eq!(recovery.until_retry(reclaimed_at), Some(Duration::ZERO));
        assert!(recovery.take_due(reclaimed_at));
        assert!(!recovery.take_due(reclaimed_at));
        assert_eq!(recovery.until_retry(reclaimed_at), None);

        recovery.on_started(reclaimed_at);
        assert_eq!(recovery.until_retry(reclaimed_at), None);
        assert!(!recovery.take_due(reclaimed_at + HEALTHY_UPTIME * 10));
    }

    #[test]
    fn rapid_reclaim_before_healthy_uptime_uses_bounded_exponential_backoff() {
        let mut now = Instant::now();
        let mut recovery = EncoderRecovery::new(now);
        recovery.on_frame_encoded();

        for step in 0..5 {
            let expected = expected_backoff(step);
            now += HEALTHY_UPTIME.saturating_sub(Duration::from_millis(1));
            assert_eq!(recovery.on_reclaimed(now), expected);
            assert_eq!(recovery.until_retry(now), Some(expected));
            assert!(!recovery.take_due(now + expected.saturating_sub(Duration::from_millis(1))));

            now += expected;
            assert_eq!(recovery.until_retry(now), Some(Duration::ZERO));
            assert!(recovery.take_due(now));
            assert!(!recovery.take_due(now));

            recovery.on_started(now);
            recovery.on_frame_encoded();
        }
        assert_eq!(expected_backoff(4), MAX_RETRY_DELAY);
    }

    #[test]
    fn reclaim_without_encoded_frame_backs_off_even_after_healthy_uptime() {
        let start = Instant::now();
        let mut recovery = EncoderRecovery::new(start);
        let reclaimed_at = start + HEALTHY_UPTIME * 5;

        assert_eq!(recovery.on_reclaimed(reclaimed_at), INITIAL_RETRY_DELAY);
        assert_eq!(
            recovery.until_retry(reclaimed_at),
            Some(INITIAL_RETRY_DELAY)
        );
        assert!(
            !recovery.take_due(
                reclaimed_at + INITIAL_RETRY_DELAY.saturating_sub(Duration::from_millis(1))
            )
        );
        assert!(recovery.take_due(reclaimed_at + INITIAL_RETRY_DELAY));
    }

    #[test]
    fn failed_recovery_starts_back_off_exponentially_up_to_cap() {
        let start = Instant::now();
        let mut recovery = EncoderRecovery::new(start);
        recovery.on_frame_encoded();

        let mut now = start + HEALTHY_UPTIME * 2;
        assert_eq!(recovery.on_reclaimed(now), Duration::ZERO);
        assert!(recovery.take_due(now));

        for step in 0..5 {
            let expected = expected_backoff(step);
            assert_eq!(recovery.on_start_failed(now), expected);
            assert_eq!(recovery.until_retry(now), Some(expected));
            assert!(!recovery.take_due(now + expected.saturating_sub(Duration::from_millis(1))));

            now += expected;
            assert!(recovery.take_due(now));
            assert!(!recovery.take_due(now));
        }
        assert_eq!(expected_backoff(4), MAX_RETRY_DELAY);
    }

    #[test]
    fn becoming_healthy_resets_backoff_for_later_reclaims() {
        let mut now = Instant::now();
        let mut recovery = EncoderRecovery::new(now);

        for step in 0..4 {
            let expected = expected_backoff(step);
            assert_eq!(recovery.on_reclaimed(now), expected);
            now += expected;
            assert!(recovery.take_due(now));
            recovery.on_started(now);
        }

        recovery.on_frame_encoded();
        now += HEALTHY_UPTIME;
        assert_eq!(recovery.on_reclaimed(now), Duration::ZERO);
        assert!(recovery.take_due(now));
        assert_eq!(recovery.on_start_failed(now), INITIAL_RETRY_DELAY);
    }
}
