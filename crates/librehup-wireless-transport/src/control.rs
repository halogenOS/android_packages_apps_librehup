// SPDX-License-Identifier: GPL-3.0-only
use std::io;
use std::net::Shutdown;
use std::sync::mpsc::{
    Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, channel, sync_channel,
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use librehup_aap_bootstrap::{
    Bootstrap, BootstrapMessageDetails, BootstrapParameters, ConnectStatus,
    Error as BootstrapError, Event, OutboundFrame, SetupStatus,
};

use crate::{BridgeSocket, ControlFailure};

#[derive(Debug)]
pub enum ControlEvent {
    Received {
        id: u16,
        details: BootstrapMessageDetails,
    },
    Sent {
        id: u16,
        payload_len: usize,
    },
    StartResponse(SetupStatus),
    VehicleWifiStarting,
    VehicleWifiStarted,
    Parameters(BootstrapParameters),
    MessageFailed(BootstrapError),
    Closed,
    Failed(ControlFailure),
}

enum Input {
    Read(io::Result<Option<Vec<u8>>>),
    Report {
        status: ConnectStatus,
        reply: SyncSender<Result<(), ControlFailure>>,
    },
    Stop,
}

pub(crate) struct ControlTask {
    inputs: SyncSender<Input>,
    events: Receiver<ControlEvent>,
    socket: BridgeSocket,
    reader: Option<JoinHandle<()>>,
    actor: Option<JoinHandle<()>>,
}

impl ControlTask {
    pub(crate) fn start(socket: BridgeSocket, capacity: usize) -> Result<Self, ControlFailure> {
        let read_socket = socket.try_clone().map_err(ControlFailure::Io)?;
        let write_socket = socket.try_clone().map_err(ControlFailure::Io)?;
        let (inputs, receiver) = sync_channel(1);
        let (events, event_receiver) = channel();
        let actor_inputs = inputs.clone();
        let actor = thread::Builder::new()
            .spawn(move || {
                run_actor(&write_socket, &receiver, &events);
            })
            .map_err(ControlFailure::Io)?;
        let reader_inputs = inputs.clone();
        let reader = match thread::Builder::new().spawn(move || {
            run_reader(&read_socket, capacity, &reader_inputs);
        }) {
            Ok(reader) => reader,
            Err(error) => {
                let _ended_actor_needs_no_stop = actor_inputs.send(Input::Stop);
                let _closed_stream_needs_no_shutdown = socket.shutdown(Shutdown::Both);
                join_helper(actor);
                return Err(ControlFailure::Io(error));
            }
        };
        Ok(Self {
            inputs,
            events: event_receiver,
            socket,
            reader: Some(reader),
            actor: Some(actor),
        })
    }

    pub(crate) fn next_event(&self) -> Result<ControlEvent, ControlFailure> {
        self.events.recv().map_err(|_| ControlFailure::Stopped)
    }

    pub(crate) fn next_event_timeout(
        &self,
        timeout: Duration,
    ) -> Result<Option<ControlEvent>, ControlFailure> {
        match self.events.recv_timeout(timeout) {
            Ok(event) => Ok(Some(event)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(ControlFailure::Stopped),
        }
    }

    pub(crate) fn try_event(&self) -> Result<Option<ControlEvent>, ControlFailure> {
        match self.events.try_recv() {
            Ok(event) => Ok(Some(event)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(ControlFailure::Stopped),
        }
    }

    pub(crate) fn report(&self, status: ConnectStatus) -> Result<(), ControlFailure> {
        let (reply, result) = sync_channel(0);
        self.inputs
            .send(Input::Report { status, reply })
            .map_err(|_| ControlFailure::Stopped)?;
        result.recv().map_err(|_| ControlFailure::Stopped)?
    }
}

impl Drop for ControlTask {
    fn drop(&mut self) {
        let _closed_stream_needs_no_shutdown = self.socket.shutdown(Shutdown::Both);
        let _ended_actor_needs_no_stop = self.inputs.send(Input::Stop);
        self.reader
            .take()
            .into_iter()
            .chain(self.actor.take())
            .for_each(join_helper);
    }
}

fn join_helper(thread: JoinHandle<()>) {
    if let Err(panic) = thread.join()
        && !thread::panicking()
    {
        std::panic::resume_unwind(panic);
    }
}

fn run_reader(socket: &BridgeSocket, capacity: usize, inputs: &SyncSender<Input>) {
    let mut buffer = vec![0_u8; capacity];
    loop {
        match socket.recv(&mut buffer) {
            Ok(0) => {
                let _ended_actor_needs_no_end = inputs.send(Input::Read(Ok(None)));
                break;
            }
            Ok(count) => {
                let bytes = buffer[..count].to_vec();
                if inputs.send(Input::Read(Ok(Some(bytes)))).is_err() {
                    break;
                }
            }
            Err(error) => {
                let _ended_actor_needs_no_failure = inputs.send(Input::Read(Err(error)));
                break;
            }
        }
    }
}

fn run_actor(socket: &BridgeSocket, inputs: &Receiver<Input>, events: &Sender<ControlEvent>) {
    let mut bootstrap = Bootstrap::new();
    let mut closed = false;
    while let Ok(input) = inputs.recv() {
        match input {
            Input::Stop => break,
            Input::Read(Err(error)) => {
                report_failure(events, ControlFailure::Io(error));
                break;
            }
            Input::Read(Ok(Some(bytes))) => {
                if !handle_incoming_bytes(&mut bootstrap, socket, &bytes, events) {
                    break;
                }
            }
            Input::Read(Ok(None)) => match bootstrap.close() {
                Ok(received) => {
                    closed = true;
                    if !forward_frame_events(received, &[], events) {
                        break;
                    }
                }
                Err(error) => {
                    report_failure(events, ControlFailure::Handshake(error));
                    break;
                }
            },
            Input::Report { status, reply } => {
                let result = if closed {
                    Ok(())
                } else {
                    bootstrap
                        .report_connect_status(status)
                        .map_err(ControlFailure::Handshake)
                        .and_then(|()| {
                            let frames = bootstrap.take_frames();
                            send_frames(&frames, socket)
                        })
                };
                let failed = result.is_err();
                let _caller_that_stopped_waiting_needs_no_reply = reply.send(result);
                if failed {
                    break;
                }
            }
        }
    }
}

fn handle_incoming_bytes(
    bootstrap: &mut Bootstrap,
    socket: &BridgeSocket,
    bytes: &[u8],
    events: &Sender<ControlEvent>,
) -> bool {
    if let Err(error) = bootstrap.push(bytes) {
        report_failure(events, ControlFailure::Handshake(error));
        return false;
    }
    loop {
        match bootstrap.next_events() {
            Ok(Some(received)) => {
                let frames = bootstrap.take_frames();
                if let Err(error) = send_frames(&frames, socket) {
                    report_failure(events, error);
                    return false;
                }
                if !forward_frame_events(received, &frames, events) {
                    return false;
                }
            }
            Ok(None) => return true,
            Err(error) => {
                report_failure(events, ControlFailure::Handshake(error));
                return false;
            }
        }
    }
}

fn forward_frame_events(
    received: Vec<Event>,
    sent: &[OutboundFrame],
    events: &Sender<ControlEvent>,
) -> bool {
    let mut deferred_parameters = None;
    for event in received {
        let event = match event {
            Event::Received { id, details } => ControlEvent::Received { id, details },
            Event::StartResponse(status) => ControlEvent::StartResponse(status),
            Event::VehicleWifiStarting => ControlEvent::VehicleWifiStarting,
            Event::VehicleWifiStarted => ControlEvent::VehicleWifiStarted,
            Event::Parameters(parameters) => {
                deferred_parameters = Some(ControlEvent::Parameters(parameters));
                continue;
            }
            Event::ControlMessageFailed(error) => ControlEvent::MessageFailed(error),
            Event::LinkClosed => ControlEvent::Closed,
        };
        if events.send(event).is_err() {
            return false;
        }
    }
    if !forward_sent(sent, events) {
        return false;
    }
    if let Some(parameters) = deferred_parameters
        && events.send(parameters).is_err()
    {
        return false;
    }
    true
}

fn forward_sent(sent: &[OutboundFrame], events: &Sender<ControlEvent>) -> bool {
    for frame in sent.iter().filter(|frame| frame.is_handshake()) {
        if events
            .send(ControlEvent::Sent {
                id: frame.id(),
                payload_len: frame.payload_len(),
            })
            .is_err()
        {
            return false;
        }
    }
    true
}

fn send_frames(frames: &[OutboundFrame], socket: &BridgeSocket) -> Result<(), ControlFailure> {
    for frame in frames {
        socket.send(frame.bytes()).map_err(ControlFailure::Io)?;
    }
    Ok(())
}

fn report_failure(events: &Sender<ControlEvent>, failure: ControlFailure) {
    let _dropped_task_needs_no_failure = events.send(ControlEvent::Failed(failure));
}
