// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup.projected.contract;

import org.halogenos.librehup.projected.contract.DrivingStateCode;
import org.halogenos.librehup.projected.contract.InputKindCode;
import org.halogenos.librehup.projected.contract.LayoutDirectionCode;
import org.halogenos.librehup.projected.contract.RectParcel;

@JavaDerive(equals = true)
parcelable WindowValuesParcel {
    int width;
    int height;
    int densityDpi;
    int insetLeft;
    int insetTop;
    int insetRight;
    int insetBottom;
    float fontScale;
    String locale;
    LayoutDirectionCode layoutDirection;
    boolean night;
    int accent;
    boolean reduceMotion;
    InputKindCode inputKind;
    DrivingStateCode driving;
    int stableInsetLeft;
    int stableInsetTop;
    int stableInsetRight;
    int stableInsetBottom;
    @nullable List<RectParcel> cutouts;
    @nullable List<RectParcel> stableCutouts;
}
