// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

import java.util.Objects

internal sealed interface CarColor {
    data class Custom(val light: Int, val dark: Int) : CarColor

    data class Standard(val type: Int) : CarColor

    companion object : TemplatedProtocolClass<CarColor>("androidx.car.app.model.CarColor") {
        private const val CUSTOM_TYPE = 0
        private const val DEFAULT_TYPE = 1

        val Default = Standard(DEFAULT_TYPE)

        override fun TemplatedFields.read(): CarColor =
            when (val type = int("mType", absent = DEFAULT_TYPE)) {
                CUSTOM_TYPE -> Custom(light = int("mColor", absent = 0), dark = int("mColorDark", absent = 0))
                else -> Standard(type)
            }
    }
}

internal class CarIcon(val type: Int, val icon: IconCompatImage?, val tint: CarColor?) {
    override fun equals(other: Any?): Boolean {
        if (other !is CarIcon || type != other.type || tint != other.tint) return false
        val image = icon ?: return other.icon == null
        val otherImage = other.icon ?: return false
        return image sameImageAs otherImage
    }

    override fun hashCode() = Objects.hash(type, tint)

    companion object : TemplatedProtocolClass<CarIcon>("androidx.car.app.model.CarIcon") {
        const val CUSTOM_TYPE = 1

        override fun TemplatedFields.read() =
            CarIcon(
                type = int("mType", absent = CUSTOM_TYPE),
                icon = obj("mIcon", IconCompatImage),
                tint = obj("mTint", CarColor),
            )
    }
}

internal data class Distance(val displayDistance: Double, val displayUnit: Int) {
    companion object : TemplatedProtocolClass<Distance>("androidx.car.app.model.Distance") {
        private const val METERS = 1

        override fun TemplatedFields.read() =
            Distance(
                displayDistance = double("mDisplayDistance", absent = 0.0),
                displayUnit = int("mDisplayUnit", absent = METERS),
            )
    }
}

internal data class DateTimeWithZone(val timeSinceEpochMillis: Long, val zoneOffsetSeconds: Int) {
    companion object : TemplatedProtocolClass<DateTimeWithZone>("androidx.car.app.model.DateTimeWithZone") {
        override fun TemplatedFields.read() =
            DateTimeWithZone(
                timeSinceEpochMillis = long("mTimeSinceEpochMillis", absent = 0),
                zoneOffsetSeconds = int("mZoneOffsetSeconds", absent = 0),
            )
    }
}

internal sealed interface CarSpan {
    data object Plain : CarSpan

    data class OfDistance(val distance: Distance) : CarSpan

    data class OfDuration(val durationSeconds: Long) : CarSpan

    data class OfIcon(val icon: CarIcon) : CarSpan

    data class OfForegroundColor(val color: CarColor) : CarSpan

    data class OfClick(val clickable: Boolean) : CarSpan

    data class OfTimer(val elapsedRealtimeMillis: Long) : CarSpan

    companion object : TemplatedProtocolDecoder<CarSpan> by TemplatedProtocolUnion<CarSpan>(
        "a text span",
        protocolClass("androidx.car.app.model.CarSpan") { Plain },
        protocolClass("androidx.car.app.model.DistanceSpan") { OfDistance(required("mDistance", Distance)) },
        protocolClass("androidx.car.app.model.DurationSpan") { OfDuration(long("mDurationSeconds", absent = 0)) },
        protocolClass("androidx.car.app.model.CarIconSpan") { OfIcon(required("mIcon", CarIcon)) },
        protocolClass("androidx.car.app.model.ForegroundCarColorSpan") {
            OfForegroundColor(obj("mCarColor", CarColor) ?: CarColor.Default)
        },
        protocolClass("androidx.car.app.model.ClickableSpan") {
            OfClick(obj("mOnClickDelegate", OnClickDelegate) != null)
        },
        protocolClass("androidx.car.app.model.TimerSpan") {
            OfTimer(long("mElapsedRealtimeMillis", absent = 0))
        },
    )
}

internal data class TemplatedTextSpan(val start: Int, val end: Int, val flags: Int, val carSpan: CarSpan) {
    companion object : TemplatedProtocolClass<TemplatedTextSpan>("androidx.car.app.model.CarText\$SpanWrapper") {
        override fun TemplatedFields.read() =
            TemplatedTextSpan(
                start = int("mStart", absent = 0),
                end = int("mEnd", absent = 0),
                flags = int("mFlags", absent = 0),
                carSpan = obj("mCarSpan", CarSpan) ?: CarSpan.Plain,
            )
    }
}

internal data class CarText(
    val text: String,
    val spans: List<TemplatedTextSpan>,
    val variants: List<String>,
    val variantSpans: List<List<TemplatedTextSpan>>,
) {
    val isEmpty get() = text.isEmpty()

    companion object : TemplatedProtocolClass<CarText>("androidx.car.app.model.CarText") {
        val Empty = CarText(text = "", spans = emptyList(), variants = emptyList(), variantSpans = emptyList())

        override fun TemplatedFields.read() =
            CarText(
                text = string("mText").orEmpty(),
                spans = list("mSpans", TemplatedTextSpan),
                variants = list("mTextVariants", TemplatedPrimitives.string),
                variantSpans = list("mSpansForVariants", TemplatedTextSpan.listed()),
            )
    }
}

internal enum class ActionFlag(val bit: Int) {
    Primary(1),
    Persistent(2),
    Default(4),
}

internal class Action(
    val type: Int,
    val title: CarText?,
    val icon: CarIcon?,
    val backgroundColor: CarColor,
    val onClickDelegate: OnClickDelegate?,
    private val flags: Int,
    val isEnabled: Boolean,
) {
    operator fun contains(flag: ActionFlag) = flags and flag.bit != 0

    override fun equals(other: Any?) =
        other is Action &&
            title == other.title &&
            type == other.type &&
            icon == other.icon &&
            (onClickDelegate == null) == (other.onClickDelegate == null) &&
            flags == other.flags &&
            isEnabled == other.isEnabled

    override fun hashCode() = Objects.hash(title, type, icon, onClickDelegate == null, flags, isEnabled)

    companion object : TemplatedProtocolClass<Action>("androidx.car.app.model.Action") {
        private const val CUSTOM_TYPE = 1

        override fun TemplatedFields.read() =
            Action(
                type = int("mType", absent = CUSTOM_TYPE),
                title = obj("mTitle", CarText),
                icon = obj("mIcon", CarIcon),
                backgroundColor = obj("mBackgroundColor", CarColor) ?: CarColor.Default,
                onClickDelegate = obj("mOnClickDelegate", OnClickDelegate),
                flags = int("mFlags", absent = 0),
                isEnabled = boolean("mIsEnabled", absent = true),
            )
    }
}

internal data class ActionStrip(val actions: List<Action>) {
    companion object : TemplatedProtocolClass<ActionStrip>("androidx.car.app.model.ActionStrip") {
        override fun TemplatedFields.read() = ActionStrip(list("mActions", Action))
    }
}

internal data class Header(val title: CarText?, val startHeaderAction: Action?, val endHeaderActions: List<Action>) {
    companion object : TemplatedProtocolClass<Header>("androidx.car.app.model.Header") {
        override fun TemplatedFields.read() =
            Header(
                title = obj("mTitle", CarText),
                startHeaderAction = obj("mStartHeaderAction", Action),
                endHeaderActions = list("mEndHeaderActions", Action),
            )

        fun of(header: Header?, title: CarText?, startAction: Action?, strip: ActionStrip?): Header? =
            header ?: Header(title, startAction, strip?.actions.orEmpty()).takeIf {
                title != null || startAction != null || strip != null
            }
    }
}
