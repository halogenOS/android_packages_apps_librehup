// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.text.Editable
import android.text.TextUtils
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.view.inputmethod.SurroundingText
import android.view.inputmethod.TextAttribute
import android.view.inputmethod.TextSnapshot
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher

private const val SNAPSHOT_SURROUNDING_LIMIT = 1024

internal enum class SurfaceKind {
    MAIN,
    SETTINGS,
}

internal class DeviceSurface(
    context: Context,
    private val kind: SurfaceKind = SurfaceKind.MAIN,
) : SurfaceView(context), SurfaceHolder.Callback {
    private var handlesBack = false
    private var backDispatcher: OnBackInvokedDispatcher? = null
    private var handlingBackKey = false
    private val backCallback = OnBackInvokedCallback {
        NativeEntry.deviceBackPressed(this)
    }

    init {
        holder.addCallback(this)
        isFocusable = true
        isFocusableInTouchMode = true
        setOnApplyWindowInsetsListener { _, insets ->
            NativeEntry.deviceSurfaceChanged(this)
            insets
        }
    }

    fun setHandlesBack(enabled: Boolean) {
        if (handlesBack == enabled) return
        handlesBack = enabled
        if (!enabled) {
            handlingBackKey = false
        }
        syncBackCallback()
    }

    fun openSettings() {
        val host = context as? Activity
        if (host == null || host.isFinishing || host.isDestroyed) {
            warn("cannot open settings because host activity is unavailable")
            return
        }
        val intent = Intent(host, SettingsActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
        host.startActivity(intent)
    }

    fun closeHostActivity() {
        val host = context as? Activity
        if (host == null) {
            warn("cannot close host activity because view context is not an Activity")
            return
        }
        host.finish()
    }

    fun updateExtractedText(token: Int, extracted: ExtractedText) {
        context.getSystemService(InputMethodManager::class.java)
            ?.updateExtractedText(this, token, extracted)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        when (kind) {
            SurfaceKind.MAIN -> NativeEntry.deviceSurfaceCreated(this, holder.surface)
            SurfaceKind.SETTINGS -> NativeEntry.settingsSurfaceCreated(this, holder.surface)
        }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        NativeEntry.deviceSurfaceChanged(this)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        NativeEntry.deviceSurfaceDestroyed(this)
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        syncBackCallback()
    }

    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        handlingBackKey = false
        unregisterBackCallback()
        NativeEntry.deviceViewDetached(this)
    }

    override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
        super.onWindowFocusChanged(hasWindowFocus)
        NativeEntry.deviceFocusChanged(this, hasWindowFocus)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN && !hasFocus()) {
            requestFocus()
        }
        NativeEntry.deviceTouched(this, event)
        return true
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (handlesBack && isBackKey(keyCode)) {
            if (event.repeatCount == 0) {
                handlingBackKey = true
            }
            return true
        }
        return NativeEntry.deviceKey(this, event) || super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        if (handlingBackKey && isBackKey(keyCode)) {
            handlingBackKey = false
            if (!event.isCanceled) {
                NativeEntry.deviceBackPressed(this)
            }
            return true
        }
        return NativeEntry.deviceKey(this, event) || super.onKeyUp(keyCode, event)
    }

    override fun onCheckIsTextEditor(): Boolean = NativeEntry.deviceHasTextEditor(this)

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? {
        val connection = NativeEntry.deviceCreateInputConnection(this, outAttrs)
        return if (connection == 0L) null else DeviceInputConnection(this, connection)
    }

    private fun isBackKey(keyCode: Int): Boolean =
        keyCode == KeyEvent.KEYCODE_BACK || keyCode == KeyEvent.KEYCODE_ESCAPE

    private fun syncBackCallback() {
        if (!handlesBack || !isAttachedToWindow) {
            unregisterBackCallback()
            return
        }
        val dispatcher = findOnBackInvokedDispatcher() ?: return
        if (backDispatcher !== dispatcher) {
            unregisterBackCallback()
            dispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                backCallback,
            )
            backDispatcher = dispatcher
        }
    }

    private fun unregisterBackCallback() {
        backDispatcher?.unregisterOnBackInvokedCallback(backCallback)
        backDispatcher = null
    }
}

private class DeviceInputConnection(
    private val view: DeviceSurface,
    private val token: Long,
) : BaseInputConnection(view, true) {
    override fun getEditable(): Editable? = null

    override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean =
        text != null && NativeEntry.deviceInputCommitText(token, text, newCursorPosition)

    override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean =
        text != null && NativeEntry.deviceInputSetComposingText(token, text, newCursorPosition)

    override fun setComposingRegion(start: Int, end: Int): Boolean =
        NativeEntry.deviceInputSetComposingRegion(token, start, end)

    override fun finishComposingText(): Boolean =
        NativeEntry.deviceInputFinishComposingText(token)

    override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean =
        NativeEntry.deviceInputDeleteSurrounding(token, beforeLength, afterLength)

    override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int): Boolean =
        NativeEntry.deviceInputDeleteSurroundingInCodePoints(token, beforeLength, afterLength)

    override fun setSelection(start: Int, end: Int): Boolean =
        NativeEntry.deviceInputSetSelection(token, start, end)

    override fun replaceText(
        start: Int,
        end: Int,
        text: CharSequence,
        newCursorPosition: Int,
        textAttribute: TextAttribute?,
    ): Boolean {
        if (start < 0 || end < 0) return false
        val rangeStart = minOf(start, end)
        val rangeEnd = maxOf(start, end)
        beginBatchEdit()
        val replaced = finishComposingText() && setSelection(rangeStart, rangeEnd) &&
            commitText(text, newCursorPosition)
        endBatchEdit()
        return replaced
    }

    override fun performEditorAction(editorAction: Int): Boolean =
        NativeEntry.deviceInputPerformEditorAction(token, editorAction)

    override fun beginBatchEdit(): Boolean = NativeEntry.deviceInputBeginBatchEdit(token)

    override fun endBatchEdit(): Boolean = NativeEntry.deviceInputEndBatchEdit(token)

    override fun requestCursorUpdates(cursorUpdateMode: Int): Boolean =
        NativeEntry.deviceInputRequestCursorUpdates(token, cursorUpdateMode)

    override fun requestCursorUpdates(cursorUpdateMode: Int, cursorUpdateFilter: Int): Boolean =
        requestCursorUpdates(cursorUpdateMode or cursorUpdateFilter)

    override fun getTextBeforeCursor(n: Int, flags: Int): CharSequence? =
        NativeEntry.deviceInputGetTextBeforeCursor(token, n)

    override fun getTextAfterCursor(n: Int, flags: Int): CharSequence? =
        NativeEntry.deviceInputGetTextAfterCursor(token, n)

    override fun getSelectedText(flags: Int): CharSequence? =
        NativeEntry.deviceInputGetSelectedText(token)

    override fun getSurroundingText(
        beforeLength: Int,
        afterLength: Int,
        flags: Int,
    ): SurroundingText? = NativeEntry.deviceInputGetSurroundingText(token, beforeLength, afterLength)

    override fun getExtractedText(request: ExtractedTextRequest?, flags: Int): ExtractedText? {
        val monitor = request != null && (flags and InputConnection.GET_EXTRACTED_TEXT_MONITOR) != 0
        val requestToken = request?.token ?: 0
        return NativeEntry.deviceInputGetExtractedText(token, monitor, requestToken)
    }

    override fun getCursorCapsMode(reqModes: Int): Int =
        NativeEntry.deviceInputGetCursorCapsMode(token, reqModes)

    override fun takeSnapshot(): TextSnapshot? {
        val capsModes = TextUtils.CAP_MODE_CHARACTERS or
            TextUtils.CAP_MODE_WORDS or
            TextUtils.CAP_MODE_SENTENCES
        return NativeEntry.deviceInputTakeSnapshot(
            token,
            SNAPSHOT_SURROUNDING_LIMIT,
            SNAPSHOT_SURROUNDING_LIMIT,
            capsModes,
        )
    }

    override fun sendKeyEvent(event: KeyEvent): Boolean = NativeEntry.deviceKey(view, event)

    override fun closeConnection() {
        super.closeConnection()
        NativeEntry.deviceInputCloseConnection(token)
    }
}
