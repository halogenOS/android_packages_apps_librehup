// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.AudioOpenResultKindCode;
import org.halogenos.librehup.projected.contract.AudioRefusalCode;
import org.halogenos.librehup.projected.contract.AudioStreamParcel;

parcelable AudioOpenResultParcel {
    AudioOpenResultKindCode kind;
    @nullable AudioStreamParcel opened;
    AudioRefusalCode refused;
}
