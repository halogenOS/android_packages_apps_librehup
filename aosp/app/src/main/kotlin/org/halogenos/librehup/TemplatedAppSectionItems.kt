// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import java.util.Collections
import java.util.IdentityHashMap

internal class SectionItems(private val items: Map<Section, List<Item>>) {
    fun of(section: Section): List<Item> =
        requireNotNull(items[section]) { "The items of a section were not loaded before the screen was written" }
}

private val Template.sections: List<Section>
    get() = when (this) {
        is SectionedItemTemplate -> if (isLoading) emptyList() else sections
        is MapWithContentTemplate -> contentTemplate.sections
        is TabTemplate -> if (isLoading) emptyList() else activeTemplate?.sections.orEmpty()
        else -> emptyList()
    }

private val sectionItemsDecoder = Item.listed()

internal fun TemplatedAppCalls.loadSectionItems(template: Template, loaded: (SectionItems) -> Unit) {
    val sections = template.sections
    val items = IdentityHashMap<Section, List<Item>>()
    val waiting: MutableSet<Section> = Collections.newSetFromMap(IdentityHashMap())
    sections.forEach { section -> if (section.itemsDelegate.size > 0) waiting += section else items[section] = emptyList() }
    if (waiting.isEmpty()) return loaded(SectionItems(items))
    waiting.toList().forEach { section ->
        val delegate = section.itemsDelegate
        delegate.requestItemRange(
            start = 0,
            end = delegate.size - 1,
            done = replied(
                "loading the items of a section",
                onSuccess = { response ->
                    items[section] = sectionItemsDecoder.decode(response, "the items of a section")
                    waiting -= section
                    if (waiting.isEmpty()) loaded(SectionItems(items))
                },
            ),
        )
    }
}
