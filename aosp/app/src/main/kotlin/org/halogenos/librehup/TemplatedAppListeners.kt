// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

private enum class ClickMethod(override val id: Int) : TemplatedAppMethod { Click(1) }

private enum class CheckedChangeMethod(override val id: Int) : TemplatedAppMethod { CheckedChange(1) }

private enum class SelectedMethod(override val id: Int) : TemplatedAppMethod { Selected(1) }

private enum class ContentRefreshMethod(override val id: Int) : TemplatedAppMethod { RefreshRequested(1) }

private enum class SearchMethod(override val id: Int) : TemplatedAppMethod {
    TextChanged(1),
    Submitted(2),
}

private enum class InputMethod(override val id: Int) : TemplatedAppMethod {
    TextChanged(1),
    Submitted(2),
}

private enum class TabMethod(override val id: Int) : TemplatedAppMethod { TabSelected(1) }

private enum class AlertMethod(override val id: Int) : TemplatedAppMethod {
    Cancelled(1),
    Dismissed(2),
}

private enum class PanModeMethod(override val id: Int) : TemplatedAppMethod { PanModeChanged(1) }

private enum class KeypadMethod(override val id: Int) : TemplatedAppMethod {
    KeyLongPress(1),
    KeyDown(2),
    KeyUp(3),
}

private enum class RemoteListMethod(override val id: Int) : TemplatedAppMethod { RequestItemRange(1) }

internal class OnClickDelegate(private val listener: TemplatedAppRemote) {
    fun sendClick(done: TemplatedAppReply) = listener.call(ClickMethod.Click) { writeReply(done) }

    companion object : TemplatedProtocolClass<OnClickDelegate>("androidx.car.app.model.OnClickDelegateImpl") {
        override fun TemplatedFields.read() =
            OnClickDelegate(requiredRemote("mListener", TemplatedAppInterface.OnClickListener))
    }
}

internal class OnCheckedChangeDelegate(private val listener: TemplatedAppRemote) {
    fun sendCheckedChange(checked: Boolean, done: TemplatedAppReply) =
        listener.call(CheckedChangeMethod.CheckedChange) {
            writeFlag(checked)
            writeReply(done)
        }

    companion object :
        TemplatedProtocolClass<OnCheckedChangeDelegate>("androidx.car.app.model.OnCheckedChangeDelegateImpl") {
        override fun TemplatedFields.read() =
            OnCheckedChangeDelegate(requiredRemote("mStub", TemplatedAppInterface.OnCheckedChangeListener))
    }
}

internal class OnSelectedDelegate(private val listener: TemplatedAppRemote) {
    fun sendSelected(index: Int, done: TemplatedAppReply) =
        listener.call(SelectedMethod.Selected) {
            writeInt(index)
            writeReply(done)
        }

    companion object : TemplatedProtocolClass<OnSelectedDelegate>("androidx.car.app.model.OnSelectedDelegateImpl") {
        override fun TemplatedFields.read() =
            OnSelectedDelegate(requiredRemote("mStub", TemplatedAppInterface.OnSelectedListener))
    }
}

internal class OnContentRefreshDelegate(private val listener: TemplatedAppRemote) {
    fun sendContentRefreshRequested(done: TemplatedAppReply) =
        listener.call(ContentRefreshMethod.RefreshRequested) { writeReply(done) }

    companion object :
        TemplatedProtocolClass<OnContentRefreshDelegate>("androidx.car.app.model.OnContentRefreshDelegateImpl") {
        override fun TemplatedFields.read() =
            OnContentRefreshDelegate(requiredRemote("mListener", TemplatedAppInterface.OnContentRefreshListener))
    }
}

private fun TemplatedAppRemote.sendText(method: TemplatedAppMethod, text: String, done: TemplatedAppReply) =
    call(method) {
        writeString(text)
        writeReply(done)
    }

internal class SearchCallbackDelegate(private val listener: TemplatedAppRemote) {
    fun sendSearchTextChanged(text: String, done: TemplatedAppReply) =
        listener.sendText(SearchMethod.TextChanged, text, done)

    fun sendSearchSubmitted(text: String, done: TemplatedAppReply) =
        listener.sendText(SearchMethod.Submitted, text, done)

    companion object :
        TemplatedProtocolClass<SearchCallbackDelegate>("androidx.car.app.model.SearchCallbackDelegateImpl") {
        override fun TemplatedFields.read() =
            SearchCallbackDelegate(requiredRemote("mStubCallback", TemplatedAppInterface.SearchCallback))
    }
}

internal class InputCallbackDelegate(private val listener: TemplatedAppRemote) {
    fun sendInputTextChanged(text: String, done: TemplatedAppReply) =
        listener.sendText(InputMethod.TextChanged, text, done)

    fun sendInputSubmitted(text: String, done: TemplatedAppReply) = listener.sendText(InputMethod.Submitted, text, done)

    companion object :
        TemplatedProtocolClass<InputCallbackDelegate>("androidx.car.app.model.InputCallbackDelegateImpl") {
        override fun TemplatedFields.read() =
            InputCallbackDelegate(requiredRemote("mCallback", TemplatedAppInterface.InputCallback))
    }
}

internal class TabCallbackDelegate(private val listener: TemplatedAppRemote) {
    fun sendTabSelected(contentId: String, done: TemplatedAppReply) =
        listener.sendText(TabMethod.TabSelected, contentId, done)

    companion object : TemplatedProtocolClass<TabCallbackDelegate>("androidx.car.app.model.TabCallbackDelegateImpl") {
        override fun TemplatedFields.read() =
            TabCallbackDelegate(requiredRemote("mStubCallback", TemplatedAppInterface.TabCallback))
    }
}

internal enum class AlertCancelReason(val code: Int) {
    TimedOut(1),
    UserAction(2),
}

internal class AlertCallbackDelegate(private val listener: TemplatedAppRemote) {
    fun sendCancel(reason: AlertCancelReason, done: TemplatedAppReply) =
        listener.call(AlertMethod.Cancelled) {
            writeInt(reason.code)
            writeReply(done)
        }

    fun sendDismiss(done: TemplatedAppReply) = listener.call(AlertMethod.Dismissed) { writeReply(done) }

    companion object :
        TemplatedProtocolClass<AlertCallbackDelegate>("androidx.car.app.model.AlertCallbackDelegateImpl") {
        override fun TemplatedFields.read() =
            AlertCallbackDelegate(requiredRemote("mCallback", TemplatedAppInterface.AlertCallback))
    }
}

internal class PanModeDelegate(private val listener: TemplatedAppRemote) {
    fun sendPanModeChanged(panning: Boolean, done: TemplatedAppReply) =
        listener.call(PanModeMethod.PanModeChanged) {
            writeFlag(panning)
            writeReply(done)
        }

    companion object :
        TemplatedProtocolClass<PanModeDelegate>("androidx.car.app.navigation.model.PanModeDelegateImpl") {
        override fun TemplatedFields.read() =
            PanModeDelegate(requiredRemote("mStub", TemplatedAppInterface.PanModeListener))
    }
}

internal class TelephoneKeypadCallbackDelegate(private val listener: TemplatedAppRemote) {
    private fun sendKey(method: KeypadMethod, key: Int, done: TemplatedAppReply) =
        listener.call(method) {
            writeInt(key)
            writeReply(done)
        }

    fun sendKeyDown(key: Int, done: TemplatedAppReply) = sendKey(KeypadMethod.KeyDown, key, done)

    fun sendKeyUp(key: Int, done: TemplatedAppReply) = sendKey(KeypadMethod.KeyUp, key, done)

    companion object : TemplatedProtocolClass<TelephoneKeypadCallbackDelegate>(
        "androidx.car.app.dialer.TelephoneKeypadCallbackDelegateImpl",
    ) {
        override fun TemplatedFields.read() =
            TelephoneKeypadCallbackDelegate(requiredRemote("mBinder", TemplatedAppInterface.TelephoneKeypadCallback))
    }
}

internal class RemoteItemList(val size: Int, private val list: TemplatedAppRemote?) {
    fun requestItemRange(start: Int, end: Int, done: TemplatedAppReply) {
        val remote = requireNotNull(list) { "The templated app sent a list of $size items without a way to load them" }
        remote.call(RemoteListMethod.RequestItemRange) {
            writeInt(start)
            writeInt(end)
            writeReply(done)
        }
    }

    companion object : TemplatedProtocolClass<RemoteItemList>("androidx.car.app.serialization.ListDelegateImpl") {
        val Empty = RemoteItemList(size = 0, list = null)

        override fun TemplatedFields.read() =
            RemoteItemList(size = int("_size", absent = -1), list = remote("mStub", TemplatedAppInterface.RemoteList))
    }
}
