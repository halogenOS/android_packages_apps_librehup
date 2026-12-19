// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.SampleEncodingCode;

parcelable AudioFormatParcel {
    int sampleRate;
    SampleEncodingCode encoding;
    int channelMask;
}
