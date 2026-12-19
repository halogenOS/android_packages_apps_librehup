// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import android.icu.number.NumberFormatter
import android.icu.number.Precision
import android.icu.util.Measure
import android.icu.util.MeasureUnit
import android.icu.text.MeasureFormat
import java.time.Duration
import java.util.Locale

internal class TemplatedAppTexts(private val locale: Locale) {
    private val durations = MeasureFormat.getInstance(locale, MeasureFormat.FormatWidth.SHORT)

    fun render(text: CarText): String {
        val plain = text.text
        val shown = StringBuilder()
        var at = 0
        text.spans.sortedBy { it.start }.forEach { span ->
            if (span.start !in at..plain.length || span.end !in span.start..plain.length) return@forEach
            val replacement = when (val carSpan = span.carSpan) {
                is CarSpan.OfDistance -> render(carSpan.distance) ?: return@forEach
                is CarSpan.OfDuration -> render(Duration.ofSeconds(carSpan.durationSeconds))
                is CarSpan.OfIcon -> ""
                CarSpan.Plain, is CarSpan.OfForegroundColor, is CarSpan.OfClick, is CarSpan.OfTimer -> return@forEach
            }
            shown.append(plain, at, span.start).append(replacement)
            at = span.end
        }
        return shown.append(plain, at, plain.length).toString()
    }

    private fun render(distance: Distance): String? {
        val unit = DistanceUnit.of(distance.displayUnit) ?: return null
        return NumberFormatter.withLocale(locale)
            .unit(unit.measure)
            .precision(Precision.fixedFraction(unit.fractionDigits))
            .unitWidth(NumberFormatter.UnitWidth.SHORT)
            .format(distance.displayDistance)
            .toString()
    }

    private fun render(duration: Duration): String {
        val parts = listOf(
            Measure(duration.toHours(), MeasureUnit.HOUR),
            Measure(duration.toMinutesPart(), MeasureUnit.MINUTE),
        ).dropWhile { it.number.toLong() == 0L }
        return durations.formatMeasures(*parts.ifEmpty { listOf(Measure(0, MeasureUnit.MINUTE)) }.toTypedArray())
    }
}

internal fun CarText?.renderedWith(texts: TemplatedAppTexts): String? =
    this?.takeUnless { it.isEmpty }?.let(texts::render)

internal enum class DistanceUnit(
    val displayUnit: Int,
    val wire: String,
    val measure: MeasureUnit,
    val fractionDigits: Int,
) {
    Meters(1, "meters", MeasureUnit.METER, 0),
    Kilometers(2, "kilometers", MeasureUnit.KILOMETER, 0),
    KilometersOneDecimal(3, "kilometers_one_decimal", MeasureUnit.KILOMETER, 1),
    Miles(4, "miles", MeasureUnit.MILE, 0),
    MilesOneDecimal(5, "miles_one_decimal", MeasureUnit.MILE, 1),
    Feet(6, "feet", MeasureUnit.FOOT, 0),
    Yards(7, "yards", MeasureUnit.YARD, 0),
    ;

    companion object {
        private val byDisplayUnit = entries.associateBy { it.displayUnit }

        fun of(displayUnit: Int): DistanceUnit? = byDisplayUnit[displayUnit]
    }
}
