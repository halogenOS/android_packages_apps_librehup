// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.os.Bundle
import android.os.IBinder
import android.os.Parcel
import android.os.Parcelable
import kotlin.reflect.KClass

private const val CLASS_TYPE_KEY = "tag_class_type"
private const val CLASS_NAME_KEY = "tag_class_name"
private const val VALUE_KEY = "tag_value"
private const val MAP_KEY_KEY = "tag_1"
private const val MAP_VALUE_KEY = "tag_2"

internal enum class BundledKind(val tag: Int) {
    Primitive(0),
    Interface(1),
    Map(2),
    Set(3),
    List(4),
    Object(5),
    Image(6),
    Enum(7),
    Class(8),
    Binder(9),
    Person(10),
    ;

    companion object {
        private val byTag = entries.associateBy { it.tag }

        fun of(tag: Int): BundledKind? = byTag[tag]
    }
}

internal class WirePath private constructor(private val parent: WirePath?, private val step: String) {
    fun child(step: String) = WirePath(this, step)

    override fun toString(): String =
        generateSequence(this) { it.parent }.toList().asReversed().joinToString(" > ") { it.step }

    companion object {
        fun of(root: String) = WirePath(null, root)
    }
}

internal sealed interface BundleProblem {
    data class WrongKind(val expected: Set<BundledKind>, val foundTag: Int?) : BundleProblem

    data class MissingValue(val type: String) : BundleProblem

    data class MissingField(val field: String) : BundleProblem

    data class UnexpectedClass(val expected: String, val found: String) : BundleProblem

    data class DuplicateKey(val key: Any) : BundleProblem

    data class UnknownImageType(val type: Int) : BundleProblem
}

internal class TemplatedBundleUnreadable(val path: WirePath, val problem: BundleProblem) :
    IllegalArgumentException(describe(path, problem))

private fun describe(path: WirePath, problem: BundleProblem): String =
    when (problem) {
        is BundleProblem.WrongKind ->
            "The templated app sent the bundle kind ${problem.foundTag} where ${problem.expected} belongs, at $path"
        is BundleProblem.MissingValue -> "The templated app sent no ${problem.type} at $path"
        is BundleProblem.MissingField -> "The templated app sent no field ${problem.field} at $path"
        is BundleProblem.UnexpectedClass ->
            "The templated app sent ${problem.found} where ${problem.expected} belongs, at $path"
        is BundleProblem.DuplicateKey -> "The templated app sent the key ${problem.key} twice at $path"
        is BundleProblem.UnknownImageType -> "The templated app sent the image type ${problem.type} at $path"
    }

internal class WireBundle(private val bundle: Bundle, val path: WirePath) {
    fun unreadable(problem: BundleProblem) = TemplatedBundleUnreadable(path, problem)

    fun has(key: String) = bundle.containsKey(key)

    fun int(key: String): Int? = bundle.getInt(key, 0).takeIf { it == bundle.getInt(key, -1) }

    fun long(key: String): Long? = bundle.getLong(key, 0L).takeIf { it == bundle.getLong(key, -1L) }

    fun float(key: String): Float? = bundle.getFloat(key, 0f).takeIf { it.compareTo(bundle.getFloat(key, -1f)) == 0 }

    fun double(key: String): Double? =
        bundle.getDouble(key, 0.0).takeIf { it.compareTo(bundle.getDouble(key, -1.0)) == 0 }

    fun boolean(key: String): Boolean? =
        bundle.getBoolean(key, false).takeIf { it == bundle.getBoolean(key, true) }

    fun string(key: String): String? = bundle.getString(key)

    fun bytes(key: String): ByteArray? = bundle.getByteArray(key)

    fun binder(key: String): IBinder? = bundle.getBinder(key)

    fun <T : Parcelable> parcelable(key: String, type: KClass<T>): T? = bundle.getParcelable(key, type.java)

    fun bundle(key: String, step: String): WireBundle? = bundle.getBundle(key)?.let { WireBundle(it, path.child(step)) }

    fun bundles(key: String): List<WireBundle>? =
        bundle.getParcelableArrayList(key, Bundle::class.java)?.mapIndexed { index, item ->
            WireBundle(item, path.child("[$index]"))
        }

    inline fun <T : Any> require(type: String, read: WireBundle.() -> T?): T =
        read() ?: throw unreadable(BundleProblem.MissingValue(type))
}

internal class BundledValue(private val wire: WireBundle) {
    val path get() = wire.path

    private val tag = wire.int(CLASS_TYPE_KEY)

    val kind: BundledKind? = tag?.let(BundledKind::of)

    fun unreadable(problem: BundleProblem) = wire.unreadable(problem)

    private fun expect(vararg kinds: BundledKind) {
        if (kind !in kinds) throw unreadable(BundleProblem.WrongKind(kinds.toSet(), tag))
    }

    private inline fun <T : Any> primitive(type: String, read: WireBundle.() -> T?): T {
        expect(BundledKind.Primitive)
        return wire.require(type, read)
    }

    fun int(): Int = primitive("int") { int(VALUE_KEY) }

    fun long(): Long = primitive("long") { long(VALUE_KEY) }

    fun float(): Float = primitive("float") { float(VALUE_KEY) }

    fun double(): Double = primitive("double") { double(VALUE_KEY) }

    fun boolean(): Boolean = primitive("boolean") { boolean(VALUE_KEY) }

    fun string(): String = primitive("string") { string(VALUE_KEY) }

    fun <T : Parcelable> parcelable(type: KClass<T>): T = primitive(type.java.name) { parcelable(VALUE_KEY, type) }

    fun binder(): IBinder {
        expect(BundledKind.Interface, BundledKind.Binder)
        return wire.require("binder") { binder(VALUE_KEY) }
    }

    fun items(): List<BundledValue> {
        expect(BundledKind.List, BundledKind.Set)
        return wire.require("collection") { bundles(VALUE_KEY) }.map(::BundledValue)
    }

    fun entries(): List<Pair<BundledValue, BundledValue?>> {
        expect(BundledKind.Map)
        return wire.require("map") { bundles(VALUE_KEY) }.map { entry ->
            val key = entry.require("map key") { bundle(MAP_KEY_KEY, "key") }
            BundledValue(key) to entry.bundle(MAP_VALUE_KEY, "value")?.let(::BundledValue)
        }
    }

    fun image(): WireBundle {
        expect(BundledKind.Image)
        return wire.require("image") { bundle(VALUE_KEY, "image") }
    }

    fun obj(): BundledObject {
        expect(BundledKind.Object)
        return BundledObject(wire.require("class name") { string(CLASS_NAME_KEY) }, wire)
    }
}

internal class BundledObject(val className: String, private val wire: WireBundle) {
    fun unreadable(problem: BundleProblem) = wire.unreadable(problem)

    fun field(owner: String, name: String): BundledValue? {
        val key = owner + name
        if (!wire.has(key)) return null
        return BundledValue(wire.require("bundle") { bundle(key, name) })
    }
}

@JvmInline
internal value class EncodedBundle(val bundle: Bundle)

private inline fun encoded(kind: BundledKind, fill: Bundle.() -> Unit) =
    EncodedBundle(Bundle().apply { putInt(CLASS_TYPE_KEY, kind.tag) }.apply(fill))

internal fun encodedInt(value: Int) = encoded(BundledKind.Primitive) { putInt(VALUE_KEY, value) }

internal fun encodedLong(value: Long) = encoded(BundledKind.Primitive) { putLong(VALUE_KEY, value) }

internal fun encodedFloat(value: Float) = encoded(BundledKind.Primitive) { putFloat(VALUE_KEY, value) }

internal fun encodedString(value: String) = encoded(BundledKind.Primitive) { putString(VALUE_KEY, value) }

internal fun encodedParcelable(value: Parcelable) = encoded(BundledKind.Primitive) { putParcelable(VALUE_KEY, value) }

internal fun encodedList(items: List<EncodedBundle>) =
    encoded(BundledKind.List) { putParcelableArrayList(VALUE_KEY, items.mapTo(ArrayList()) { it.bundle }) }

internal class EncodedObjectFields(private val owner: String, private val bundle: Bundle) {
    fun field(name: String, value: EncodedBundle?) {
        value?.let { bundle.putBundle(owner + name, it.bundle) }
    }
}

internal fun encodedObject(className: String, fields: EncodedObjectFields.() -> Unit) =
    encoded(BundledKind.Object) {
        putString(CLASS_NAME_KEY, className)
        EncodedObjectFields(className, this).fields()
    }

internal fun Parcel.writeBundled(value: EncodedBundle?) {
    if (value == null) {
        writeInt(0)
    } else {
        writeInt(1)
        writeBundle(value.bundle)
    }
}

internal fun Parcel.readBundled(path: WirePath): BundledValue? {
    if (readInt() == 0) return null
    val bundle = readBundle(BundledValue::class.java.classLoader)
        ?: throw TemplatedBundleUnreadable(path, BundleProblem.MissingValue("bundle"))
    return BundledValue(WireBundle(bundle, path))
}
