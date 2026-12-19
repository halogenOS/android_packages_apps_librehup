// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.res.Configuration
import org.halogenos.librehup.projected.contract.IProjectedApp

internal class ManagedAppEntry(
    val kind: Int,
    val packageName: String,
    val serviceName: String,
    val label: String,
    val icon: ActivityIcon?,
)

internal class ManagedAppsCatalog private constructor(private val context: Context) {
    private data class IconCacheKey(
        val packageName: String,
        val sourceDir: String?,
        val iconResource: Int,
        val densityDpi: Int,
        val uiMode: Int,
    )

    private sealed interface CachedEntry {
        data object Missing : CachedEntry

        data class Present(val icon: ActivityIcon) : CachedEntry
    }

    private val icons = HashMap<IconCacheKey, CachedEntry>()

    @Synchronized
    fun listAll(includeHostedActivities: Boolean): Array<ManagedAppEntry> {
        val packages = context.packageManager
        val configuration = context.resources.configuration
        val entries = mutableListOf<ManagedAppEntry>()
        val seenKeys = HashSet<IconCacheKey>()

        if (includeHostedActivities) {
            ActivityCatalog(context)
                .queryLaunchable()
                .mapTo(entries) { activity ->
                    ManagedAppEntry(
                        kind = KIND_PACKAGE,
                        packageName = activity.packageName,
                        serviceName = "",
                        label = activity.loadLabel(packages).toString(),
                        icon = iconOf(activity.packageName, activity.applicationInfo, configuration, seenKeys),
                    )
                }
        }

        packages.queryIntentServices(
            Intent(TemplatedAppProtocol.SERVICE_ACTION),
            PackageManager.ResolveInfoFlags.of(0),
        ).filter { it.serviceInfo.packageName != context.packageName }
            .mapTo(entries) { resolved ->
                val service = resolved.serviceInfo
                ManagedAppEntry(
                    kind = KIND_PACKAGE,
                    packageName = service.packageName,
                    serviceName = "",
                    label = resolved.loadLabel(packages).toString(),
                    icon = iconOf(service.packageName, service.applicationInfo, configuration, seenKeys),
                )
            }

        packages.queryIntentServices(
            Intent(IProjectedApp.ACTION),
            PackageManager.ResolveInfoFlags.of(0),
        ).filter { it.serviceInfo.packageName != context.packageName }
            .mapTo(entries) { resolved ->
                val service = resolved.serviceInfo
                ManagedAppEntry(
                    kind = KIND_PROVIDER,
                    packageName = service.packageName,
                    serviceName = service.name,
                    label = resolved.loadLabel(packages).toString(),
                    icon = iconOf(service.packageName, service.applicationInfo, configuration, seenKeys),
                )
            }

        icons.keys.retainAll(seenKeys)
        return entries.toTypedArray()
    }

    private fun iconOf(
        packageName: String,
        appInfo: ApplicationInfo?,
        configuration: Configuration,
        seenKeys: MutableSet<IconCacheKey>,
    ): ActivityIcon? {
        val key = IconCacheKey(
            packageName = packageName,
            sourceDir = appInfo?.sourceDir,
            iconResource = appInfo?.icon ?: 0,
            densityDpi = configuration.densityDpi,
            uiMode = configuration.uiMode,
        )
        seenKeys.add(key)
        val cached = icons[key]
        if (cached != null) {
            return when (cached) {
                CachedEntry.Missing -> null
                is CachedEntry.Present -> cached.icon
            }
        }
        val encoded = AppIdentity.iconPng(context, packageName)
        icons[key] = if (encoded != null) CachedEntry.Present(encoded) else CachedEntry.Missing
        return encoded
    }

    companion object {
        const val KIND_PACKAGE = 0
        const val KIND_PROVIDER = 1

        @Volatile
        private var instance: ManagedAppsCatalog? = null

        @JvmStatic
        fun shared(context: Context): ManagedAppsCatalog =
            instance ?: synchronized(this) {
                instance ?: ManagedAppsCatalog(context.applicationContext).also { instance = it }
            }
    }
}
