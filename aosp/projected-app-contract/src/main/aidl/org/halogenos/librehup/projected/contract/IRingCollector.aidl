// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import android.os.SharedMemory;

oneway interface IRingCollector {
    void emit(in SharedMemory ring);
}
