// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU64;

use librehup_hosted_audio::PageSize;
use rustix::param::page_size;

#[must_use]
pub fn system_page_size() -> Option<PageSize> {
    u64::try_from(page_size())
        .ok()
        .and_then(NonZeroU64::new)
        .map(PageSize::new)
}
