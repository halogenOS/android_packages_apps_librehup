// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.AudioFormatParcel;
import org.halogenos.librehup.projected.contract.SampleEncodingCode;

parcelable AudioCapabilitiesParcel {
    SampleEncodingCode[] encodings;
    int minSampleRate;
    int maxSampleRate;
    int maxChannels;
    int channelPositions;
    AudioFormatParcel output;
}
