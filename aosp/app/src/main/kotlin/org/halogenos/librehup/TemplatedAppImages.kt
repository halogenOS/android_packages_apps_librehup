// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.ContentResolver
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import android.net.Uri
import java.io.ByteArrayOutputStream
import java.io.InputStream

@JvmInline
internal value class ImageKey(val value: Long)

internal sealed interface ImageOwner {
    data object Listing : ImageOwner

    data class OfSession(val session: SessionToken, val part: SessionImagePart) : ImageOwner
}

internal enum class SessionImagePart { Screen, Trip, Alert, Suggestions }

internal sealed interface ImageSource {
    data class Resource(val packageName: String, val id: Int) : ImageSource

    data class Address(val uri: String) : ImageSource

    class Pixels(val png: ByteArray) : ImageSource {
        override fun equals(other: Any?) = other is Pixels && png.contentEquals(other.png)

        override fun hashCode() = png.contentHashCode()
    }
}

private class Png(val bytes: ByteArray, val width: Int, val height: Int)

private class SharedImage(val key: ImageKey, val owners: MutableSet<ImageOwner>)

private const val LONGEST_SIDE = 512

private const val LONGEST_ENCODED_SIDE = LONGEST_SIDE * 16

private const val PLATFORM_PACKAGE = "android"

private sealed interface TemplatedIconImage {
    val source: ImageSource?

    fun decode(context: Context): Png?

    class Pixels(private val bitmap: Bitmap) : TemplatedIconImage {
        override val source: ImageSource? = null

        override fun decode(context: Context) = bitmap.toPng()
    }

    class Resource(override val source: ImageSource.Resource) : TemplatedIconImage {
        override fun decode(context: Context): Png? {
            val resources = context.packageManager.getResourcesForApplication(source.packageName)
            val bitmap = EncodedBitmap { options -> BitmapFactory.decodeResource(resources, source.id, options) }
            val size = bitmap.size() ?: return resources.getDrawable(source.id, null)?.toPng()
            return bitmap.decodeSampled(size)
        }
    }

    class Content(private val uri: Uri) : TemplatedIconImage {
        override val source = ImageSource.Address(uri.toString())

        override fun decode(context: Context): Png? {
            val bitmap = EncodedBitmap { options ->
                context.contentResolver.openInputStream(uri)?.use { stream -> stream.decodedBitmap(options) }
            }
            return bitmap.size()?.let(bitmap::decodeSampled)
        }
    }
}

internal class TemplatedAppImages(private val context: Context, private val host: TemplatedAppsHost) {
    private val shared = HashMap<ImageSource, SharedImage>()
    private val owned = HashMap<ImageOwner, Set<ImageSource>>()
    private var lastKey = 0L
    private var reportsDrops = true

    fun <T> use(owner: ImageOwner, appPackage: String?, write: (ImageUse) -> T, deliver: (T) -> Unit) {
        val use = ImageUse(this, appPackage)
        try {
            deliver(write(use))
        } catch (failure: Exception) {
            dropUnowned()
            throw failure
        }
        replace(owner, use.sources)
    }

    fun endReports() {
        reportsDrops = false
    }

    fun release(owner: ImageOwner) = replace(owner, emptySet())

    fun releaseSession(session: SessionToken) =
        SessionImagePart.entries.forEach { release(ImageOwner.OfSession(session, it)) }

    private fun dropUnowned() {
        val unowned = shared.filterValues { it.owners.isEmpty() }
        shared -= unowned.keys
        reportDropped(unowned.values.map { it.key })
    }

    private fun replace(owner: ImageOwner, sources: Set<ImageSource>) {
        sources.forEach { shared.getValue(it).owners += owner }
        val earlier = owned.put(owner, sources).orEmpty()
        val dropped = (earlier - sources).mapNotNull { source ->
            val image = shared.getValue(source)
            image.owners -= owner
            if (image.owners.isEmpty()) shared.remove(source)?.key else null
        }
        if (sources.isEmpty()) owned.remove(owner)
        reportDropped(dropped)
    }

    private fun reportDropped(keys: List<ImageKey>) {
        if (reportsDrops && keys.isNotEmpty()) {
            NativeEntry.templatedAppImagesDropped(host.id, keys.map { it.value }.toLongArray())
        }
    }

    internal fun keyOf(icon: IconCompatImage, use: ImageUse): ImageKey? {
        val image = icon.templatedIconImageOf(use.appPackage) ?: return null
        val known = image.source?.let { source -> shared[source]?.let { source to it.key } }
        if (known != null) return known.second.also { use.sources += known.first }
        val png = decoded { image.decode(context) } ?: return null
        return keyOf(image.source ?: ImageSource.Pixels(png.bytes), png, use)
    }

    private fun IconCompatImage.templatedIconImageOf(appPackage: String?): TemplatedIconImage? =
        when (val image = unwrapped) {
            is IconCompatImage.Pixels -> TemplatedIconImage.Pixels(image.bitmap)
            is IconCompatImage.Resource -> image.resourceOf(appPackage)
            is IconCompatImage.Address -> image.uri.contentOf(appPackage)
            is IconCompatImage.Platform,
            is IconCompatImage.AdaptivePixels,
            is IconCompatImage.Encoded,
            is IconCompatImage.AdaptiveAddress,
            -> null
        } ?: null.also {
            this@TemplatedAppImages.warn("A templated app sent an icon that is not its own, so it is left out: $this")
        }

    private fun IconCompatImage.Resource.resourceOf(appPackage: String?): TemplatedIconImage? =
        takeIf { appPackage != null && (packageName == appPackage || packageName == PLATFORM_PACKAGE) }
            ?.let { TemplatedIconImage.Resource(ImageSource.Resource(packageName, id)) }

    private fun Uri.contentOf(appPackage: String?): TemplatedIconImage? =
        takeIf { it.isContentOf(appPackage) }?.let(TemplatedIconImage::Content)

    private fun Uri.isContentOf(appPackage: String?): Boolean {
        val app = appPackage ?: return false
        val provider = authority?.takeIf { scheme == ContentResolver.SCHEME_CONTENT } ?: return false
        val flags = PackageManager.ComponentInfoFlags.of(0)
        return context.packageManager.resolveContentProvider(provider, flags)?.packageName == app
    }

    internal fun keyOf(drawable: Drawable, use: ImageUse): ImageKey? {
        val png = decoded { drawable.toPng() } ?: return null
        return keyOf(ImageSource.Pixels(png.bytes), png, use)
    }

    private inline fun decoded(decode: () -> Png?): Png? =
        try {
            decode()
        } catch (unreadable: Exception) {
            null.also { warn("A templated app image does not decode, so it is left out", unreadable) }
        } catch (tooLarge: OutOfMemoryError) {
            null.also { warn("A templated app image does not fit in memory, so it is left out", tooLarge) }
        }

    private fun keyOf(source: ImageSource, png: Png, use: ImageUse): ImageKey {
        use.sources += source
        shared[source]?.let { return it.key }
        val key = ImageKey(++lastKey)
        shared[source] = SharedImage(key, mutableSetOf())
        NativeEntry.templatedAppImage(host.id, key.value, png.bytes, png.width, png.height)
        return key
    }
}

internal class ImageUse(private val images: TemplatedAppImages, internal val appPackage: String?) {
    internal val sources = mutableSetOf<ImageSource>()

    fun keyOf(icon: IconCompatImage): ImageKey? = images.keyOf(icon, this)

    fun keyOf(drawable: Drawable): ImageKey? = images.keyOf(drawable, this)
}

private fun InputStream.decodedBitmap(options: BitmapFactory.Options): Bitmap? =
    BitmapFactory.decodeStream(this, null, options)

private class EncodedSize(val width: Int, val height: Int) {
    val longest = maxOf(width, height)

    init {
        require(width > 0 && height > 0) { "An encoded image of $width by $height pixels holds no pixels" }
    }
}

private fun interface EncodedBitmap {
    fun decode(options: BitmapFactory.Options): Bitmap?

    fun size(): EncodedSize? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        decode(bounds)?.recycle()
        return if (bounds.outWidth > 0 && bounds.outHeight > 0) EncodedSize(bounds.outWidth, bounds.outHeight) else null
    }

    fun decodeSampled(size: EncodedSize): Png? {
        require(size.longest <= LONGEST_ENCODED_SIDE) {
            "A templated app image of ${size.width} by ${size.height} pixels is too large to decode"
        }
        val pixels = BitmapFactory.Options().apply {
            inSampleSize = generateSequence(1) { it * 2 }.first { sample -> size.longest / sample <= LONGEST_SIDE }
            inScaled = false
        }
        val bitmap = decode(pixels) ?: return null
        return bitmap.toPng().also { bitmap.recycle() }
    }
}

private fun Bitmap.toPng(): Png? {
    val longest = maxOf(width, height)
    if (longest <= LONGEST_SIDE) return compressedPng()
    val shrunkBitmap = Bitmap.createScaledBitmap(this, shrunk(width, longest), shrunk(height, longest), true)
    return shrunkBitmap.compressedPng().also { shrunkBitmap.recycle() }
}

private fun Drawable.toPng(): Png? {
    val intrinsicLongest = maxOf(intrinsicWidth, intrinsicHeight)
    val width = shrunk(intrinsicWidth.takeIf { it > 0 } ?: return null, intrinsicLongest)
    val height = shrunk(intrinsicHeight.takeIf { it > 0 } ?: return null, intrinsicLongest)
    val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    setBounds(0, 0, width, height)
    draw(Canvas(bitmap))
    return bitmap.compressedPng().also { bitmap.recycle() }
}

private fun Bitmap.compressedPng(): Png? {
    val bytes = ByteArrayOutputStream()
    return if (compress(Bitmap.CompressFormat.PNG, 100, bytes)) Png(bytes.toByteArray(), width, height) else null
}

private fun shrunk(side: Int, longest: Int): Int =
    if (longest <= LONGEST_SIDE) side else maxOf(1, (side.toLong() * LONGEST_SIDE / longest).toInt())
