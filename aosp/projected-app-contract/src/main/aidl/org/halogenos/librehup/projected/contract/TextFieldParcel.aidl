// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.CapitalizationCode;
import org.halogenos.librehup.projected.contract.FieldTextParcel;
import org.halogenos.librehup.projected.contract.TextActionCode;
import org.halogenos.librehup.projected.contract.TextPurposeCode;

@JavaDerive(equals = true)
parcelable TextFieldParcel {
    long session;
    long presses;
    boolean hidden;
    TextActionCode action;
    TextPurposeCode purpose;
    CapitalizationCode capitalization;
    boolean multiline;
    FieldTextParcel text;
}
