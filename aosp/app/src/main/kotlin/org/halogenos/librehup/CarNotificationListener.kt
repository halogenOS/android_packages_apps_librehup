// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationManager
import android.app.admin.DevicePolicyManager
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.os.Bundle
import android.os.Parcelable
import android.os.Process
import android.provider.Settings
import android.service.notification.NotificationListenerService
import android.service.notification.NotificationListenerService.Ranking
import android.service.notification.NotificationListenerService.RankingMap
import android.service.notification.StatusBarNotification
import java.io.ByteArrayOutputStream
import java.util.LinkedHashMap
import java.util.concurrent.Executors

private const val MAX_ICON_SIDE = 96

private const val MAX_TITLE_CHARS = 128

private const val MAX_TEXT_CHARS = 512

private const val PNG_QUALITY = 100

private const val SKIPPED_NOTIFICATION_FLAGS =
    Notification.FLAG_ONGOING_EVENT or
        Notification.FLAG_FOREGROUND_SERVICE or
        Notification.FLAG_GROUP_SUMMARY or
        Notification.FLAG_AUTOGROUP_SUMMARY or
        Notification.FLAG_PROMOTED_ONGOING

private val SKIPPED_CATEGORIES = setOf(
    Notification.CATEGORY_SERVICE,
    Notification.CATEGORY_SYSTEM,
    Notification.CATEGORY_TRANSPORT,
    Notification.CATEGORY_PROGRESS,
)

private const val LOCKSCREEN_REDACTING_POLICY_FLAGS =
    DevicePolicyManager.KEYGUARD_DISABLE_UNREDACTED_NOTIFICATIONS or
        DevicePolicyManager.KEYGUARD_DISABLE_SECURE_NOTIFICATIONS

internal enum class CarNotificationContentMode {
    AppOnly,
    FullContent,
}

internal class CarNotificationPayload(
    val key: String,
    val packageName: String,
    val appName: String,
    val postedAtMillis: Long,
    val hasFullContent: Boolean,
    val title: String,
    val text: String,
    val iconPng: ByteArray?,
    val iconWidth: Int,
    val iconHeight: Int,
) {
    override fun toString(): String =
        "CarNotificationPayload(packageName=$packageName, hasFullContent=$hasFullContent)"
}

private data class ListenerConfig(
    val generation: Long = 0L,
    val active: Boolean = false,
    val contentMode: CarNotificationContentMode = CarNotificationContentMode.AppOnly,
    val hiddenPackages: Set<String> = emptySet(),
    val maxFeedItems: Int = 0,
    val maxIconBytes: Int = 0,
)

private class EligibleNotification(
    val key: String,
    val packageName: String,
    val postedAtMillis: Long,
    val hasFullContent: Boolean,
    val title: String,
    val text: String,
)

class CarNotificationListener : NotificationListenerService() {
    override fun onListenerConnected() {
        CarNotifications.onConnected(this)
    }

    override fun onListenerDisconnected() {
        CarNotifications.onDisconnected(this)
    }

    override fun onDestroy() {
        CarNotifications.onDisconnected(this)
        super.onDestroy()
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?, rankingMap: RankingMap?) {
        val posted = sbn ?: return
        CarNotifications.onPosted(this, posted, rankingMap)
    }

    override fun onNotificationRemoved(
        sbn: StatusBarNotification?,
        rankingMap: RankingMap?,
        reason: Int,
    ) {
        val removed = sbn ?: return
        CarNotifications.onRemoved(this, removed)
    }

    override fun onNotificationRankingUpdate(rankingMap: RankingMap?) {
        CarNotifications.onRankingUpdate(this, rankingMap)
    }
}

internal object CarNotifications {
    private val lock = Any()
    private val receiverLock = Any()
    private val iconCacheLock = Any()
    private var config = ListenerConfig()
    private var activeListener: CarNotificationListener? = null
    private var lockStateReceiverContext: Context? = null
    private val forwardedKeys = HashSet<String>()
    private val lockStateReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val action = intent?.action ?: return
            if (action != Intent.ACTION_SCREEN_OFF && action != Intent.ACTION_USER_PRESENT) {
                return
            }
            val (snapshot, listener) = synchronized(lock) {
                if (!config.active) {
                    return
                }
                config to activeListener
            }
            if (listener != null) {
                scheduleSnapshot(listener, snapshot, rankingMap = null)
            }
        }
    }
    private var iconCacheLimit = 1
    private var iconCacheMaxBytes = 0
    private val iconCache = object : LinkedHashMap<String, CachedIcon>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, CachedIcon>?): Boolean =
            size > iconCacheLimit
    }
    private val worker = Executors.newSingleThreadExecutor { task ->
        Thread(task, "librehup-notifications").apply { isDaemon = true }
    }

    @JvmStatic
    fun configure(
        context: Context,
        active: Boolean,
        contentMode: CarNotificationContentMode,
        hiddenPackages: Array<String>,
        maxFeedItems: Int,
        maxIconBytes: Int,
    ) {
        val hiddenSet = hiddenPackages.toSet()
        val boundedItems = maxOf(maxFeedItems, 0)
        val boundedIconBytes = maxOf(maxIconBytes, 0)
        val (changed, snapshot, listener) = synchronized(lock) {
            val previous = config
            val changed = previous.active != active ||
                previous.contentMode != contentMode ||
                previous.hiddenPackages != hiddenSet ||
                previous.maxFeedItems != boundedItems ||
                previous.maxIconBytes != boundedIconBytes
            if (changed) {
                config = ListenerConfig(
                    generation = previous.generation + 1L,
                    active = active,
                    contentMode = contentMode,
                    hiddenPackages = hiddenSet,
                    maxFeedItems = boundedItems,
                    maxIconBytes = boundedIconBytes,
                )
            }
            val currentListener = activeListener
            if (!active) {
                activeListener = null
                forwardedKeys.clear()
            }
            Triple(changed, config, currentListener)
        }
        if (!active) {
            syncLockStateReceiver(context = null)
            clearIconCache()
            if (listener != null) {
                reporting("cannot unbind car notification listener") {
                    listener.requestUnbind()
                }
            }
            return
        }
        syncLockStateReceiver(context)
        if (listener == null) {
            if (isAccessGranted(context)) {
                reporting("cannot request rebind of car notification listener") {
                    NotificationListenerService.requestRebind(componentName(context))
                }
            }
        } else if (changed) {
            scheduleSnapshot(listener, snapshot, rankingMap = null)
        }
    }

    @JvmStatic
    fun syncActive(context: Context) {
        val (snapshot, listener) = synchronized(lock) {
            config to activeListener
        }
        if (!snapshot.active) {
            return
        }
        if (listener != null) {
            scheduleSnapshot(listener, snapshot, rankingMap = null)
        } else if (isAccessGranted(context)) {
            reporting("cannot request rebind of car notification listener") {
                NotificationListenerService.requestRebind(componentName(context))
            }
        }
    }

    @JvmStatic
    fun dismiss(key: String) {
        val listener = synchronized(lock) {
            val current = if (config.active) activeListener else null
            if (current != null && forwardedKeys.remove(key)) current else null
        } ?: return
        reporting("cannot dismiss car notification") {
            listener.cancelNotification(key)
        }
    }

    @JvmStatic
    fun dismissKeys(keys: Array<String>) {
        val (listener, allowedKeys) = synchronized(lock) {
            val current = if (config.active) activeListener else null
            if (current == null) {
                null to emptyList()
            } else {
                current to keys.filter { forwardedKeys.remove(it) }
            }
        }
        if (listener == null || allowedKeys.isEmpty()) {
            return
        }
        for (key in allowedKeys) {
            reporting("cannot dismiss car notification") {
                listener.cancelNotification(key)
            }
        }
    }

    @JvmStatic
    fun isAccessGranted(context: Context): Boolean {
        val appContext = context.applicationContext
        val manager = appContext.getSystemService(NotificationManager::class.java)
        return manager.isNotificationListenerAccessGranted(componentName(appContext))
    }

    @JvmStatic
    fun openAccessSettings(context: Context) {
        val appContext = context.applicationContext
        val detail = Intent(Settings.ACTION_NOTIFICATION_LISTENER_DETAIL_SETTINGS)
            .putExtra(
                Settings.EXTRA_NOTIFICATION_LISTENER_COMPONENT_NAME,
                componentName(appContext).flattenToString(),
            )
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        try {
            appContext.startActivity(detail)
        } catch (_: ActivityNotFoundException) {
            val fallback = Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            appContext.startActivity(fallback)
        }
    }

    fun onConnected(listener: CarNotificationListener) {
        val snapshot = synchronized(lock) {
            if (config.active) {
                activeListener = listener
            }
            config
        }
        notifyAccessChanged()
        if (!snapshot.active) {
            syncLockStateReceiver(context = null)
            clearIconCache()
            reporting("cannot unbind inactive car notification listener") {
                listener.requestUnbind()
            }
            return
        }
        syncLockStateReceiver(listener)
        reporting("cannot report car notification listener connection") {
            NativeEntry.carNotificationListenerConnected()
        }
        scheduleSnapshot(listener, snapshot, rankingMap = null)
    }

    fun onDisconnected(listener: CarNotificationListener) {
        val wasActive = synchronized(lock) {
            if (activeListener !== listener) {
                false
            } else {
                activeListener = null
                forwardedKeys.clear()
                true
            }
        }
        if (!wasActive) {
            return
        }
        syncLockStateReceiver(context = null)
        clearIconCache()
        reporting("cannot report car notification listener disconnection") {
            NativeEntry.carNotificationListenerDisconnected()
        }
        notifyAccessChanged()
    }

    fun onPosted(
        listener: CarNotificationListener,
        posted: StatusBarNotification,
        rankingMap: RankingMap?,
    ) {
        val snapshot = synchronized(lock) {
            if (!config.active || activeListener !== listener) {
                return
            }
            config
        }
        worker.execute {
            handlePosted(listener, posted, rankingMap, snapshot)
        }
    }

    fun onRemoved(listener: CarNotificationListener, removed: StatusBarNotification) {
        val snapshot = synchronized(lock) {
            if (!config.active || activeListener !== listener) {
                return
            }
            config
        }
        val key = removed.key
        worker.execute {
            synchronized(lock) {
                if (!isCurrentLocked(snapshot, listener)) {
                    return@execute
                }
                if (!forwardedKeys.remove(key)) {
                    return@execute
                }
                reporting("cannot pass removed car notification to native code") {
                    NativeEntry.carNotificationRemoved(key)
                }
            }
        }
    }

    fun onRankingUpdate(listener: CarNotificationListener, rankingMap: RankingMap?) {
        val snapshot = synchronized(lock) {
            if (!config.active || activeListener !== listener) {
                return
            }
            config
        }
        scheduleSnapshot(listener, snapshot, rankingMap)
    }

    private fun handlePosted(
        listener: CarNotificationListener,
        posted: StatusBarNotification,
        rankingMap: RankingMap?,
        snapshot: ListenerConfig,
    ) {
        if (!isCurrent(snapshot, listener)) {
            return
        }
        val key = try {
            posted.key
        } catch (_: Exception) {
            warn("ignoring unreadable car notification")
            return
        }
        val payload = try {
            val effectiveRanking = rankingMap ?: listener.currentRanking
            val candidate = filterAndExtractCandidate(listener, posted, effectiveRanking, snapshot)
            candidate?.let { materializePayload(listener, it, snapshot) }
        } catch (_: Exception) {
            warn("ignoring unreadable car notification")
            null
        }
        if (payload == null) {
            removeForwardedIfPresent(snapshot, listener, key)
            return
        }
        synchronized(lock) {
            if (!isCurrentLocked(snapshot, listener)) {
                return
            }
            forwardedKeys.add(payload.key)
            reporting("cannot pass posted car notification to native code") {
                NativeEntry.carNotificationPosted(payload)
            }
        }
    }

    private fun removeForwardedIfPresent(
        snapshot: ListenerConfig,
        listener: CarNotificationListener,
        key: String,
    ) {
        synchronized(lock) {
            if (!isCurrentLocked(snapshot, listener)) {
                return
            }
            if (!forwardedKeys.remove(key)) {
                return
            }
            reporting("cannot remove filtered car notification in native code") {
                NativeEntry.carNotificationRemoved(key)
            }
        }
    }

    private fun scheduleSnapshot(
        listener: CarNotificationListener,
        snapshot: ListenerConfig,
        rankingMap: RankingMap?,
    ) {
        worker.execute {
            publishActiveSnapshot(listener, snapshot, rankingMap)
        }
    }

    private fun publishActiveSnapshot(
        listener: CarNotificationListener,
        snapshot: ListenerConfig,
        rankingMap: RankingMap?,
    ) {
        if (!isCurrent(snapshot, listener)) {
            return
        }
        reporting("cannot sync active car notifications") {
            val active = listener.activeNotifications ?: emptyArray()
            val effectiveRanking = rankingMap ?: listener.currentRanking
            val selected = active
                .mapNotNull { sbn ->
                    try {
                        filterAndExtractCandidate(listener, sbn, effectiveRanking, snapshot)
                    } catch (_: Exception) {
                        warn("ignoring unreadable car notification in snapshot")
                        null
                    }
                }
                .sortedByDescending { it.postedAtMillis }
                .take(snapshot.maxFeedItems)
            if (!isCurrent(snapshot, listener)) {
                return@reporting
            }
            val payloads = selected
                .mapNotNull { candidate ->
                    try {
                        materializePayload(listener, candidate, snapshot)
                    } catch (_: Exception) {
                        warn("ignoring unreadable car notification in snapshot")
                        null
                    }
                }
                .toTypedArray()
            synchronized(lock) {
                if (!isCurrentLocked(snapshot, listener)) {
                    return@reporting
                }
                forwardedKeys.clear()
                for (payload in payloads) {
                    forwardedKeys.add(payload.key)
                }
                NativeEntry.carNotificationsSnapshot(payloads)
            }
        }
    }

    private fun syncLockStateReceiver(context: Context?) {
        synchronized(receiverLock) {
            val shouldRegister = synchronized(lock) {
                config.active && activeListener != null
            }
            if (shouldRegister) {
                if (lockStateReceiverContext == null && context != null) {
                    val appContext = context.applicationContext
                    val filter = IntentFilter().apply {
                        addAction(Intent.ACTION_SCREEN_OFF)
                        addAction(Intent.ACTION_USER_PRESENT)
                    }
                    reporting("cannot register lock state receiver") {
                        appContext.registerReceiver(
                            lockStateReceiver,
                            filter,
                            Context.RECEIVER_NOT_EXPORTED,
                        )
                        lockStateReceiverContext = appContext
                    }
                }
            } else {
                val registered = lockStateReceiverContext ?: return
                lockStateReceiverContext = null
                reporting("cannot unregister lock state receiver") {
                    registered.unregisterReceiver(lockStateReceiver)
                }
            }
        }
    }

    private fun isCurrent(snapshot: ListenerConfig, listener: CarNotificationListener): Boolean =
        synchronized(lock) { isCurrentLocked(snapshot, listener) }

    private fun isCurrentLocked(
        snapshot: ListenerConfig,
        listener: CarNotificationListener,
    ): Boolean = config.active && config.generation == snapshot.generation && activeListener === listener

    private fun componentName(context: Context): ComponentName =
        ComponentName(context.applicationContext, CarNotificationListener::class.java)

    private fun notifyAccessChanged() {
        reporting("cannot report car notification listener access change") {
            NativeEntry.carNotificationAccessChanged()
        }
    }

    private fun filterAndExtractCandidate(
        context: Context,
        sbn: StatusBarNotification,
        rankingMap: RankingMap?,
        snapshot: ListenerConfig,
    ): EligibleNotification? {
        if (sbn.user != Process.myUserHandle()) {
            return null
        }
        if (sbn.packageName == context.packageName) {
            return null
        }
        if (sbn.packageName in snapshot.hiddenPackages) {
            return null
        }
        val notification = sbn.notification
        if (sbn.isOngoing || (notification.flags and SKIPPED_NOTIFICATION_FLAGS) != 0) {
            return null
        }
        if (notification.category in SKIPPED_CATEGORIES) {
            return null
        }
        if (notification.visibility == Notification.VISIBILITY_SECRET) {
            return null
        }
        if (rankingMap == null) {
            return null
        }
        val ranking = Ranking()
        if (!rankingMap.getRanking(sbn.key, ranking)) {
            return null
        }
        if (ranking.hasSensitiveContent() ||
            ranking.lockscreenVisibilityOverride == Notification.VISIBILITY_SECRET ||
            ranking.isSuspended
        ) {
            return null
        }
        var hasFullContent = false
        var title = ""
        var text = ""
        if (snapshot.contentMode == CarNotificationContentMode.FullContent) {
            val textSource = if (isPrivateRedacted(context, notification, ranking)) {
                notification.publicVersion?.takeIf { it.visibility != Notification.VISIBILITY_SECRET }
            } else {
                notification
            }
            val extracted = textSource?.let { extractTextContent(it.extras) }
            if (extracted != null) {
                hasFullContent = true
                title = extracted.first
                text = extracted.second
            }
        }
        return EligibleNotification(
            key = sbn.key,
            packageName = sbn.packageName,
            postedAtMillis = sbn.postTime,
            hasFullContent = hasFullContent,
            title = title,
            text = text,
        )
    }

    private fun isPrivateRedacted(
        context: Context,
        notification: Notification,
        ranking: Ranking,
    ): Boolean {
        if (notification.visibility == Notification.VISIBILITY_PRIVATE ||
            ranking.lockscreenVisibilityOverride == Notification.VISIBILITY_PRIVATE
        ) {
            return true
        }
        val keyguard = context.getSystemService(KeyguardManager::class.java)
        if (keyguard != null && keyguard.isKeyguardLocked) {
            val showOnLockScreen = Settings.Secure.getInt(
                context.contentResolver,
                Settings.Secure.LOCK_SCREEN_SHOW_NOTIFICATIONS,
                0,
            )
            if (showOnLockScreen == 0) {
                return true
            }
            val allowPrivate = Settings.Secure.getInt(
                context.contentResolver,
                Settings.Secure.LOCK_SCREEN_ALLOW_PRIVATE_NOTIFICATIONS,
                0,
            )
            if (allowPrivate == 0) {
                return true
            }
            val devicePolicy = context.getSystemService(DevicePolicyManager::class.java)
            if (devicePolicy != null) {
                val disabledFeatures = devicePolicy.getKeyguardDisabledFeatures(null)
                if ((disabledFeatures and LOCKSCREEN_REDACTING_POLICY_FLAGS) != 0) {
                    return true
                }
            }
        }
        return false
    }

    private fun materializePayload(
        context: Context,
        candidate: EligibleNotification,
        snapshot: ListenerConfig,
    ): CarNotificationPayload {
        val appName = AppIdentity.label(context, candidate.packageName)
        val icon = encodeAppIconCached(
            context,
            candidate.packageName,
            snapshot.maxFeedItems,
            snapshot.maxIconBytes,
        )
        return CarNotificationPayload(
            key = candidate.key,
            packageName = candidate.packageName,
            appName = appName,
            postedAtMillis = candidate.postedAtMillis,
            hasFullContent = candidate.hasFullContent,
            title = candidate.title,
            text = candidate.text,
            iconPng = icon?.bytes,
            iconWidth = icon?.width ?: 0,
            iconHeight = icon?.height ?: 0,
        )
    }

    private fun extractTextContent(extras: Bundle?): Pair<String, String>? {
        if (extras == null) {
            return null
        }
        val message = latestMessagingContent(extras)
        val rawTitle = message?.first
            ?: extras.trimmedText(Notification.EXTRA_TITLE)
            ?: extras.trimmedText(Notification.EXTRA_TITLE_BIG)
            ?: extras.trimmedText(Notification.EXTRA_CONVERSATION_TITLE)
            ?: ""
        val rawText = message?.second
            ?: extras.trimmedText(Notification.EXTRA_BIG_TEXT)
            ?: extras.trimmedText(Notification.EXTRA_TEXT)
            ?: latestTextLine(extras)
            ?: ""
        val boundedTitle = rawTitle.take(MAX_TITLE_CHARS)
        val boundedText = rawText.take(MAX_TEXT_CHARS)
        if (boundedTitle.isEmpty() && boundedText.isEmpty()) {
            return null
        }
        return boundedTitle to boundedText
    }

    private fun latestMessagingContent(extras: Bundle): Pair<String?, String?>? {
        val rawMessages = extras.getParcelableArray(Notification.EXTRA_MESSAGES, Parcelable::class.java)
            ?: return null
        if (rawMessages.isEmpty()) {
            return null
        }
        val messages = Notification.MessagingStyle.Message.getMessagesFromBundleArray(rawMessages)
        val latest = messages.lastOrNull() ?: return null
        val text = latest.text?.toString()?.trim()?.takeIf { it.isNotEmpty() } ?: return null
        val sender = latest.senderPerson?.name?.toString()?.trim()?.takeIf { it.isNotEmpty() }
        val conversation = extras.trimmedText(Notification.EXTRA_CONVERSATION_TITLE)
        val title = when {
            conversation != null && sender != null && conversation != sender -> "$conversation · $sender"
            sender != null -> sender
            else -> conversation
        }
        return title to text
    }

    private fun latestTextLine(extras: Bundle): String? =
        extras.getCharSequenceArray(Notification.EXTRA_TEXT_LINES)
            ?.lastOrNull { !it.isNullOrBlank() }
            ?.toString()
            ?.trim()

    private fun Bundle.trimmedText(key: String): String? =
        getCharSequence(key)?.toString()?.trim()?.takeIf { it.isNotEmpty() }

    private fun clearIconCache() {
        synchronized(iconCacheLock) {
            iconCache.clear()
        }
    }

    private fun encodeAppIconCached(
        context: Context,
        packageName: String,
        maxFeedItems: Int,
        maxIconBytes: Int,
    ): EncodedIcon? {
        if (maxIconBytes <= 0) {
            return null
        }
        val cached = synchronized(iconCacheLock) {
            iconCacheLimit = maxOf(maxFeedItems, 1)
            if (iconCacheMaxBytes != maxIconBytes) {
                iconCache.clear()
                iconCacheMaxBytes = maxIconBytes
            }
            iconCache[packageName]
        }
        if (cached != null) {
            return cached.icon
        }
        val encoded = encodeAppIcon(context, packageName, maxIconBytes)
        val stillActive = synchronized(lock) { config.active }
        if (stillActive) {
            synchronized(iconCacheLock) {
                if (iconCacheMaxBytes == maxIconBytes) {
                    iconCache[packageName] = CachedIcon(encoded)
                }
            }
        }
        return encoded
    }

    private fun encodeAppIcon(
        context: Context,
        packageName: String,
        maxIconBytes: Int,
    ): EncodedIcon? {
        val source = AppIdentity.icon(context, packageName) ?: return null
        val width = source.width
        val height = source.height
        if (width <= 0 || height <= 0) {
            source.recycle()
            return null
        }
        val longer = maxOf(width, height)
        val targetWidth = if (longer <= MAX_ICON_SIDE) width else maxOf(1, (width.toLong() * MAX_ICON_SIDE / longer).toInt())
        val targetHeight = if (longer <= MAX_ICON_SIDE) height else maxOf(1, (height.toLong() * MAX_ICON_SIDE / longer).toInt())
        val bitmap = if (targetWidth == width && targetHeight == height) {
            source
        } else {
            Bitmap.createScaledBitmap(source, targetWidth, targetHeight, true).also {
                source.recycle()
            }
        }
        return try {
            val stream = ByteArrayOutputStream()
            if (!bitmap.compress(Bitmap.CompressFormat.PNG, PNG_QUALITY, stream)) {
                return null
            }
            val bytes = stream.toByteArray()
            if (bytes.isEmpty() || bytes.size > maxIconBytes) {
                null
            } else {
                EncodedIcon(bytes, bitmap.width, bitmap.height)
            }
        } finally {
            bitmap.recycle()
        }
    }

    private inline fun reporting(message: String, call: () -> Unit) {
        try {
            call()
        } catch (failure: Exception) {
            warn(message, failure)
        }
    }
}

private class CachedIcon(val icon: EncodedIcon?)

private class EncodedIcon(
    val bytes: ByteArray,
    val width: Int,
    val height: Int,
)
