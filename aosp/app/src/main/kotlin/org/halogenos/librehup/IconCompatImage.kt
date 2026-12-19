// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.graphics.Bitmap
import android.graphics.drawable.Icon
import android.net.Uri

private object IconCompatKeys {
    const val TYPE = "type"
    const val IMAGE = "obj"
    const val FIRST_NUMBER = "int1"
    const val SECOND_NUMBER = "int2"
    const val PACKAGE = "string1"
    const val PLATFORM_TYPE = -1
}

internal sealed interface IconCompatImage {
    val type: Int

    class Pixels(val bitmap: Bitmap) : IconCompatImage {
        override val type get() = Icon.TYPE_BITMAP
    }

    class AdaptivePixels(val bitmap: Bitmap) : IconCompatImage {
        override val type get() = Icon.TYPE_ADAPTIVE_BITMAP
    }

    data class Resource(val packageName: String, val id: Int) : IconCompatImage {
        override val type get() = Icon.TYPE_RESOURCE
    }

    class Encoded(val bytes: ByteArray, val offset: Int, val length: Int) : IconCompatImage {
        override val type get() = Icon.TYPE_DATA
    }

    data class Address(val uri: Uri) : IconCompatImage {
        override val type get() = Icon.TYPE_URI
    }

    data class AdaptiveAddress(val uri: Uri) : IconCompatImage {
        override val type get() = Icon.TYPE_URI_ADAPTIVE_BITMAP
    }

    class Platform(val icon: Icon) : IconCompatImage {
        override val type get() = icon.type
    }

    val unwrapped: IconCompatImage
        get() = when {
            this !is Platform -> this
            type == Icon.TYPE_RESOURCE -> Resource(icon.resPackage, icon.resId)
            type == Icon.TYPE_URI -> Address(icon.uri)
            else -> this
        }

    infix fun sameImageAs(other: IconCompatImage): Boolean {
        val image = unwrapped
        val otherImage = other.unwrapped
        return when (image) {
            is Resource, is Address -> image == otherImage
            else -> image.type == otherImage.type
        }
    }

    companion object : TemplatedProtocolDecoder<IconCompatImage> {
        override fun decode(value: BundledValue): IconCompatImage {
            val image = value.image()
            val type = image.require("icon type") { int(IconCompatKeys.TYPE) }
            fun bitmap() = image.require("bitmap") { parcelable(IconCompatKeys.IMAGE, Bitmap::class) }
            fun address() = Uri.parse(image.require("icon address") { string(IconCompatKeys.IMAGE) })
            fun number(key: String) = image.int(key) ?: 0
            return when (type) {
                Icon.TYPE_BITMAP -> Pixels(bitmap())
                Icon.TYPE_ADAPTIVE_BITMAP -> AdaptivePixels(bitmap())
                Icon.TYPE_RESOURCE -> {
                    val name = image.require("icon resource") { string(IconCompatKeys.IMAGE) }
                    val packageName = image.string(IconCompatKeys.PACKAGE)?.takeUnless { it.isEmpty() }
                        ?: name.substringBefore(':')
                    Resource(packageName, number(IconCompatKeys.FIRST_NUMBER))
                }
                Icon.TYPE_DATA -> Encoded(
                    bytes = image.require("icon data") { bytes(IconCompatKeys.IMAGE) },
                    offset = number(IconCompatKeys.FIRST_NUMBER),
                    length = number(IconCompatKeys.SECOND_NUMBER),
                )
                Icon.TYPE_URI -> Address(address())
                Icon.TYPE_URI_ADAPTIVE_BITMAP -> AdaptiveAddress(address())
                IconCompatKeys.PLATFORM_TYPE ->
                    Platform(image.require("platform icon") { parcelable(IconCompatKeys.IMAGE, Icon::class) })
                else -> throw image.unreadable(BundleProblem.UnknownImageType(type))
            }
        }
    }
}
