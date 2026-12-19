// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.os.Parcelable
import kotlin.reflect.KClass

internal fun interface TemplatedProtocolDecoder<out T : Any> {
    fun decode(value: BundledValue): T
}

internal abstract class TemplatedProtocolClass<out T : Any>(val className: String) : TemplatedProtocolDecoder<T> {
    protected abstract fun TemplatedFields.read(): T

    final override fun decode(value: BundledValue): T {
        val obj = value.obj()
        if (obj.className != className) throw obj.unreadable(BundleProblem.UnexpectedClass(className, obj.className))
        return TemplatedFields(obj, className).read()
    }
}

internal fun <T : Any> protocolClass(className: String, fields: TemplatedFields.() -> T): TemplatedProtocolClass<T> =
    object : TemplatedProtocolClass<T>(className) {
        override fun TemplatedFields.read(): T = fields()
    }

internal class TemplatedProtocolUnion<out T : Any>(
    private val what: String,
    vararg members: TemplatedProtocolClass<T>,
) : TemplatedProtocolDecoder<T> {
    private val byClassName = members.associateBy { it.className }

    override fun decode(value: BundledValue): T {
        val className = value.obj().className
        val member = byClassName[className] ?: throw value.unreadable(BundleProblem.UnexpectedClass(what, className))
        return member.decode(value)
    }
}

internal object TemplatedPrimitives {
    val int = TemplatedProtocolDecoder { it.int() }

    val string = TemplatedProtocolDecoder { it.string() }

    val binder = TemplatedProtocolDecoder { it.binder() }
}

internal fun <T : Any> TemplatedProtocolDecoder<T>.listed() =
    TemplatedProtocolDecoder { value -> value.items().map(::decode) }

internal fun <T : Any> TemplatedProtocolDecoder<T>.decode(response: BundledValue?, call: String): T =
    decode(response ?: throw IllegalArgumentException("The templated app answered $call without a value"))

internal class TemplatedFields(private val obj: BundledObject, private val owner: String) {
    private fun value(name: String): BundledValue? = obj.field(owner, name)

    private fun missing(name: String) = obj.unreadable(BundleProblem.MissingField(name))

    fun int(name: String, absent: Int): Int = value(name)?.int() ?: absent

    fun long(name: String, absent: Long): Long = value(name)?.long() ?: absent

    fun double(name: String, absent: Double): Double = value(name)?.double() ?: absent

    fun boolean(name: String, absent: Boolean): Boolean = value(name)?.boolean() ?: absent

    fun string(name: String): String? = value(name)?.string()

    fun <T : Parcelable> parcelable(name: String, type: KClass<T>): T? = value(name)?.parcelable(type)

    fun <T : Parcelable> requiredParcelable(name: String, type: KClass<T>): T =
        parcelable(name, type) ?: throw missing(name)

    fun remote(name: String, face: TemplatedAppInterface): TemplatedAppRemote? =
        value(name)?.let { TemplatedAppRemote(it.binder(), face) }

    fun requiredRemote(name: String, face: TemplatedAppInterface): TemplatedAppRemote =
        remote(name, face) ?: throw missing(name)

    fun <T : Any> obj(name: String, decoder: TemplatedProtocolDecoder<T>): T? = value(name)?.let(decoder::decode)

    fun <T : Any> required(name: String, decoder: TemplatedProtocolDecoder<T>): T =
        obj(name, decoder) ?: throw missing(name)

    fun <T : Any> list(name: String, decoder: TemplatedProtocolDecoder<T>): List<T> =
        value(name)?.items()?.map(decoder::decode).orEmpty()

    fun count(name: String): Int = value(name)?.items()?.size ?: 0

    fun <K : Comparable<K>, V : Any> sortedMap(
        name: String,
        keys: TemplatedProtocolDecoder<K>,
        values: TemplatedProtocolDecoder<V>,
    ): Map<K, V> {
        val decoded = sortedMapOf<K, V>()
        value(name)?.entries()?.forEach { (key, value) ->
            val decodedKey = keys.decode(key)
            val decodedValue = values.decode(value ?: throw key.unreadable(BundleProblem.MissingValue("map value")))
            if (decoded.put(decodedKey, decodedValue) != null) {
                throw key.unreadable(BundleProblem.DuplicateKey(decodedKey))
            }
        }
        return decoded
    }

    fun <T> declaredBy(owner: String, read: TemplatedFields.() -> T): T = TemplatedFields(obj, owner).read()
}
