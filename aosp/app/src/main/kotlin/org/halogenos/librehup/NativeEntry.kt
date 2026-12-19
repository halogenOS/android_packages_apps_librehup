// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.MediaMetadata
import android.media.session.PlaybackState
import android.os.SharedMemory
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.Surface
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.SurroundingText
import android.view.inputmethod.TextSnapshot
import org.halogenos.librehup.projected.contract.AudioFormatParcel
import org.halogenos.librehup.projected.contract.TextFieldParcel
import org.halogenos.librehup.projected.contract.TrackParcel

internal object NativeEntry {
    external fun launcherCreated()

    external fun launcherStarted()

    external fun launcherResumed()

    external fun launcherDestroyed()

    external fun setSafeMode(enabled: Boolean)

    external fun serviceHostCreated(context: Context)

    external fun serviceStarted()

    external fun serviceStartFailed(failure: Throwable?)

    external fun wirelessHostCreated(context: Context)

    external fun permissionHostCreated(activity: Activity)

    external fun permissionActivityDestroyed(activity: Activity)

    external fun permissionsAnswered(
        activity: Activity,
        requestCode: Int,
        permissions: Array<out String>,
        grants: BooleanArray,
    )

    external fun permissionPromptFailed(requestCode: Int, failure: Throwable)

    external fun captureConsentOpened(screen: CaptureConsent)

    external fun captureConsentGiven(resultCode: Int, data: Intent)

    external fun captureConsentDeclined()

    external fun captureConsentFailed(failure: Throwable)

    external fun captureConsentClosed(screen: CaptureConsent)

    external fun usbAccessoryOpened(descriptor: Int)

    external fun usbDetached()

    external fun usbHostOnly()

    external fun usbVehicleApproved()

    external fun usbVehicleNeedsApproval()

    external fun usbVehicleApprovalRefused()

    external fun usbVehiclePresent(
        manufacturer: String,
        model: String,
        description: String?,
        version: String?,
        serial: String?,
    )

    external fun usbVehicleAttached(
        manufacturer: String,
        model: String,
        description: String?,
        version: String?,
        serial: String?,
        approved: Boolean,
    )

    external fun usbVehicleApprovedByUser(
        manufacturer: String,
        model: String,
        description: String?,
        version: String?,
        serial: String?,
    )

    external fun deviceLockStateChanged(locked: Boolean)

    external fun vehicleLinkUp(address: String)

    external fun vehicleLinkDown(address: String)

    external fun vehicleLinkEncrypted(address: String)

    external fun vehicleAudioProfileChanged(address: String, profile: Int, state: Int)

    external fun vehicleAudioProfilePresent(address: String, profile: Int)

    external fun bondsChanged()

    external fun bluetoothTurnedOn()

    external fun bluetoothTurnedOff()

    external fun wifiTurnedOn()

    external fun wifiTurnedOff()

    external fun usbAccessoryUnavailable()

    external fun usbAccessoryOpenFailed(failure: Throwable)

    external fun deviceSurfaceCreated(view: View, surface: Surface)

    external fun settingsSurfaceCreated(view: View, surface: Surface)

    external fun deviceSurfaceChanged(view: View)

    external fun deviceSurfaceDestroyed(view: View)

    external fun deviceViewDetached(view: View)

    external fun deviceTouched(view: View, event: MotionEvent)

    external fun deviceBackPressed(view: View)

    external fun deviceKey(view: View, event: KeyEvent): Boolean

    external fun deviceFocusChanged(view: View, focused: Boolean)

    external fun deviceHasTextEditor(view: View): Boolean

    external fun deviceCreateInputConnection(view: View, info: EditorInfo): Long

    external fun deviceInputCommitText(token: Long, text: CharSequence, newCursor: Int): Boolean

    external fun deviceInputSetComposingText(token: Long, text: CharSequence, newCursor: Int): Boolean

    external fun deviceInputSetComposingRegion(token: Long, start: Int, end: Int): Boolean

    external fun deviceInputFinishComposingText(token: Long): Boolean

    external fun deviceInputDeleteSurrounding(token: Long, before: Int, after: Int): Boolean

    external fun deviceInputDeleteSurroundingInCodePoints(token: Long, before: Int, after: Int): Boolean

    external fun deviceInputSetSelection(token: Long, start: Int, end: Int): Boolean

    external fun deviceInputPerformEditorAction(token: Long, action: Int): Boolean

    external fun deviceInputBeginBatchEdit(token: Long): Boolean

    external fun deviceInputEndBatchEdit(token: Long): Boolean

    external fun deviceInputRequestCursorUpdates(token: Long, mode: Int): Boolean

    external fun deviceInputGetSurroundingText(token: Long, before: Int, after: Int): SurroundingText?

    external fun deviceInputGetTextBeforeCursor(token: Long, length: Int): CharSequence?

    external fun deviceInputGetTextAfterCursor(token: Long, length: Int): CharSequence?

    external fun deviceInputGetSelectedText(token: Long): CharSequence?

    external fun deviceInputGetExtractedText(token: Long, monitor: Boolean, requestToken: Int): ExtractedText?

    external fun deviceInputGetCursorCapsMode(token: Long, reqModes: Int): Int

    external fun deviceInputTakeSnapshot(token: Long, before: Int, after: Int, capsModes: Int): TextSnapshot?

    external fun deviceInputCloseConnection(token: Long)

    external fun hostedAppsListed(services: Array<ServiceInfo>, packageManager: PackageManager)

    external fun hostedAppsChanged(packageName: String)

    external fun hostedAppConnected(binding: Long, version: Int)

    external fun hostedAppAttached(binding: Long, trackOffered: Boolean)

    external fun hostedAppDisconnected(binding: Long)

    external fun hostedAppDied(binding: Long)

    external fun hostedAppNoBinder(binding: Long)

    external fun hostedAppBindDenied(binding: Long)

    external fun hostedAppCallFailed(binding: Long, failure: Throwable)

    external fun hostedAppTrack(binding: Long, track: TrackParcel)

    external fun hostedAppSessionHanded(binding: Long, follower: Long, session: Long)

    external fun hostedAppSessionWithdrawn(binding: Long, follower: Long)

    external fun hostedAppCards(binding: Long, names: Array<String>)

    external fun hostedAppCardSize(binding: Long, window: Int, width: Float, height: Float)

    external fun hostedAppOpenApp(binding: Long, app: String)

    external fun hostedAppOpenPage(binding: Long, window: Int, page: String)

    external fun hostedAppShowLauncher(binding: Long)

    external fun hostedAppRequestClose(binding: Long, window: Int)

    external fun hostedAppHandlesBack(binding: Long, window: Int, handles: Boolean)

    external fun hostedAppPassthrough(binding: Long, window: Int, passthrough: Boolean)

    external fun hostedAppBack(binding: Long, window: Int, taken: Boolean)

    external fun hostedAppTextField(binding: Long, window: Int, field: TextFieldParcel?)

    external fun hostedAudioOpen(binding: Long, format: AudioFormatParcel, canBackground: Boolean): StreamOpening

    external fun hostedAudioMemory(stream: Long, memory: SharedMemory)

    external fun hostedAudioPlay(stream: Long)

    external fun hostedAudioPause(stream: Long)

    external fun hostedAudioChangeFormat(stream: Long, position: Long, format: AudioFormatParcel)

    external fun hostedAudioFlush(stream: Long): Long

    external fun hostedAudioEnd(stream: Long, position: Long)

    external fun hostedAudioClose(stream: Long)

    external fun hostedAudioCollectRings(stream: Long)

    external fun mediaSessionFollowed(context: Context, follower: Long, session: Long, packageName: String, tag: String)

    external fun mediaSessionMetadataChanged(follower: Long, session: Long, metadata: MediaMetadata?)

    external fun mediaSessionPlaybackChanged(follower: Long, session: Long, state: PlaybackState?)

    external fun mediaSessionEnded(follower: Long, session: Long)

    external fun sessionAccessChanged()

    external fun carNotificationAccessChanged()

    external fun carNotificationListenerConnected()

    external fun carNotificationListenerDisconnected()

    external fun carNotificationsSnapshot(notifications: Array<CarNotificationPayload>)

    external fun carNotificationPosted(notification: CarNotificationPayload)

    external fun carNotificationRemoved(key: String)

    external fun systemLookChanged()

    external fun launcherThemedIconsChanged()

    external fun deviceSignalChanged(level: Int)

    external fun deviceNetworkTypeChanged(networkType: Int, overrideNetworkType: Int)

    external fun deviceBatteryChanged(level: Int, scale: Int, pluggedIn: Boolean)

    external fun templatedAppsListed(host: Long, json: String)

    external fun templatedAppsChanged(host: Long, packageName: String)

    external fun templatedAppImage(host: Long, key: Long, png: ByteArray, width: Int, height: Int)

    external fun templatedAppImagesDropped(host: Long, keys: LongArray)

    external fun templatedAppHandshook(host: Long, token: Long, apiLevel: Int)

    external fun templatedAppRefused(host: Long, token: Long)

    external fun templatedAppDisconnected(host: Long, token: Long)

    external fun templatedAppBindingDied(host: Long, token: Long)

    external fun templatedAppNoBinder(host: Long, token: Long)

    external fun templatedAppBindRefused(host: Long, token: Long)

    external fun templatedAppFinished(host: Long, token: Long)

    external fun templatedAppNavigationStarted(host: Long, token: Long)

    external fun templatedAppNavigationEnded(host: Long, token: Long)

    external fun templatedAppToastEnded(host: Long, token: Long)

    external fun templatedAppMapWanted(host: Long, token: Long)

    external fun templatedAppMapDropped(host: Long, token: Long)

    external fun templatedAppScreen(host: Long, token: Long, json: String)

    external fun templatedAppTrip(host: Long, token: Long, json: String)

    external fun templatedAppAlert(host: Long, token: Long, json: String)

    external fun templatedAppSuggestions(host: Long, token: Long, json: String)

    external fun templatedAppNavigateRequested(host: Long, token: Long, request: Long)

    external fun templatedAppCallRequested(host: Long, token: Long, request: Long)

    external fun templatedAppOpenSelfRequested(host: Long, token: Long, request: Long)

    external fun templatedAppAlertDismissed(host: Long, token: Long, alert: Int)

    external fun templatedAppToast(host: Long, token: Long, text: String, long: Boolean)

    external fun templatedAppCallFailed(host: Long, token: Long, failure: Throwable)

    external fun dumpProcessThreads(): String
}
