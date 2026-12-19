// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

internal data class Maneuver(
    val type: Int,
    val roundaboutExitNumber: Int,
    val roundaboutExitAngle: Int,
    val icon: CarIcon?,
) {
    companion object : TemplatedProtocolClass<Maneuver>("androidx.car.app.navigation.model.Maneuver") {
        private const val UNKNOWN_TYPE = 0

        override fun TemplatedFields.read() =
            Maneuver(
                type = int("mType", absent = UNKNOWN_TYPE),
                roundaboutExitNumber = int("mRoundaboutExitNumber", absent = 0),
                roundaboutExitAngle = int("mRoundaboutExitAngle", absent = 0),
                icon = obj("mIcon", CarIcon),
            )
    }
}

internal data class LaneDirection(val shape: Int, val isRecommended: Boolean) {
    companion object : TemplatedProtocolClass<LaneDirection>("androidx.car.app.navigation.model.LaneDirection") {
        private const val UNKNOWN_SHAPE = 1

        override fun TemplatedFields.read() =
            LaneDirection(
                shape = int("mShape", absent = UNKNOWN_SHAPE),
                isRecommended = boolean("mIsRecommended", absent = false),
            )
    }
}

internal data class Lane(val directions: List<LaneDirection>) {
    companion object : TemplatedProtocolClass<Lane>("androidx.car.app.navigation.model.Lane") {
        override fun TemplatedFields.read() = Lane(list("mDirections", LaneDirection))
    }
}

internal data class Step(
    val maneuver: Maneuver?,
    val lanes: List<Lane>,
    val lanesImage: CarIcon?,
    val cue: CarText?,
    val road: CarText?,
) {
    companion object : TemplatedProtocolClass<Step>("androidx.car.app.navigation.model.Step") {
        override fun TemplatedFields.read() =
            Step(
                maneuver = obj("mManeuver", Maneuver),
                lanes = list("mLanes", Lane),
                lanesImage = obj("mLanesImage", CarIcon),
                cue = obj("mCue", CarText),
                road = obj("mRoad", CarText),
            )
    }
}

internal data class TravelEstimate(
    val remainingDistance: Distance?,
    val remainingTimeSeconds: Long,
    val arrivalTimeAtDestination: DateTimeWithZone?,
    val remainingTimeColor: CarColor,
    val remainingDistanceColor: CarColor,
    val tripText: CarText?,
    val tripIcon: CarIcon?,
) {
    companion object : TemplatedProtocolClass<TravelEstimate>("androidx.car.app.navigation.model.TravelEstimate") {
        private const val UNKNOWN_REMAINING_TIME = -1L

        override fun TemplatedFields.read() =
            TravelEstimate(
                remainingDistance = obj("mRemainingDistance", Distance),
                remainingTimeSeconds =
                    long("mRemainingTimeSeconds", absent = 0).takeIf { it >= 0 } ?: UNKNOWN_REMAINING_TIME,
                arrivalTimeAtDestination = obj("mArrivalTimeAtDestination", DateTimeWithZone),
                remainingTimeColor = obj("mRemainingTimeColor", CarColor) ?: CarColor.Default,
                remainingDistanceColor = obj("mRemainingDistanceColor", CarColor) ?: CarColor.Default,
                tripText = obj("mTripText", CarText),
                tripIcon = obj("mTripIcon", CarIcon),
            )
    }
}

internal data class Destination(val name: CarText?, val address: CarText?) {
    companion object : TemplatedProtocolClass<Destination>("androidx.car.app.navigation.model.Destination") {
        override fun TemplatedFields.read() =
            Destination(name = obj("mName", CarText), address = obj("mAddress", CarText))
    }
}

internal data class Trip(
    val destinations: List<Destination>,
    val steps: List<Step>,
    val destinationTravelEstimates: List<TravelEstimate>,
    val stepTravelEstimates: List<TravelEstimate>,
    val currentRoad: CarText?,
    val isLoading: Boolean,
) {
    companion object : TemplatedProtocolClass<Trip>("androidx.car.app.navigation.model.Trip") {
        override fun TemplatedFields.read() =
            Trip(
                destinations = list("mDestinations", Destination),
                steps = list("mSteps", Step),
                destinationTravelEstimates = list("mDestinationTravelEstimates", TravelEstimate),
                stepTravelEstimates = list("mStepTravelEstimates", TravelEstimate),
                currentRoad = obj("mCurrentRoad", CarText),
                isLoading = boolean("mIsLoading", absent = false),
            )
    }
}

internal sealed interface NavigationInfo {
    data class Routing(
        val currentStep: Step?,
        val currentDistance: Distance?,
        val nextStep: Step?,
        val junctionImage: CarIcon?,
        val isLoading: Boolean,
    ) : NavigationInfo

    data class Message(val title: CarText?, val text: CarText?, val image: CarIcon?) : NavigationInfo

    companion object : TemplatedProtocolDecoder<NavigationInfo> by TemplatedProtocolUnion<NavigationInfo>(
        "a navigation info",
        protocolClass("androidx.car.app.navigation.model.RoutingInfo") {
            Routing(
                currentStep = obj("mCurrentStep", Step),
                currentDistance = obj("mCurrentDistance", Distance),
                nextStep = obj("mNextStep", Step),
                junctionImage = obj("mJunctionImage", CarIcon),
                isLoading = boolean("mIsLoading", absent = false),
            )
        },
        protocolClass("androidx.car.app.navigation.model.MessageInfo") {
            Message(title = obj("mTitle", CarText), text = obj("mText", CarText), image = obj("mImage", CarIcon))
        },
    )
}
