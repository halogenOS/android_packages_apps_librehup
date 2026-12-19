// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.inputmethodservice.InputMethodService
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.Display
import android.view.View
import android.view.WindowManager
import android.view.autofill.AutofillId
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.SurroundingText

internal class EditorField(
    @JvmField val token: Long,
    @JvmField val inputType: Int,
    @JvmField val imeOptions: Int,
    @JvmField val protected: Boolean,
    @JvmField val text: String?,
    @JvmField val selectionStart: Int,
    @JvmField val selectionEnd: Int,
)

class HostedInputMethod : InputMethodService() {
    private class ShownField(val display: Int, val token: Long, val autofillId: AutofillId?) {
        fun isField(display: Int, token: Long) = this.display == display && this.token == token

        fun continuesIn(display: Int, autofillId: AutofillId?) =
            this.display == display && autofillId != null && this.autofillId == autofillId
    }

    private class WaitingField(val token: Long, val editor: EditorInfo)

    private var shown: ShownField? = null
    private var waiting: WaitingField? = null

    override fun onCreate() {
        super.onCreate()
        window?.window?.run {
            isNavigationBarContrastEnforced = false
            attributes = attributes.apply { setFitInsetsTypes(0) }
            addFlags(WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE)
        }
        running = this
    }

    override fun onDestroy() {
        if (running === this) {
            running = null
        }
        super.onDestroy()
    }

    override fun onEvaluateFullscreenMode() = false

    override fun onEvaluateInputViewShown() = true

    override fun onCreateInputView(): View = View(this)

    override fun onComputeInsets(outInsets: Insets) {
        val bottom = window?.window?.decorView?.height ?: 0
        outInsets.contentTopInsets = bottom
        outInsets.visibleTopInsets = bottom
        outInsets.touchableInsets = Insets.TOUCHABLE_INSETS_REGION
        outInsets.touchableRegion.setEmpty()
    }

    override fun onStartInputView(editor: EditorInfo?, restarting: Boolean) {
        super.onStartInputView(editor, restarting)
        if (editor == null) {
            info("the input view starts without an editor")
            clearShownField()
            return
        }
        val displayId = display.displayId
        val token = shown?.takeIf { restarting && it.continuesIn(displayId, editor.autofillId) }?.token ?: nextToken++
        info("the input view starts for ${editor.packageName} on display $displayId (restarting=$restarting)")
        if (displayId != Display.DEFAULT_DISPLAY) {
            waiting = null
            show(ShownField(displayId, token, editor.autofillId), editor)
            return
        }
        waitForHostedDisplay(WaitingField(token, editor))
    }

    override fun onUpdateSelection(
        oldSelStart: Int,
        oldSelEnd: Int,
        newSelStart: Int,
        newSelEnd: Int,
        candidatesStart: Int,
        candidatesEnd: Int,
    ) {
        super.onUpdateSelection(oldSelStart, oldSelEnd, newSelStart, newSelEnd, candidatesStart, candidatesEnd)
        val editor = currentInputEditorInfo ?: return
        val field = shown ?: return
        report(field, editor, ::readSurroundingText)
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        super.onFinishInputView(finishingInput)
        info("the input view of display ${display.displayId} finishes")
        clearShownField()
    }

    override fun onFinishInput() {
        super.onFinishInput()
        info("the input of display ${display.displayId} finishes")
        clearShownField()
    }

    override fun onUnbindInput() {
        super.onUnbindInput()
        info("the input of display ${display.displayId} unbinds")
        clearShownField()
    }

    private fun waitForHostedDisplay(field: WaitingField, attempt: Int = 0) {
        waiting = field
        mainThread.postDelayed({
            if (waiting !== field) return@postDelayed
            val displayId = display.displayId
            if (displayId != Display.DEFAULT_DISPLAY) {
                waiting = null
                show(ShownField(displayId, field.token, field.editor.autofillId), field.editor)
            } else if (attempt + 1 < DISPLAY_MOVE_ATTEMPTS) {
                waitForHostedDisplay(field, attempt + 1)
            } else {
                waiting = null
                warn("the input method stayed on the default display, so the field of ${field.editor.packageName} is not shown")
            }
        }, if (attempt == 0) 0L else DISPLAY_MOVE_INTERVAL_MS)
    }

    private fun show(field: ShownField, editor: EditorInfo) {
        info("the field ${field.token} of ${editor.packageName} shows on display ${field.display}")
        shown?.takeIf { it.display != field.display }?.let { HostedInputMethodNative.fieldHidden(it.display) }
        shown = field
        report(field, editor) {
            editor.getInitialSurroundingText(TEXT_ON_EACH_SIDE, TEXT_ON_EACH_SIDE, 0) ?: readSurroundingText()
        }
    }

    private fun clearShownField() {
        waiting = null
        val previous = shown ?: return
        info("the field ${previous.token} hides on display ${previous.display}")
        shown = null
        HostedInputMethodNative.fieldHidden(previous.display)
    }

    private inline fun report(field: ShownField, editor: EditorInfo, around: () -> SurroundingText?) {
        val protected = editor.isProtected
        val text = if (protected) null else around()
        HostedInputMethodNative.fieldShown(
            field.display,
            EditorField(
                token = field.token,
                inputType = editor.inputType,
                imeOptions = editor.imeOptions,
                protected = protected,
                text = text?.text?.withLoneSurrogatesReplaced(),
                selectionStart = text?.selectionStart ?: 0,
                selectionEnd = text?.selectionEnd ?: 0,
            ),
        )
    }

    private fun readSurroundingText(): SurroundingText? =
        currentInputConnection?.getSurroundingText(TEXT_ON_EACH_SIDE, TEXT_ON_EACH_SIDE, 0)

    private fun commit(text: String) {
        currentInputConnection?.commitText(text, CURSOR_AFTER_TEXT)
    }

    private fun performAction(action: Int) {
        val custom = currentInputEditorInfo?.takeIf { it.actionLabel != null && it.actionId != 0 }?.actionId
        currentInputConnection?.performEditorAction(custom ?: action)
    }

    companion object {
        private var running: HostedInputMethod? = null
        private var nextToken = 1L
        private val mainThread = Handler(Looper.getMainLooper())

        @JvmStatic
        fun commitText(display: Int, field: Long, text: String) = edit(display, field) { commit(text) }

        @JvmStatic
        fun pressKey(display: Int, field: Long, keyCode: Int) =
            edit(display, field) { sendDownUpKeyEvents(keyCode) }

        @JvmStatic
        fun performEditorAction(display: Int, field: Long, action: Int) =
            edit(display, field) { performAction(action) }

        @JvmStatic
        fun hide(display: Int, field: Long) = edit(display, field) { requestHideSelf(0) }

        private fun edit(display: Int, field: Long, edit: HostedInputMethod.() -> Unit) {
            mainThread.post {
                running?.takeIf { it.shown?.isField(display, field) == true }?.edit()
            }
        }
    }
}

private const val TEXT_ON_EACH_SIDE = 1024

private const val DISPLAY_MOVE_ATTEMPTS = 20

private const val DISPLAY_MOVE_INTERVAL_MS = 50L

private const val CURSOR_AFTER_TEXT = 1

private const val REPLACEMENT_CHARACTER = '\uFFFD'

private fun CharSequence.withLoneSurrogatesReplaced(): String =
    String(CharArray(length) { if (isLoneSurrogateAt(it)) REPLACEMENT_CHARACTER else this[it] })

private fun CharSequence.isLoneSurrogateAt(index: Int): Boolean {
    val char = this[index]
    return when {
        char.isHighSurrogate() -> index + 1 >= length || !this[index + 1].isLowSurrogate()
        char.isLowSurrogate() -> index == 0 || !this[index - 1].isHighSurrogate()
        else -> false
    }
}

private val TEXT_PASSWORDS = setOf(
    InputType.TYPE_TEXT_VARIATION_PASSWORD,
    InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
    InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
)

private val EditorInfo.isProtected: Boolean
    get() {
        val variation = inputType and InputType.TYPE_MASK_VARIATION
        return when (inputType and InputType.TYPE_MASK_CLASS) {
            InputType.TYPE_CLASS_TEXT -> variation in TEXT_PASSWORDS
            InputType.TYPE_CLASS_NUMBER -> variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD
            else -> false
        }
    }

private object HostedInputMethodNative {
    external fun fieldShown(display: Int, field: EditorField)

    external fun fieldHidden(display: Int)
}
