// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.TextActionCode;
import org.halogenos.librehup.projected.contract.TextEditKindCode;
import org.halogenos.librehup.projected.contract.TextKeyCode;

parcelable TextEditParcel {
    TextEditKindCode kind;
    @nullable String commit;
    TextKeyCode key;
    TextActionCode action;
}
