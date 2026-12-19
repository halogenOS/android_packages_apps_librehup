// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.Activity
import android.content.pm.PackageManager

object PermissionPrompt {
    @JvmStatic
    fun request(activity: Activity, permissions: Array<String>, requestCode: Int) {
        activity.runOnUiThread {
            if (activity.isFinishing || activity.isDestroyed) {
                NativeEntry.permissionActivityDestroyed(activity)
                return@runOnUiThread
            }
            try {
                activity.requestPermissions(permissions, requestCode)
            } catch (failure: Throwable) {
                NativeEntry.permissionPromptFailed(requestCode, failure)
            }
        }
    }

    fun answered(activity: Activity, requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        val grants = grantResults.map { it == PackageManager.PERMISSION_GRANTED }.toBooleanArray()
        NativeEntry.permissionsAnswered(activity, requestCode, permissions, grants)
    }
}
