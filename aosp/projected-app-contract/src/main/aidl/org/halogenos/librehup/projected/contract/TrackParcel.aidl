// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.MediaActionCode;
import org.halogenos.librehup.projected.contract.MediaParcel;
import org.halogenos.librehup.projected.contract.PlaybackStateCode;

parcelable TrackParcel {
    PlaybackStateCode state = PlaybackStateCode.NO_MEDIA;
    @nullable MediaParcel media;
    MediaActionCode[] actions = {};
}
