// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.util.JsonWriter
import java.io.StringWriter

@DslMarker
internal annotation class WireJsonDsl

internal fun wireJson(write: WireJsonValue.() -> Unit): String {
    val text = StringWriter()
    JsonWriter(text).use { WireJsonValue(it).write() }
    return text.toString()
}

@WireJsonDsl
internal class WireJsonValue(private val writer: JsonWriter) {
    fun obj(fields: WireJsonObject.() -> Unit) {
        writer.beginObject()
        WireJsonObject(writer).fields()
        writer.endObject()
    }

    fun array(items: WireJsonValue.() -> Unit) {
        writer.beginArray()
        items()
        writer.endArray()
    }

    fun <T> array(items: Iterable<T>, item: WireJsonValue.(T) -> Unit) = array { items.forEach { item(it) } }

    fun string(value: String) {
        writer.value(value)
    }

    fun number(value: Long) {
        writer.value(value)
    }

    fun number(value: Double) {
        require(value.isFinite()) { "JSON carries no number $value" }
        writer.value(value)
    }

    fun bool(value: Boolean) {
        writer.value(value)
    }
}

@WireJsonDsl
internal class WireJsonObject(private val writer: JsonWriter) {
    private val value = WireJsonValue(writer)

    fun field(name: String, write: WireJsonValue.() -> Unit) {
        writer.name(name)
        value.write()
    }

    fun <T : Any> field(name: String, present: T?, write: WireJsonValue.(T) -> Unit) {
        present?.let { field(name) { write(it) } }
    }

    fun field(name: String, text: String?) = field(name, text) { string(it) }

    fun field(name: String, number: Long?) = field(name, number) { number(it) }

    fun field(name: String, number: Int?) = field(name, number?.toLong())

    fun field(name: String, number: Double?) = field(name, number) { number(it) }

    fun field(name: String, flag: Boolean) = field(name) { bool(flag) }

    fun obj(name: String, fields: WireJsonObject.() -> Unit) = field(name) { obj(fields) }

    fun <T> array(name: String, items: Iterable<T>, item: WireJsonValue.(T) -> Unit) =
        field(name) { array(items, item) }
}
