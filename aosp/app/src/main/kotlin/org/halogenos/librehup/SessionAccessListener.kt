// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.service.notification.NotificationListenerService

class SessionAccessListener : NotificationListenerService() {
    override fun onListenerConnected() {
        AccessNotice.cancel(this)
        NativeEntry.sessionAccessChanged()
        requestUnbind()
    }
}
