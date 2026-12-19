// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.TrackParcel;

oneway interface ITrackCollector {
    void emit(in TrackParcel track);
}
