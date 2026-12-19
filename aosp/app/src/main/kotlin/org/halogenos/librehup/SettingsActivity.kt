// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.Activity
import android.os.Bundle

class SettingsActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(DeviceSurface(this, SurfaceKind.SETTINGS))
    }

    override fun onUserInteraction() {
        super.onUserInteraction()
        AutoRelock.onUserInteraction()
    }
}
