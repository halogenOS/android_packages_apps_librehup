// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.Context
import android.content.pm.PackageManager

internal fun readAppVersion(context: Context): String =
    try {
        val info = context.packageManager.getPackageInfo(
            context.packageName,
            PackageManager.PackageInfoFlags.of(0L),
        )
        "${info.versionName ?: "unknown"}-${info.longVersionCode}"
    } catch (missing: PackageManager.NameNotFoundException) {
        "unknown"
    }
