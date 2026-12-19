// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import android.os.SharedMemory;
import org.halogenos.librehup.projected.contract.IAudioStream;

parcelable AudioStreamParcel {
    IAudioStream stream;
    SharedMemory memory;
}
