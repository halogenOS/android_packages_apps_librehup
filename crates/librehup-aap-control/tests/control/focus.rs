// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_control::{AudioFocus, Command, Control, Event, NavigationFocus};
use librehup_aap_protocol::{Message, Service};

use super::support::{
    TestResult, advance, command, control, message, millis, plaintext, receive, running,
};

fn answer_ping<R: FnMut() -> u64 + Send>(
    service: &mut Control<R>,
    messages: &[Message],
    now: Duration,
) -> TestResult {
    let ping = messages.iter().find(|message| message.id() == 11);
    let Some(ping) = ping else {
        return Ok(());
    };
    let timestamp = &ping.body()[..ping.body().len() - 2];
    let (messages, events) = receive(service, &message(12, timestamp), now)?;
    assert_eq!(messages, []);
    assert_eq!(events, []);
    Ok(())
}

#[test]
fn release_finishes_on_the_first_valid_focus_response() -> TestResult {
    let mut granted = control(|| 0);
    running(&mut granted, millis(0))?;
    assert_eq!(
        command(&mut granted, Command::ReleaseAudioFocus, millis(10))?,
        (
            vec![Message::new(0, 18, false, true, vec![8, 4])],
            vec![Event::AudioFocusReleased],
        )
    );
    let _gain = command(&mut granted, Command::RequestAudioFocus, millis(15))?;
    assert_eq!(
        receive(&mut granted, &message(19, &[8, 1]), millis(20))?,
        (vec![], vec![Event::AudioFocus(AudioFocus::Gain)])
    );
    assert_eq!(
        receive(&mut granted, &message(19, &[8, 3]), millis(30))?,
        (vec![], vec![Event::AudioFocus(AudioFocus::Loss)])
    );

    let mut released = control(|| 0);
    running(&mut released, millis(0))?;
    let _release = command(&mut released, Command::ReleaseAudioFocus, millis(10))?;
    assert_eq!(
        receive(&mut released, &message(19, &[8, 3]), millis(20))?,
        (vec![], vec![])
    );
    assert_eq!(
        receive(&mut released, &message(19, &[8, 3]), millis(30))?,
        (vec![], vec![Event::AudioFocus(AudioFocus::Loss)])
    );
    Ok(())
}

#[test]
fn a_gain_request_does_not_erase_the_outstanding_release() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    let _release = command(&mut service, Command::ReleaseAudioFocus, millis(10))?;
    let _gain = command(&mut service, Command::RequestAudioFocus, millis(20))?;
    assert_eq!(
        receive(&mut service, &message(19, &[8, 3]), millis(30))?,
        (vec![], vec![])
    );
    Ok(())
}

#[test]
fn every_known_audio_focus_mode_becomes_a_typed_event() -> TestResult {
    let expected = [
        (1_u8, AudioFocus::Gain),
        (2, AudioFocus::GainTransient),
        (3, AudioFocus::Loss),
        (4, AudioFocus::LossTransientCanDuck),
        (5, AudioFocus::LossTransient),
        (6, AudioFocus::GainMediaOnly),
        (7, AudioFocus::GainTransientGuidanceOnly),
    ];
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    for (mode, focus) in expected {
        assert_eq!(
            receive(&mut service, &message(19, &[8, mode]), millis(0))?,
            (vec![], vec![Event::AudioFocus(focus)])
        );
    }
    assert_eq!(
        receive(&mut service, &message(19, &[8, 99]), millis(0))?,
        (vec![], vec![])
    );
    assert_eq!(
        receive(&mut service, &message(19, &[8]), millis(0))?,
        (vec![], vec![])
    );
    assert_eq!(
        receive(&mut service, &plaintext(19, &[8, 1]), millis(0))?,
        (vec![], vec![])
    );
    Ok(())
}

#[test]
fn unanswered_gain_requests_use_randomized_capped_exponential_backoff() -> TestResult {
    let mut random = [500, 1_000, 0, 0, 0].into_iter();
    let mut service = control(move || random.next().unwrap_or(0));
    running(&mut service, millis(0))?;
    let (messages, events) = command(&mut service, Command::RequestAudioFocus, millis(100))?;
    assert_eq!(messages, [Message::new(0, 18, false, true, vec![8, 1])]);
    assert_eq!(events, []);

    for due in [1_100, 3_100, 5_100, 9_100, 13_100] {
        let (messages, events) = advance(&mut service, millis(due))?;
        assert_eq!(events, []);
        assert_eq!(
            messages.iter().map(Message::id).collect::<Vec<_>>(),
            [11, 18]
        );
        assert_eq!(messages[1].body(), [8, 1]);
        answer_ping(&mut service, &messages, millis(due))?;
    }
    Ok(())
}

#[test]
fn grants_and_release_stop_gain_retries() -> TestResult {
    let mut granted = control(|| 0);
    running(&mut granted, millis(0))?;
    let _request = command(&mut granted, Command::RequestAudioFocus, millis(0))?;
    let _grant = receive(&mut granted, &message(19, &[8, 1]), millis(100))?;
    let (messages, _events) = advance(&mut granted, millis(1_000))?;
    assert_eq!(messages.iter().map(Message::id).collect::<Vec<_>>(), [11]);

    let mut released = control(|| 0);
    running(&mut released, millis(0))?;
    let _request = command(&mut released, Command::RequestAudioFocus, millis(0))?;
    let _release = command(&mut released, Command::ReleaseAudioFocus, millis(100))?;
    let (messages, _events) = advance(&mut released, millis(1_000))?;
    assert_eq!(messages.iter().map(Message::id).collect::<Vec<_>>(), [11]);
    Ok(())
}

#[test]
fn focus_loss_after_a_grant_schedules_an_immediate_new_gain_request() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    let _request = command(&mut service, Command::RequestAudioFocus, millis(0))?;
    let _grant = receive(&mut service, &message(19, &[8, 1]), millis(100))?;
    let (messages, events) = receive(&mut service, &message(19, &[8, 3]), millis(200))?;
    assert_eq!(messages, []);
    assert_eq!(events, [Event::AudioFocus(AudioFocus::Loss)]);
    assert_eq!(service.deadline(), Some(millis(200)));
    let (messages, events) = advance(&mut service, millis(200))?;
    assert_eq!(messages.iter().map(Message::id).collect::<Vec<_>>(), [18]);
    assert_eq!(events, []);
    Ok(())
}

#[test]
fn navigation_focus_is_requested_and_reported_with_unknown_modes() -> TestResult {
    let mut service = control(|| 0);
    running(&mut service, millis(0))?;
    assert_eq!(
        command(&mut service, Command::RequestNavigationFocus, millis(0),)?,
        (vec![Message::new(0, 13, false, true, vec![8, 2])], vec![],)
    );
    for (body, focus) in [
        (&[8, 1][..], NavigationFocus::Native),
        (&[8, 2][..], NavigationFocus::Projected),
        (&[8, 99][..], NavigationFocus::Unknown(99)),
    ] {
        assert_eq!(
            receive(&mut service, &message(14, body), millis(0))?,
            (vec![], vec![Event::NavigationFocus(focus)])
        );
    }
    assert_eq!(
        receive(&mut service, &message(14, &[8]), millis(0))?,
        (vec![], vec![])
    );
    assert_eq!(
        receive(&mut service, &plaintext(14, &[8, 2]), millis(0))?,
        (vec![], vec![])
    );
    Ok(())
}

#[test]
fn focus_commands_and_reports_are_ignored_before_discovery() -> TestResult {
    let mut service = control(|| 0);
    for command_value in [
        Command::ReleaseAudioFocus,
        Command::RequestAudioFocus,
        Command::RequestNavigationFocus,
    ] {
        assert_eq!(
            command(&mut service, command_value, millis(0))?,
            (vec![], vec![])
        );
    }
    assert_eq!(
        receive(&mut service, &message(19, &[8, 1]), millis(0))?,
        (vec![], vec![])
    );
    assert_eq!(
        receive(&mut service, &message(14, &[8, 2]), millis(0))?,
        (vec![], vec![])
    );
    Ok(())
}
