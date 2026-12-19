// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::{Duration, Instant};

use lavashell_core::frame::{FrameDemand as HostFrameDemand, FrameDueTimes, FrameIntervalIsZero};
use lavashell_core::prelude::State;
use librehup_vehicle_video::{FrameDemand as RunFrameDemand, FrameSchedule, RunLoop};

const CLOCK_RETRY: Duration = Duration::from_secs(60);

const MIN_CLOCK_WAIT: Duration = Duration::from_secs(1);

pub(crate) fn encoder_frame_due_times(
    schedule: &FrameSchedule,
    first_frame: Duration,
) -> Result<FrameDueTimes, FrameIntervalIsZero> {
    FrameDueTimes::new(schedule.interval(), first_frame)
}

pub(crate) const fn run_loop_frame_demand(demand: HostFrameDemand) -> RunFrameDemand {
    match demand {
        HostFrameDemand::Wanted => RunFrameDemand::Wanted,
        HostFrameDemand::Idle => RunFrameDemand::Idle,
    }
}

pub(crate) fn apply_frame_demand(
    rules: &mut RunLoop,
    demand: HostFrameDemand,
    on_idle_latch: impl FnOnce(),
) {
    let demand = run_loop_frame_demand(demand);
    rules.set_frame_demand(demand);
    if demand == RunFrameDemand::Idle {
        on_idle_latch();
    }
}

pub(crate) fn handle_window_frame_ready<T>(
    rules: &RunLoop,
    target: &mut T,
    wake: impl FnOnce(&mut T),
    latch: impl FnOnce(&mut T),
) {
    wake(target);
    if rules.frame_demand() == RunFrameDemand::Idle {
        latch(target);
    }
}

#[derive(Clone)]
pub(crate) struct RedrawTrigger(State<()>);

impl RedrawTrigger {
    pub(crate) fn new() -> Self {
        Self(State::new(()))
    }

    pub(crate) fn track(&self) {
        self.0.track();
    }

    pub(crate) fn request(&self) {
        self.0.set(());
    }
}

pub(crate) struct TimerTick<T, E> {
    pub(crate) passed: Duration,
    pub(crate) clock_update: Option<Result<T, E>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WakeReport {
    Unchanged,
    Update(Option<Instant>),
}

pub(crate) struct ScreenTimerSchedule {
    last_advance: Instant,
    until_next_minute: Duration,
    reported_deadline: Option<Instant>,
}

impl ScreenTimerSchedule {
    pub(crate) fn new(now: Instant, until_next_minute: Duration) -> Self {
        Self {
            last_advance: now,
            until_next_minute: non_zero_clock_wait(until_next_minute),
            reported_deadline: None,
        }
    }

    pub(crate) fn advance<T, E>(
        &mut self,
        now: Instant,
        read_clock: impl FnOnce() -> Result<(T, Duration), E>,
    ) -> TimerTick<T, E> {
        let passed = now.saturating_duration_since(self.last_advance);
        self.last_advance = now;
        self.until_next_minute = self.until_next_minute.saturating_sub(passed);
        let clock_update = if self.until_next_minute.is_zero() {
            match read_clock() {
                Ok((time, until_next_minute)) => {
                    self.until_next_minute = non_zero_clock_wait(until_next_minute);
                    Some(Ok(time))
                }
                Err(error) => {
                    self.until_next_minute = CLOCK_RETRY;
                    Some(Err(error))
                }
            }
        } else {
            None
        };
        TimerTick {
            passed,
            clock_update,
        }
    }

    pub(crate) fn next_report(
        &mut self,
        screen_next_advance: Option<Duration>,
        force_report: bool,
    ) -> WakeReport {
        let delay = match screen_next_advance {
            Some(screen_delay) => self.until_next_minute.min(screen_delay),
            None => self.until_next_minute,
        };
        let deadline = self.last_advance.checked_add(delay);
        if force_report || self.reported_deadline != deadline {
            self.reported_deadline = deadline;
            WakeReport::Update(deadline)
        } else {
            WakeReport::Unchanged
        }
    }
}

#[derive(Default)]
pub(crate) struct WakeSchedule {
    wake_at: Option<Instant>,
}

impl WakeSchedule {
    pub(crate) const fn set(&mut self, wake_at: Option<Instant>) {
        self.wake_at = wake_at;
    }

    pub(crate) fn wait_cap(&self, now: Instant, heartbeat: Duration) -> Duration {
        match self.wake_at {
            Some(at) => heartbeat.min(at.saturating_duration_since(now)),
            None => heartbeat,
        }
    }

    pub(crate) fn take_due(&mut self, now: Instant) -> bool {
        if self.wake_at.is_some_and(|at| now >= at) {
            self.wake_at = None;
            true
        } else {
            false
        }
    }
}

fn non_zero_clock_wait(wait: Duration) -> Duration {
    if wait.is_zero() { MIN_CLOCK_WAIT } else { wait }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::convert::Infallible;
    use std::num::NonZeroU32;
    use std::rc::Rc;
    use std::thread;
    use std::time::{Duration, Instant};

    use lavashell_core::frame::{
        FrameClock, FrameDemand as HostFrameDemand, FrameIntervalIsZero, FrameTimer,
    };
    use lavashell_core::geometry::{Size, Viewport};
    use lavashell_core::platform::PlatformFacts;
    use lavashell_core::scene::tree::Change;
    use lavashell_core::scene::{ChangeSink, SinkId, TextStyle};
    use lavashell_core::units::{Density, Dp};
    use lavashell_core::view::{TextMeasurer, View, frame_into};
    use librehup_aap_media::Writability;
    use librehup_vehicle_video::{
        FrameDemand as RunFrameDemand, FrameSchedule, Next, RunLoop, TimelineExhausted,
    };

    use super::{
        CLOCK_RETRY, MIN_CLOCK_WAIT, RedrawTrigger, ScreenTimerSchedule, WakeReport, WakeSchedule,
        apply_frame_demand, encoder_frame_due_times, handle_window_frame_ready,
        run_loop_frame_demand,
    };
    use crate::inbox::Inbox;

    const THIRTY: NonZeroU32 = NonZeroU32::MIN.saturating_add(29);
    const SIXTY: NonZeroU32 = NonZeroU32::MIN.saturating_add(59);

    #[derive(Debug)]
    enum TimingTestError {
        Timeline(TimelineExhausted),
        Interval(FrameIntervalIsZero),
    }

    impl From<TimelineExhausted> for TimingTestError {
        fn from(error: TimelineExhausted) -> Self {
            Self::Timeline(error)
        }
    }

    impl From<FrameIntervalIsZero> for TimingTestError {
        fn from(error: FrameIntervalIsZero) -> Self {
            Self::Interval(error)
        }
    }

    struct EmptyText;

    impl TextMeasurer for EmptyText {
        fn measure(&mut self, _text: &str, _style: &TextStyle<Dp>, _width: Dp) -> Size {
            Size::ZERO
        }
    }

    #[derive(Default)]
    struct NullSink {
        id: SinkId,
    }

    impl ChangeSink for NullSink {
        type Error = Infallible;

        fn id(&self) -> SinkId {
            self.id.clone()
        }

        fn change(&mut self, _change: Change) -> Result<(), Infallible> {
            Ok(())
        }

        fn end_frame(&mut self) -> Result<(), Infallible> {
            Ok(())
        }

        fn restart(&mut self) -> Result<(), Infallible> {
            Ok(())
        }
    }

    #[test]
    fn encoder_due_times_align_with_frame_schedule_slots_across_cadences()
    -> Result<(), TimingTestError> {
        for fps in [THIRTY, SIXTY] {
            let mut schedule = FrameSchedule::new(fps, Duration::from_millis(125))?;
            let first = schedule.begin_frame(Duration::from_millis(125))?;
            let due_times = encoder_frame_due_times(&schedule, first)?;

            let mut clock = FrameClock::default();
            clock.set_timer(FrameTimer::App(due_times));

            assert!(clock.is_due(first));
            let first_sampled = clock.sample(first);
            assert_eq!(first_sampled.presentation, first);
            assert_eq!(first_sampled.refresh, Some(schedule.interval()));

            let next_due = schedule.next_timestamp()?;
            assert!(!clock.is_due(next_due.saturating_sub(Duration::from_nanos(1))));

            let second = schedule.begin_frame(next_due)?;
            assert!(clock.is_due(second));
            assert_eq!(clock.sample(second).presentation, second);

            let after_idle = schedule.begin_frame(second + Duration::from_secs(3))?;
            assert!(clock.is_due(after_idle));
            let resumed = clock.sample(after_idle);
            assert_eq!(resumed.presentation, after_idle);
            assert_eq!(resumed.refresh, Some(schedule.interval()));
        }
        Ok(())
    }

    #[test]
    fn frame_demand_callback_routes_non_blockingly_to_run_loop() -> Result<(), TimelineExhausted> {
        let mut schedule = FrameSchedule::new(SIXTY, Duration::ZERO)?;
        let first = schedule.begin_frame(Duration::ZERO)?;
        assert_eq!(
            encoder_frame_due_times(&schedule, first).err(),
            Option::<FrameIntervalIsZero>::None
        );

        let (inbox, received) = Inbox::new();
        let on_frame_demand = inbox.poster(|demand| demand);
        let producer = thread::spawn(move || {
            on_frame_demand(HostFrameDemand::Idle);
            on_frame_demand(HostFrameDemand::Wanted);
        });
        assert!(producer.join().is_ok());

        let mut rules = RunLoop::new(schedule, Writability::Writable, Duration::from_secs(5));
        let due = first + Duration::from_nanos(16_666_666);

        let first_demand = received.try_recv().map(run_loop_frame_demand);
        assert_eq!(first_demand, Ok(RunFrameDemand::Idle));
        if let Ok(demand) = first_demand {
            rules.set_frame_demand(demand);
        }
        assert_eq!(rules.next(due)?, Next::WaitForMessage);

        let second_demand = received.try_recv().map(run_loop_frame_demand);
        assert_eq!(second_demand, Ok(RunFrameDemand::Wanted));
        if let Ok(demand) = second_demand {
            rules.set_frame_demand(demand);
        }
        assert_eq!(rules.next(due)?, Next::DrawNow);
        Ok(())
    }

    #[test]
    fn window_frame_ready_before_idle_demand_is_latched_on_idle_transition()
    -> Result<(), TimelineExhausted> {
        let schedule = FrameSchedule::new(SIXTY, Duration::ZERO)?;
        let mut rules = RunLoop::new(schedule, Writability::Writable, Duration::from_secs(5));
        let mut counts = (0usize, 0usize);

        handle_window_frame_ready(
            &rules,
            &mut counts,
            |(woken, _)| *woken = woken.saturating_add(1),
            |(_, latched)| *latched = latched.saturating_add(1),
        );
        assert_eq!(counts, (1, 0));

        apply_frame_demand(&mut rules, HostFrameDemand::Idle, || {
            counts.1 = counts.1.saturating_add(1);
        });
        assert_eq!(rules.frame_demand(), RunFrameDemand::Idle);
        assert_eq!(counts, (1, 1));

        handle_window_frame_ready(
            &rules,
            &mut counts,
            |(woken, _)| *woken = woken.saturating_add(1),
            |(_, latched)| *latched = latched.saturating_add(1),
        );
        assert_eq!(counts, (2, 2));

        apply_frame_demand(&mut rules, HostFrameDemand::Wanted, || {
            counts.1 = counts.1.saturating_add(1);
        });
        assert_eq!(rules.frame_demand(), RunFrameDemand::Wanted);
        assert_eq!(counts, (2, 2));
        Ok(())
    }

    #[test]
    fn idle_timer_schedule_wakes_for_unlock_hold_and_clock_minute_boundary() {
        let start = Instant::now();
        let mut timers = ScreenTimerSchedule::new(start, Duration::from_secs(23));
        let mut wake = WakeSchedule::default();

        let initial = timers.next_report(None, true);
        assert_eq!(
            initial,
            WakeReport::Update(Some(start + Duration::from_secs(23)))
        );
        if let WakeReport::Update(deadline) = initial {
            wake.set(deadline);
        }
        assert_eq!(
            wake.wait_cap(start, Duration::from_secs(5)),
            Duration::from_secs(5)
        );
        assert!(!wake.take_due(start + Duration::from_secs(10)));

        let hold_start = start + Duration::from_secs(10);
        let tick = timers.advance(hold_start, || {
            Ok::<(u8, Duration), Infallible>((0, Duration::ZERO))
        });
        assert_eq!(tick.passed, Duration::from_secs(10));
        assert!(tick.clock_update.is_none());
        let hold_deadline = timers.next_report(Some(Duration::from_millis(220)), false);
        assert_eq!(
            hold_deadline,
            WakeReport::Update(Some(hold_start + Duration::from_millis(220)))
        );
        if let WakeReport::Update(deadline) = hold_deadline {
            wake.set(deadline);
        }
        assert_eq!(
            wake.wait_cap(hold_start, Duration::from_secs(5)),
            Duration::from_millis(220)
        );

        let hold_done = hold_start + Duration::from_millis(220);
        assert!(wake.take_due(hold_done));
        assert!(!wake.take_due(hold_done));

        let tick = timers.advance(hold_done, || {
            Ok::<(u8, Duration), Infallible>((0, Duration::ZERO))
        });
        assert_eq!(tick.passed, Duration::from_millis(220));
        assert!(tick.clock_update.is_none());
        let next_minute = timers.next_report(None, true);
        assert_eq!(
            next_minute,
            WakeReport::Update(Some(start + Duration::from_secs(23)))
        );
        if let WakeReport::Update(deadline) = next_minute {
            wake.set(deadline);
        }

        let minute_tick = start + Duration::from_secs(23);
        assert!(wake.take_due(minute_tick));
        let tick = timers.advance(minute_tick, || {
            Ok::<(u8, Duration), Infallible>((42, Duration::from_secs(60)))
        });
        assert_eq!(tick.clock_update, Some(Ok(42)));
        assert_eq!(
            timers.next_report(None, true),
            WakeReport::Update(Some(minute_tick + Duration::from_secs(60)))
        );
    }

    #[test]
    fn clock_zero_wait_and_read_error_use_safe_retry_delays() {
        let start = Instant::now();
        let mut timers = ScreenTimerSchedule::new(start, Duration::ZERO);
        assert_eq!(
            timers.next_report(None, true),
            WakeReport::Update(Some(start + MIN_CLOCK_WAIT))
        );

        let failed_at = start + MIN_CLOCK_WAIT;
        let tick = timers.advance(failed_at, || Err::<(u8, Duration), u8>(7));
        assert_eq!(tick.clock_update, Some(Err(7)));
        assert_eq!(
            timers.next_report(None, true),
            WakeReport::Update(Some(failed_at + CLOCK_RETRY))
        );
    }

    #[test]
    fn redraw_trigger_marks_an_idle_view_needing_compose() {
        let trigger = RedrawTrigger::new();
        let tracked = trigger.clone();
        let compositions = Rc::new(Cell::new(0u32));
        let counted = Rc::clone(&compositions);
        let mut view = View::new(PlatformFacts::default(), move |_ui| {
            tracked.track();
            counted.set(counted.get().saturating_add(1));
        });
        let viewport = Viewport {
            size: Size::new(Dp::new(100.0), Dp::new(100.0)),
            density: Density::ONE,
        };
        let mut text = EmptyText;
        let mut sink = NullSink::default();

        assert!(frame_into(&mut view, viewport, &mut text, &mut sink).is_ok());
        assert_eq!(compositions.get(), 1);
        assert!(!view.needs_compose());

        trigger.request();
        assert!(view.needs_compose());

        assert!(frame_into(&mut view, viewport, &mut text, &mut sink).is_ok());
        assert_eq!(compositions.get(), 2);
        assert!(!view.needs_compose());
    }
}
