// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.content.Context
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import java.io.ByteArrayOutputStream

private const val LARGEST_ICON_SIDE = 256

private const val LOSSLESS_PNG_QUALITY = 100

internal fun Bitmap.encodePng(): ByteArray? =
    ByteArrayOutputStream().use { encoded ->
        if (compress(Bitmap.CompressFormat.PNG, LOSSLESS_PNG_QUALITY, encoded)) {
            encoded.toByteArray().takeIf { it.isNotEmpty() }
        } else {
            null
        }
    }

internal object AppIdentity {
    @JvmStatic
    fun label(context: Context, packageName: String): String =
        context.info(packageName)?.let { context.packageManager.getApplicationLabel(it).toString() } ?: packageName

    @JvmStatic
    fun icon(context: Context, packageName: String): Bitmap? =
        context.info(packageName)?.let { context.packageManager.getApplicationIcon(it).drawn() }

    fun iconPng(context: Context, packageName: String): ActivityIcon? {
        val bitmap = icon(context, packageName) ?: return null
        return try {
            bitmap.encodePng()?.let { png -> ActivityIcon(png, bitmap.width, bitmap.height) }
        } finally {
            bitmap.recycle()
        }
    }

    private fun Context.info(packageName: String): ApplicationInfo? =
        try {
            packageManager.getApplicationInfo(packageName, PackageManager.ApplicationInfoFlags.of(0))
        } catch (hiddenOrRemoved: PackageManager.NameNotFoundException) {
            null
        }

    private fun Drawable.drawn(): Bitmap? {
        if (intrinsicWidth <= 0 || intrinsicHeight <= 0) return null
        val longerSide = maxOf(intrinsicWidth, intrinsicHeight)
        val width = sideWithin(intrinsicWidth, longerSide)
        val height = sideWithin(intrinsicHeight, longerSide)
        return Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { bitmap ->
            setBounds(0, 0, bitmap.width, bitmap.height)
            draw(Canvas(bitmap))
        }
    }

    private fun sideWithin(side: Int, longerSide: Int): Int = when {
        longerSide <= LARGEST_ICON_SIDE -> side
        else -> maxOf(1, (side.toLong() * LARGEST_ICON_SIDE / longerSide).toInt())
    }
}
