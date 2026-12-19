// SPDX-License-Identifier: GPL-3.0-only
#[cfg(any(feature = "receiver-bench", test))]
mod admitting_listener;
#[cfg(target_os = "android")]
#[cfg_attr(feature = "receiver-bench", path = "receiver_bench/listening.rs")]
#[cfg_attr(not(feature = "receiver-bench"), path = "receiver_bench/absent.rs")]
mod implementation;

#[cfg(target_os = "android")]
pub(crate) use implementation::ReceiverBench;
#[cfg(target_os = "android")]
pub use implementation::ReceiverBenchFailure;

#[cfg(target_os = "android")]
pub(crate) trait ReceiverListening {
    fn start(
        &mut self,
        messages: &crate::inbox::Inbox<crate::worker::WorkerMessage>,
        report: impl FnMut(crate::ReceiverBenchReport) + Send + 'static,
    ) -> Result<(), ReceiverBenchFailure>;
    fn stop(&mut self) -> Result<(), ReceiverBenchFailure>;
}
