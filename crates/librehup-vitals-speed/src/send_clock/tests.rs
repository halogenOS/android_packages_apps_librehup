// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::SendClock;
use crate::test_support::{Random, moment};
use crate::time::Moment;

const SEED: u64 = 7;
const IRREGULAR_SEED: u64 = 1;
const COUNT: u32 = 50;
const START: f64 = 5.0;
const PERIOD: f64 = 1.0;
const SHORTEST_WAIT: f64 = 0.004;
const MEAN_WAIT: f64 = 0.015;
const LINE_SPREAD: f64 = 0.020;
const FIRST_LINE: usize = 6;
const JUDGED_FROM: usize = 10;

#[derive(Clone, Copy, Debug)]
struct Message {
    sent: Moment,
    arrival: Moment,
}

fn regular_messages(stall: f64, missing: &[u32]) -> Vec<Message> {
    let mut random = Random::new(SEED);
    (0..COUNT)
        .filter(|index| !missing.contains(index))
        .map(|index| {
            let sent = START + PERIOD * f64::from(index);
            let stalled = if index % 20 == 7 { stall } else { 0.0 };
            let wait = SHORTEST_WAIT - MEAN_WAIT * (1.0 - random.uniform()).ln() + stalled;
            Message {
                sent: moment(sent),
                arrival: moment(sent + wait),
            }
        })
        .collect()
}

fn irregular_messages() -> Vec<Message> {
    let mut random = Random::new(IRREGULAR_SEED);
    let mut sent = START;
    (0..COUNT)
        .map(|_| {
            let message = Message {
                sent: moment(sent),
                arrival: moment(sent + SHORTEST_WAIT),
            };
            sent += 0.2 + 1.6 * random.uniform();
            message
        })
        .collect()
}

fn sent_times(messages: &[Message]) -> Vec<Moment> {
    let mut clock = SendClock::default();
    messages
        .iter()
        .map(|message| clock.sent_at(message.arrival).at)
        .collect()
}

fn arrivals(messages: &[Message]) -> Vec<Moment> {
    messages.iter().map(|message| message.arrival).collect()
}

#[test]
fn regular_arrivals_with_jitter_return_the_fitted_line_below_them() {
    let messages = regular_messages(0.2, &[25]);
    let sent = sent_times(&messages);

    assert_eq!(
        sent[..FIRST_LINE - 1],
        arrivals(&messages)[..FIRST_LINE - 1]
    );
    let judged: Vec<(Moment, Message)> = sent.into_iter().zip(messages).skip(JUDGED_FROM).collect();
    for (time, message) in &judged {
        assert!(*time <= message.arrival, "{time:?} after {message:?}");
    }
    let offsets: Vec<f64> = judged
        .iter()
        .map(|(time, message)| *time - message.sent)
        .collect();
    let highest = offsets.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let lowest = offsets.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(highest - lowest < LINE_SPREAD, "{offsets:?}");
}

#[test]
fn irregular_arrivals_return_the_arrival() {
    let messages = irregular_messages();
    let sent = sent_times(&messages);

    assert_eq!(
        sent[..FIRST_LINE - 1],
        arrivals(&messages)[..FIRST_LINE - 1]
    );
    assert_eq!(sent[JUDGED_FROM..], arrivals(&messages)[JUDGED_FROM..]);
}
