// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.FieldTextKindCode;
import org.halogenos.librehup.projected.contract.UnsentTextCode;

@JavaDerive(equals = true)
parcelable FieldTextParcel {
    FieldTextKindCode kind = FieldTextKindCode.UNSENT;
    UnsentTextCode unsent = UnsentTextCode.UNKNOWN;
    @nullable String beforeCursor;
}
