// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.AudioFormatParcel;
import org.halogenos.librehup.projected.contract.AudioOpenResultParcel;

interface IAudioChannel {
    AudioOpenResultParcel open(in AudioFormatParcel format, boolean canBackground);
}
