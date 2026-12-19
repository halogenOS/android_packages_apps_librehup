// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer

internal data class YuvPlane(
    val buffer: ByteBuffer,
    val rowStride: Int,
    val pixelStride: Int,
)

internal class CsdCollector {
    private val codecConfig = ByteArrayOutputStream()
    private var formatFallback: ByteArray? = null

    fun appendCodecConfig(bytes: ByteArray) {
        if (bytes.isNotEmpty()) {
            codecConfig.write(bytes)
        }
    }

    fun recordFormatFallback(bytes: ByteArray) {
        if (bytes.isNotEmpty()) {
            formatFallback = bytes
        }
    }

    fun hasAny(): Boolean = codecConfig.size() > 0 || formatFallback != null

    fun resolve(): ByteArray =
        if (codecConfig.size() > 0) {
            codecConfig.toByteArray()
        } else {
            formatFallback ?: ByteArray(0)
        }
}

internal fun writeArgbToYuv420Planes(
    argb: IntArray,
    width: Int,
    height: Int,
    yPlane: YuvPlane,
    uPlane: YuvPlane,
    vPlane: YuvPlane,
) {
    for (y in 0 until height) {
        val yRowOffset = y * yPlane.rowStride
        val srcRowOffset = y * width
        for (x in 0 until width) {
            val pixel = argb[srcRowOffset + x]
            val r = (pixel ushr 16) and 0xFF
            val g = (pixel ushr 8) and 0xFF
            val b = pixel and 0xFF
            val yValue = (((66 * r + 129 * g + 25 * b + 128) shr 8) + 16).coerceIn(0, 255)
            yPlane.buffer.put(yRowOffset + x * yPlane.pixelStride, yValue.toByte())
        }
    }

    val chromaHeight = height ushr 1
    val chromaWidth = width ushr 1
    for (cy in 0 until chromaHeight) {
        val py0 = cy shl 1
        val row0 = py0 * width
        val row1 = (py0 + 1) * width
        val uRowOffset = cy * uPlane.rowStride
        val vRowOffset = cy * vPlane.rowStride
        for (cx in 0 until chromaWidth) {
            val px0 = cx shl 1
            val p00 = argb[row0 + px0]
            val p10 = argb[row0 + px0 + 1]
            val p01 = argb[row1 + px0]
            val p11 = argb[row1 + px0 + 1]
            val r = (
                ((p00 ushr 16) and 0xFF) +
                    ((p10 ushr 16) and 0xFF) +
                    ((p01 ushr 16) and 0xFF) +
                    ((p11 ushr 16) and 0xFF) +
                    2
                ) ushr 2
            val g = (
                ((p00 ushr 8) and 0xFF) +
                    ((p10 ushr 8) and 0xFF) +
                    ((p01 ushr 8) and 0xFF) +
                    ((p11 ushr 8) and 0xFF) +
                    2
                ) ushr 2
            val b = (
                (p00 and 0xFF) +
                    (p10 and 0xFF) +
                    (p01 and 0xFF) +
                    (p11 and 0xFF) +
                    2
                ) ushr 2
            val uValue = (((-38 * r - 74 * g + 112 * b + 128) shr 8) + 128).coerceIn(0, 255)
            val vValue = (((112 * r - 94 * g - 18 * b + 128) shr 8) + 128).coerceIn(0, 255)
            uPlane.buffer.put(uRowOffset + cx * uPlane.pixelStride, uValue.toByte())
            vPlane.buffer.put(vRowOffset + cx * vPlane.pixelStride, vValue.toByte())
        }
    }
}

object StartupFrameEncoder {
    private const val BACKGROUND_COLOR = 0xFF101318.toInt()
    private const val TEXT_COLOR = 0xFFF2F4F8.toInt()
    private const val HORIZONTAL_MARGIN_RATIO = 0.08f
    private const val BASE_TEXT_HEIGHT_RATIO = 0.08f
    private const val MIN_TEXT_SIZE_DP = 18f
    private const val BASELINE_DPI = 160f
    private const val STEP_TIMEOUT_US = 50_000L
    private const val MAX_DRAIN_ATTEMPTS = 60

    @JvmStatic
    fun encode(
        codecName: String?,
        mimeType: String,
        width: Int,
        height: Int,
        bitRate: Int,
        frameRate: Int,
        iFrameInterval: Int,
        profile: Int,
        level: Int,
        maxBFrames: Int,
        priority: Int,
        latency: Int,
        operatingRate: Int?,
        prependHeaderToSyncFrames: Boolean,
        shownLeft: Int,
        shownTop: Int,
        shownWidth: Int,
        shownHeight: Int,
        dpi: Int,
        label: String,
    ): Array<ByteArray>? {
        var codec: MediaCodec? = null
        var bitmap: Bitmap? = null
        var started = false
        try {
            val rendered = renderWaitingBitmap(
                width = width,
                height = height,
                shownLeft = shownLeft,
                shownTop = shownTop,
                shownWidth = shownWidth,
                shownHeight = shownHeight,
                dpi = dpi,
                label = label,
            )
            bitmap = rendered
            val pixels = IntArray(width * height)
            rendered.getPixels(pixels, 0, width, 0, 0, width, height)
            rendered.recycle()

            val encoder = codecName?.let(MediaCodec::createByCodecName)
                ?: MediaCodec.createEncoderByType(mimeType)
            codec = encoder
            configureWithOptionalKeys(
                encoder = encoder,
                mimeType = mimeType,
                width = width,
                height = height,
                bitRate = bitRate,
                frameRate = frameRate,
                iFrameInterval = iFrameInterval,
                profile = profile,
                level = level,
                maxBFrames = maxBFrames,
                priority = priority,
                latency = latency,
                operatingRate = operatingRate,
                prependHeaderToSyncFrames = prependHeaderToSyncFrames,
            )
            encoder.start()
            started = true
            return encodeSingleFrame(encoder, pixels, width, height)
        } finally {
            if (started) {
                codec?.stop()
            }
            if (bitmap != null && !bitmap.isRecycled) {
                bitmap.recycle()
            }
            codec?.release()
        }
    }

    private fun configureWithOptionalKeys(
        encoder: MediaCodec,
        mimeType: String,
        width: Int,
        height: Int,
        bitRate: Int,
        frameRate: Int,
        iFrameInterval: Int,
        profile: Int,
        level: Int,
        maxBFrames: Int,
        priority: Int,
        latency: Int,
        operatingRate: Int?,
        prependHeaderToSyncFrames: Boolean,
    ) {
        val clampedOperatingRate = operatingRate?.let { requested ->
            clampOperatingRate(
                encoder = encoder,
                mimeType = mimeType,
                width = width,
                height = height,
                requested = requested,
            )
        }
        val attempts = buildList {
            if (clampedOperatingRate != null) {
                add(Pair(true, prependHeaderToSyncFrames))
            }
            add(Pair(false, prependHeaderToSyncFrames))
            if (prependHeaderToSyncFrames) {
                add(Pair(false, false))
            }
        }
        var lastError: RuntimeException? = null
        for ((withOperatingRate, withSyncHeaders) in attempts) {
            val format = MediaFormat.createVideoFormat(mimeType, width, height).apply {
                setInteger(
                    MediaFormat.KEY_COLOR_FORMAT,
                    MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible,
                )
                setInteger(MediaFormat.KEY_BIT_RATE, bitRate)
                setInteger(MediaFormat.KEY_FRAME_RATE, frameRate)
                setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, iFrameInterval)
                setInteger(MediaFormat.KEY_PROFILE, profile)
                setInteger(MediaFormat.KEY_LEVEL, level)
                setInteger(MediaFormat.KEY_MAX_B_FRAMES, maxBFrames)
                setInteger(MediaFormat.KEY_PRIORITY, priority)
                setInteger(MediaFormat.KEY_LATENCY, latency)
                if (withOperatingRate && clampedOperatingRate != null) {
                    setInteger(MediaFormat.KEY_OPERATING_RATE, clampedOperatingRate)
                }
                if (withSyncHeaders) {
                    setInteger(MediaFormat.KEY_PREPEND_HEADER_TO_SYNC_FRAMES, 1)
                }
            }
            try {
                encoder.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
                return
            } catch (error: MediaCodec.CodecException) {
                lastError = error
                encoder.reset()
            } catch (error: IllegalArgumentException) {
                lastError = error
                encoder.reset()
            }
        }
        throw lastError ?: IllegalStateException("MediaCodec configuration failed")
    }

    private fun clampOperatingRate(
        encoder: MediaCodec,
        mimeType: String,
        width: Int,
        height: Int,
        requested: Int,
    ): Int? {
        val upper = try {
            encoder.codecInfo
                .getCapabilitiesForType(mimeType)
                ?.videoCapabilities
                ?.getSupportedFrameRatesFor(width, height)
                ?.upper
        } catch (_: IllegalArgumentException) {
            null
        } catch (_: UnsupportedOperationException) {
            null
        } ?: return null
        if (!upper.isFinite() || upper < 1.0) {
            return null
        }
        val maxFps = upper.coerceAtMost(Int.MAX_VALUE.toDouble()).toInt()
        return minOf(requested, maxFps).coerceAtLeast(1)
    }

    private fun renderWaitingBitmap(
        width: Int,
        height: Int,
        shownLeft: Int,
        shownTop: Int,
        shownWidth: Int,
        shownHeight: Int,
        dpi: Int,
        label: String,
    ): Bitmap {
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(BACKGROUND_COLOR)
        val left = shownLeft.toFloat()
        val top = shownTop.toFloat()
        val boxWidth = shownWidth.toFloat()
        val boxHeight = shownHeight.toFloat()
        val minTextSizePx = MIN_TEXT_SIZE_DP * (dpi.coerceAtLeast(1) / BASELINE_DPI)
        canvas.save()
        canvas.clipRect(left, top, left + boxWidth, top + boxHeight)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = TEXT_COLOR
            textAlign = Paint.Align.CENTER
            typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
            textSize = (boxHeight * BASE_TEXT_HEIGHT_RATIO).coerceAtLeast(minTextSizePx)
        }
        val maxTextWidth = boxWidth * (1f - 2f * HORIZONTAL_MARGIN_RATIO)
        val measured = paint.measureText(label)
        if (measured > maxTextWidth && maxTextWidth > 0f) {
            paint.textSize = (paint.textSize * (maxTextWidth / measured))
                .coerceAtLeast(minTextSizePx)
        }
        val metrics = paint.fontMetrics
        val centerX = left + boxWidth / 2f
        val centerY = top + boxHeight / 2f
        val baseline = centerY - (metrics.ascent + metrics.descent) / 2f
        canvas.drawText(label, centerX, baseline, paint)
        canvas.restore()
        return bitmap
    }

    private fun encodeSingleFrame(
        encoder: MediaCodec,
        pixels: IntArray,
        width: Int,
        height: Int,
    ): Array<ByteArray>? {
        val info = MediaCodec.BufferInfo()
        val csd = CsdCollector()
        var frameQueued = false
        var eosQueued = false
        var eosSeen = false
        var keyFrame: ByteArray? = null

        for (attempt in 0 until MAX_DRAIN_ATTEMPTS) {
            if (!frameQueued) {
                val inputIndex = encoder.dequeueInputBuffer(STEP_TIMEOUT_US)
                if (inputIndex >= 0) {
                    val bufferSize = encoder.getInputBuffer(inputIndex)?.capacity()
                        ?: (width * height * 3 / 2)
                    val inputImage = encoder.getInputImage(inputIndex) ?: return null
                    inputImage.use { image ->
                        val planes = image.planes
                        if (planes.size < 3) {
                            return null
                        }
                        writeArgbToYuv420Planes(
                            argb = pixels,
                            width = width,
                            height = height,
                            yPlane = YuvPlane(
                                planes[0].buffer,
                                planes[0].rowStride,
                                planes[0].pixelStride,
                            ),
                            uPlane = YuvPlane(
                                planes[1].buffer,
                                planes[1].rowStride,
                                planes[1].pixelStride,
                            ),
                            vPlane = YuvPlane(
                                planes[2].buffer,
                                planes[2].rowStride,
                                planes[2].pixelStride,
                            ),
                        )
                    }
                    encoder.queueInputBuffer(inputIndex, 0, bufferSize, 0L, 0)
                    frameQueued = true
                }
            }
            if (frameQueued && !eosQueued) {
                val eosIndex = encoder.dequeueInputBuffer(0L)
                if (eosIndex >= 0) {
                    encoder.queueInputBuffer(
                        eosIndex,
                        0,
                        0,
                        0L,
                        MediaCodec.BUFFER_FLAG_END_OF_STREAM,
                    )
                    eosQueued = true
                }
            }
            if (!frameQueued) {
                continue
            }
            when (val outputIndex = encoder.dequeueOutputBuffer(info, STEP_TIMEOUT_US)) {
                MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    csd.recordFormatFallback(extractFormatCsd(encoder.outputFormat))
                }
                MediaCodec.INFO_TRY_AGAIN_LATER -> Unit
                else -> if (outputIndex >= 0) {
                    val bytes = readOutputBuffer(encoder, outputIndex, info)
                    val isConfig = (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0
                    val isEndOfStream = (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0
                    if (isConfig) {
                        csd.appendCodecConfig(bytes)
                    } else if (bytes.isNotEmpty() && keyFrame == null) {
                        keyFrame = bytes
                    }
                    if (isEndOfStream) {
                        eosSeen = true
                    }
                }
            }
            if ((keyFrame != null && (csd.hasAny() || eosSeen)) || eosSeen) {
                break
            }
        }
        val frame = keyFrame ?: return null
        return arrayOf(csd.resolve(), frame)
    }

    private fun readOutputBuffer(
        encoder: MediaCodec,
        index: Int,
        info: MediaCodec.BufferInfo,
    ): ByteArray = try {
        val buffer = encoder.getOutputBuffer(index)
        if (buffer != null && info.size > 0) {
            buffer.position(info.offset)
            buffer.limit(info.offset + info.size)
            ByteArray(info.size).also(buffer::get)
        } else {
            ByteArray(0)
        }
    } finally {
        encoder.releaseOutputBuffer(index, false)
    }

    private fun extractFormatCsd(format: MediaFormat): ByteArray {
        val output = ByteArrayOutputStream()
        appendByteBuffer(format.getByteBuffer("csd-0"), output)
        appendByteBuffer(format.getByteBuffer("csd-1"), output)
        return output.toByteArray()
    }

    private fun appendByteBuffer(buffer: ByteBuffer?, target: ByteArrayOutputStream) {
        val copy = buffer?.duplicate() ?: return
        val bytes = ByteArray(copy.remaining())
        copy.get(bytes)
        if (bytes.isNotEmpty()) {
            target.write(bytes)
        }
    }
}
