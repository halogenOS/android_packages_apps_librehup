// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.CoverParcel;
import org.halogenos.librehup.projected.contract.ProgressParcel;

parcelable MediaParcel {
    String title;
    @nullable String artist;
    @nullable String album;
    @nullable CoverParcel cover;
    @nullable ProgressParcel progress;
}
