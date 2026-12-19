// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

internal interface WireSpelling<K> {
    val code: K
    val wire: String
}

internal inline fun <reified E, K> spellingOf(code: K): E? where E : Enum<E>, E : WireSpelling<K> =
    enumValues<E>().firstOrNull { it.code == code }

internal inline fun <reified E, K> requiredSpellingOf(code: K): E where E : Enum<E>, E : WireSpelling<K> =
    requireNotNull(spellingOf<E, K>(code)) {
        "The templated app sent the code $code, unknown for ${E::class.java.simpleName}"
    }

internal enum class ActionKindSpelling(override val code: Int, override val wire: String) : WireSpelling<Int> {
    Custom(1, "custom"),
    AppIcon(65538, "app_icon"),
    Back(65539, "back"),
    Pan(65540, "pan"),
    ComposeMessage(65541, "compose_message"),
    MediaPlayback(65542, "media_playback"),
}

internal enum class StandardIconSpelling(override val code: Int, override val wire: String) : WireSpelling<Int> {
    Back(3, "back"),
    Alert(4, "alert"),
    AppIcon(5, "app_icon"),
    Error(6, "error"),
    Pan(7, "pan"),
    ComposeMessage(8, "compose_message"),
    MediaPlayback(9, "media_playback"),
}

internal enum class StandardColorSpelling(override val code: Int, override val wire: String) : WireSpelling<Int> {
    Default(1, "default"),
    Primary(2, "primary"),
    Secondary(3, "secondary"),
    Red(4, "red"),
    Green(5, "green"),
    Blue(6, "blue"),
    Yellow(7, "yellow"),
}

internal enum class RowImageSizeSpelling(override val code: Int, override val wire: String) : WireSpelling<Int> {
    Icon(4, "icon"),
    Small(1, "small"),
    Large(2, "large"),
    ExtraSmall(8, "extra_small"),
    Medium(16, "medium"),
}

internal enum class GridImageSizeSpelling(override val code: Int, override val wire: String) : WireSpelling<Int> {
    Icon(1, "icon"),
    Large(2, "large"),
}

internal enum class GridTemplateItemSizeSpelling(override val code: Int, override val wire: String) :
    WireSpelling<Int> {
    Small(1, "small"),
    Medium(2, "medium"),
    Large(4, "large"),
}

internal enum class GridSectionItemSizeSpelling(override val code: Int, override val wire: String) :
    WireSpelling<Int> {
    Small(1, "small"),
    Medium(2, "medium"),
    Large(3, "large"),
    ExtraLarge(4, "extra_large"),
}

internal enum class ImageShapeSpelling(override val code: Int, override val wire: String) : WireSpelling<Int> {
    Unset(1, "unset"),
    Circle(2, "circle"),
}

internal enum class GridTemplateImageShapeSpelling(override val code: Int, override val wire: String) :
    WireSpelling<Int> {
    Unset(1, ImageShapeSpelling.Unset.wire),
    Circle(2, ImageShapeSpelling.Circle.wire),
}

internal enum class KeypadKeySpelling(override val code: Int, val symbol: Char) : WireSpelling<Int> {
    One(1, '1'),
    Two(2, '2'),
    Three(3, '3'),
    Four(4, '4'),
    Five(5, '5'),
    Six(6, '6'),
    Seven(7, '7'),
    Eight(8, '8'),
    Nine(9, '9'),
    Star(10, '*'),
    Zero(0, '0'),
    Pound(11, '#'),
    ;

    override val wire: String get() = symbol.toString()

    companion object {
        fun of(symbol: Char): KeypadKeySpelling? = entries.firstOrNull { it.symbol == symbol }
    }
}

internal enum class IndexingSpelling(override val code: Int, override val wire: String) : WireSpelling<Int> {
    Disabled(0, "disabled"),
    TitleAsIs(1, "title_as_is"),
    IgnoringArticlesAndSymbols(
        2,
        "ignoring_articles_and_symbols",
    ),
}

internal enum class InputKindSpelling(override val code: Int, override val wire: String) : WireSpelling<Int> {
    Text(1, "text"),
    Password(2, "password"),
}

internal enum class KeyboardSpelling(override val code: Int, override val wire: String) : WireSpelling<Int> {
    Default(1, "default"),
    Email(2, "email"),
    Phone(3, "phone"),
    Number(4, "number"),
}

internal enum class TemplatedAppKindSpelling(override val code: String, override val wire: String) :
    WireSpelling<String> {
    Navigation("androidx.car.app.category.NAVIGATION", "navigation"),
    Parking("androidx.car.app.category.PARKING", "parking"),
    Charging("androidx.car.app.category.CHARGING", "charging"),
    Poi("androidx.car.app.category.POI", "poi"),
    Weather("androidx.car.app.category.WEATHER", "weather"),
    Iot("androidx.car.app.category.IOT", "iot"),
    Messaging("androidx.car.app.category.MESSAGING", "messaging"),
    Media("androidx.car.app.category.MEDIA", "media"),
    Calling("androidx.car.app.category.CALLING", "calling"),
    Settings("androidx.car.app.category.SETTINGS", "other"),
}

internal enum class Side(val wire: String) { Left("left"), Right("right") }

internal enum class Bend(val wire: String) { Slight("slight"), Normal("normal"), Sharp("sharp"), UTurn("u_turn") }

internal enum class Rotation(val wire: String) { Clockwise("clockwise"), Counterclockwise("counterclockwise") }

internal sealed class ManeuverShape(val wire: String) {
    data object Unknown : ManeuverShape("unknown")

    data object Depart : ManeuverShape("depart")

    data object NameChange : ManeuverShape("name_change")

    data object Straight : ManeuverShape("straight")

    data class Keep(val side: Side) : ManeuverShape("keep")

    data class Turn(val bend: Bend, val side: Side) : ManeuverShape("turn")

    data class OnRamp(val bend: Bend, val side: Side) : ManeuverShape("on_ramp")

    data class OffRamp(val bend: Bend, val side: Side) : ManeuverShape("off_ramp")

    data class Fork(val side: Side) : ManeuverShape("fork")

    data class Merge(val side: Side?) : ManeuverShape("merge")

    data class EnterRoundabout(val rotation: Rotation) : ManeuverShape("enter_roundabout")

    data class ExitRoundabout(val rotation: Rotation) : ManeuverShape("exit_roundabout")

    data class CrossRoundabout(val rotation: Rotation, val withAngle: Boolean) : ManeuverShape("cross_roundabout")

    data class Ferry(val kind: FerryKind, val side: Side?) : ManeuverShape("ferry")

    data class Destination(val side: DestinationSide?) : ManeuverShape("destination")
}

internal enum class FerryKind(val wire: String) { Boat("boat"), Train("train") }

internal enum class DestinationSide(val wire: String) { Ahead("ahead"), Left("left"), Right("right") }

internal val maneuverShapes: Map<Int, ManeuverShape> = mapOf(
    0 to ManeuverShape.Unknown,
    1 to ManeuverShape.Depart,
    2 to ManeuverShape.NameChange,
    36 to ManeuverShape.Straight,
    3 to ManeuverShape.Keep(Side.Left),
    4 to ManeuverShape.Keep(Side.Right),
    5 to ManeuverShape.Turn(Bend.Slight, Side.Left),
    6 to ManeuverShape.Turn(Bend.Slight, Side.Right),
    7 to ManeuverShape.Turn(Bend.Normal, Side.Left),
    8 to ManeuverShape.Turn(Bend.Normal, Side.Right),
    9 to ManeuverShape.Turn(Bend.Sharp, Side.Left),
    10 to ManeuverShape.Turn(Bend.Sharp, Side.Right),
    11 to ManeuverShape.Turn(Bend.UTurn, Side.Left),
    12 to ManeuverShape.Turn(Bend.UTurn, Side.Right),
    13 to ManeuverShape.OnRamp(Bend.Slight, Side.Left),
    14 to ManeuverShape.OnRamp(Bend.Slight, Side.Right),
    15 to ManeuverShape.OnRamp(Bend.Normal, Side.Left),
    16 to ManeuverShape.OnRamp(Bend.Normal, Side.Right),
    17 to ManeuverShape.OnRamp(Bend.Sharp, Side.Left),
    18 to ManeuverShape.OnRamp(Bend.Sharp, Side.Right),
    19 to ManeuverShape.OnRamp(Bend.UTurn, Side.Left),
    20 to ManeuverShape.OnRamp(Bend.UTurn, Side.Right),
    21 to ManeuverShape.OffRamp(Bend.Slight, Side.Left),
    22 to ManeuverShape.OffRamp(Bend.Slight, Side.Right),
    23 to ManeuverShape.OffRamp(Bend.Normal, Side.Left),
    24 to ManeuverShape.OffRamp(Bend.Normal, Side.Right),
    25 to ManeuverShape.Fork(Side.Left),
    26 to ManeuverShape.Fork(Side.Right),
    27 to ManeuverShape.Merge(Side.Left),
    28 to ManeuverShape.Merge(Side.Right),
    29 to ManeuverShape.Merge(null),
    32 to ManeuverShape.CrossRoundabout(Rotation.Clockwise, false),
    33 to
        ManeuverShape.CrossRoundabout(Rotation.Clockwise, true),
    34 to ManeuverShape.CrossRoundabout(Rotation.Counterclockwise, false),
    35 to
        ManeuverShape.CrossRoundabout(Rotation.Counterclockwise, true),
    43 to ManeuverShape.EnterRoundabout(Rotation.Clockwise),
    44 to ManeuverShape.ExitRoundabout(Rotation.Clockwise),
    45 to ManeuverShape.EnterRoundabout(Rotation.Counterclockwise),
    46 to ManeuverShape.ExitRoundabout(Rotation.Counterclockwise),
    37 to ManeuverShape.Ferry(kind = FerryKind.Boat, side = null),
    47 to ManeuverShape.Ferry(kind = FerryKind.Boat, side = Side.Left),
    48 to ManeuverShape.Ferry(kind = FerryKind.Boat, side = Side.Right),
    38 to ManeuverShape.Ferry(kind = FerryKind.Train, side = null),
    49 to ManeuverShape.Ferry(kind = FerryKind.Train, side = Side.Left),
    50 to ManeuverShape.Ferry(kind = FerryKind.Train, side = Side.Right),
    39 to ManeuverShape.Destination(null),
    40 to ManeuverShape.Destination(DestinationSide.Ahead),
    41 to ManeuverShape.Destination(DestinationSide.Left),
    42 to ManeuverShape.Destination(DestinationSide.Right),
)

internal sealed class LaneShape(val wire: String) {
    data object Unknown : LaneShape("unknown")

    data object Straight : LaneShape("straight")

    data class Turn(val bend: Bend, val side: Side) : LaneShape("turn")
}

internal val laneShapes: Map<Int, LaneShape> = mapOf(
    1 to LaneShape.Unknown,
    2 to LaneShape.Straight,
    3 to LaneShape.Turn(Bend.Slight, Side.Left),
    4 to LaneShape.Turn(Bend.Slight, Side.Right),
    5 to LaneShape.Turn(Bend.Normal, Side.Left),
    6 to LaneShape.Turn(Bend.Normal, Side.Right),
    7 to LaneShape.Turn(Bend.Sharp, Side.Left),
    8 to LaneShape.Turn(Bend.Sharp, Side.Right),
    9 to LaneShape.Turn(Bend.UTurn, Side.Left),
    10 to LaneShape.Turn(Bend.UTurn, Side.Right),
)
