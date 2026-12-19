// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

@Backing(type="byte")
enum PlaybackStateCode {
    NO_MEDIA = 0,
    CONNECTING = 1,
    BUFFERING = 2,
    PLAYING = 3,
    PAUSED = 4,
    STOPPED = 5,
    SKIPPING_TO_PREVIOUS = 6,
    SKIPPING_TO_NEXT = 7,
    ERROR = 8
}
