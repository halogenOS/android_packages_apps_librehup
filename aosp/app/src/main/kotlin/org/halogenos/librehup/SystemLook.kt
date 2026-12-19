// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.BroadcastReceiver
import android.content.ComponentCallbacks
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.database.ContentObserver
import android.net.Uri
import android.os.Handler
import android.os.Looper

internal class SystemLook(context: Context) {
    private val context = context.applicationContext
    private val lock = Any()
    private var closed = false
    private var home: HomeApp? = null
    private var followsConfiguration = false
    private val registeredReceivers = mutableListOf<BroadcastReceiver>()
    private var observedCustomizations: Uri? = null

    private val configurationChanged = object : ComponentCallbacks {
        override fun onConfigurationChanged(configuration: Configuration) = NativeEntry.systemLookChanged()

        @Deprecated("Deprecated in ComponentCallbacks, which still declares it")
        override fun onLowMemory() = Unit
    }
    private val preferredHomeChanged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = followHome { true }
    }
    private val packageChanged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val changedPackage = intent.data?.schemeSpecificPart
            followHome { earlier -> changedPackage == null || changedPackage == earlier?.packageName }
        }
    }
    private val launcherAnswered = object : ContentObserver(Handler(Looper.getMainLooper())) {
        override fun onChange(selfChange: Boolean) = NativeEntry.launcherThemedIconsChanged()
    }

    init {
        try {
            synchronized(lock) {
                this.context.registerComponentCallbacks(configurationChanged)
                followsConfiguration = true
                listen(preferredHomeChanged, IntentFilter(PREFERRED_ACTIVITY_CHANGED))
                listen(packageChanged, IntentFilter().apply {
                    addAction(Intent.ACTION_PACKAGE_ADDED)
                    addAction(Intent.ACTION_PACKAGE_CHANGED)
                    addAction(Intent.ACTION_PACKAGE_REMOVED)
                    addAction(Intent.ACTION_PACKAGE_REPLACED)
                    addDataScheme("package")
                })
                home = findHome()
                observe(home?.customizations)
            }
        } catch (failure: Throwable) {
            close()
            throw failure
        }
    }

    fun themedIconsProvider(): Uri? = synchronized(lock) { home?.themedIconsProvider }

    fun close() {
        synchronized(lock) {
            if (closed) return
            closed = true
            if (followsConfiguration) context.unregisterComponentCallbacks(configurationChanged)
            registeredReceivers.forEach(context::unregisterReceiver)
            registeredReceivers.clear()
            stopObserving()
        }
    }

    private fun followHome(answerMayHaveChanged: (earlier: HomeApp?) -> Boolean) {
        synchronized(lock) {
            if (closed) return
            val found = findHome()
            val earlier = home
            if (found == earlier && !answerMayHaveChanged(earlier)) return
            home = found
            if (found?.customizations != earlier?.customizations) observe(found?.customizations)
        }
        NativeEntry.launcherThemedIconsChanged()
    }

    private fun listen(receiver: BroadcastReceiver, filter: IntentFilter) {
        context.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        registeredReceivers += receiver
    }

    private fun findHome(): HomeApp? {
        val activity = context.packageManager.resolveActivity(
            Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME),
            PackageManager.ResolveInfoFlags.of(PackageManager.GET_META_DATA.toLong()),
        )?.activityInfo ?: return null
        val customizations = activity.metaData?.getString(THEMED_ICONS_OPTION)?.let {
            Uri.Builder().scheme(ContentResolver.SCHEME_CONTENT).authority(it).build()
        }
        return HomeApp(activity.packageName, customizations)
    }

    private fun observe(customizations: Uri?) {
        stopObserving()
        if (closed || customizations == null) return
        try {
            context.contentResolver.registerContentObserver(customizations, true, launcherAnswered)
        } catch (refusedHomeAppStaysUnfollowed: SecurityException) {
            return
        }
        observedCustomizations = customizations
    }

    private fun stopObserving() {
        observedCustomizations ?: return
        context.contentResolver.unregisterContentObserver(launcherAnswered)
        observedCustomizations = null
    }

    private data class HomeApp(val packageName: String, val customizations: Uri?) {
        val themedIconsProvider: Uri?
            get() = customizations?.buildUpon()?.appendPath(ICON_THEMED)?.build()
    }

    private companion object {
        const val PREFERRED_ACTIVITY_CHANGED = "android.intent.action.ACTION_PREFERRED_ACTIVITY_CHANGED"

        const val THEMED_ICONS_OPTION = "com.android.launcher3.themedicon.option"

        const val ICON_THEMED = "icon_themed"
    }
}
