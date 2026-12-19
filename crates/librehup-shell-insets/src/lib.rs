// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod fold;
mod pixels;

pub use fold::{Covering, Edge, Layer, Shape, WindowInsets, window_insets};
pub use pixels::{PixelCutout, PixelInsets, PixelWindowInsets};
