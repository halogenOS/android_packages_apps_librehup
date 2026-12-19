// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod app;
mod cluster;
mod copy;
mod feed;
mod gauge;
mod icons;
mod indicator;
mod metrics;
mod part;
mod polar;
#[cfg(test)]
mod tests;
mod words;

pub use app::vitals_app;
