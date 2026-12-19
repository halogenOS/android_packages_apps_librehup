// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

@JvmInline
internal value class TargetId(val value: Long)

internal class TargetIds {
    private var last = 0L

    fun take() = TargetId(++last)
}

internal fun interface Tap {
    fun tap()
}

internal fun interface Toggle {
    fun toggle(checked: Boolean)
}

internal class ScreenTargets {
    val taps = HashMap<TargetId, Tap>()
    val toggles = HashMap<TargetId, Toggle>()
    var panMode: PanModeDelegate? = null
    var contentRefresh: OnContentRefreshDelegate? = null
    var tabs: TabCallbackDelegate? = null
    var search: SearchCallbackDelegate? = null
    var signIn: InputCallbackDelegate? = null
    var keypad: TelephoneKeypadCallbackDelegate? = null
    var phoneNumber: InputCallbackDelegate? = null
}

internal class TemplatedAppJsonContext(
    val ids: TargetIds,
    val targets: ScreenTargets,
    val images: ImageUse,
    val texts: TemplatedAppTexts,
    val done: TemplatedAppReply,
    val sectionItems: SectionItems,
)
