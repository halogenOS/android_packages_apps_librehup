// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

private val roundaboutExits = 0..UByte.MAX_VALUE.toInt()
private val degreesOfCircle = 0..360

internal interface TemplatedAppTripJson : TemplatedAppModelJson {
    fun WireJsonValue.trip(trip: Trip) =
        obj {
            trip.destinations.firstOrNull()?.let { destination ->
                obj("destination") {
                    field("name", text(destination.name))
                    field("address", text(destination.address))
                }
            }
            field("current_step", trip.steps.getOrNull(0)) { step(it) }
            field("next_step", trip.steps.getOrNull(1)) { step(it) }
            field("step_estimate", trip.stepTravelEstimates.firstOrNull()) { travelEstimate(it) }
            field("destination_estimate", trip.destinationTravelEstimates.firstOrNull()) { travelEstimate(it) }
            field("current_road", text(trip.currentRoad))
            field("loading", trip.isLoading)
        }

    fun WireJsonValue.navigationInfo(info: NavigationInfo) =
        obj {
            when (info) {
                is NavigationInfo.Routing -> {
                    field("type", "routing")
                    if (!info.isLoading) {
                        obj("routing") {
                            field("current_step") {
                                step(
                                    requireNotNull(info.currentStep) { "The templated app sent routing without its step" },
                                )
                            }
                            field("current_distance") {
                                distance(
                                    requireNotNull(info.currentDistance) {
                                        "The templated app sent routing without the distance to its step"
                                    },
                                )
                            }
                            field("next_step", info.nextStep) { step(it) }
                            icon("junction_image", info.junctionImage)
                        }
                    }
                }
                is NavigationInfo.Message -> {
                    field("type", "message")
                    field("title", requiredText(info.title, "a navigation message"))
                    field("text", text(info.text))
                    icon("image", info.image)
                }
            }
        }

    fun WireJsonValue.step(step: Step) =
        obj {
            field("maneuver", step.maneuver) { maneuver(it) }
            array("lanes", step.lanes) { lane(it) }
            icon("lanes_image", step.lanesImage)
            field("cue", text(step.cue))
            field("road", text(step.road))
        }

    fun WireJsonValue.maneuver(maneuver: Maneuver) =
        obj {
            obj("kind") { maneuverKind(maneuver, maneuverShapes[maneuver.type] ?: ManeuverShape.Unknown) }
            icon("icon", maneuver.icon)
        }

    fun WireJsonObject.maneuverKind(maneuver: Maneuver, shape: ManeuverShape) {
        field("type", shape.wire)
        when (shape) {
            ManeuverShape.Unknown, ManeuverShape.Depart, ManeuverShape.NameChange, ManeuverShape.Straight -> Unit
            is ManeuverShape.Keep -> field("side", shape.side.wire)
            is ManeuverShape.Turn -> bent(shape.bend, shape.side)
            is ManeuverShape.OnRamp -> bent(shape.bend, shape.side)
            is ManeuverShape.OffRamp -> bent(shape.bend, shape.side)
            is ManeuverShape.Fork -> field("side", shape.side.wire)
            is ManeuverShape.Merge -> field("side", shape.side?.wire)
            is ManeuverShape.EnterRoundabout -> field("rotation", shape.rotation.wire)
            is ManeuverShape.ExitRoundabout -> field("rotation", shape.rotation.wire)
            is ManeuverShape.CrossRoundabout -> {
                field("rotation", shape.rotation.wire)
                val exit = maneuver.roundaboutExitNumber
                require(exit in roundaboutExits) { "The templated app sent the roundabout exit $exit" }
                field("exit", exit)
                if (shape.withAngle) {
                    field("exit_angle_degrees", maneuver.roundaboutExitAngle.takeIf { it in degreesOfCircle })
                }
            }
            is ManeuverShape.Ferry -> {
                field("ferry", shape.kind.wire)
                field("side", shape.side?.wire)
            }
            is ManeuverShape.Destination -> field("side", shape.side?.wire)
        }
    }

    fun WireJsonObject.bent(bend: Bend, side: Side) {
        field("bend", bend.wire)
        field("side", side.wire)
    }

    fun WireJsonValue.lane(lane: Lane) =
        obj {
            array("directions", lane.directions) { direction ->
                obj {
                    obj("shape") {
                        when (val shape = laneShapes[direction.shape] ?: LaneShape.Unknown) {
                            LaneShape.Unknown, LaneShape.Straight -> field("type", shape.wire)
                            is LaneShape.Turn -> {
                                field("type", shape.wire)
                                bent(shape.bend, shape.side)
                            }
                        }
                    }
                    field("recommended", direction.isRecommended)
                }
            }
        }

    fun WireJsonValue.distance(distance: Distance) =
        obj {
            val shown = distance.displayDistance
            require(shown.isFinite()) { "The templated app sent the distance $shown" }
            field("value", shown)
            field("unit", requireNotNull(DistanceUnit.of(distance.displayUnit)) {
                "The templated app sent the unknown distance unit ${distance.displayUnit}"
            }.wire)
        }

    fun WireJsonValue.travelEstimate(estimate: TravelEstimate) =
        obj {
            field("remaining_distance", estimate.remainingDistance?.takeIf { it.displayDistance.isFinite() }) {
                distance(it)
            }
            field("remaining_seconds", estimate.remainingTimeSeconds.takeIf { it >= 0 })
            estimate.arrivalTimeAtDestination?.let { arrival ->
                obj("arrival") {
                    field("since_epoch_millis", arrival.timeSinceEpochMillis)
                    field("zone_offset_seconds", arrival.zoneOffsetSeconds)
                }
            }
            color("remaining_time_color", estimate.remainingTimeColor)
            color("remaining_distance_color", estimate.remainingDistanceColor)
            field("trip_text", text(estimate.tripText))
            icon("trip_icon", estimate.tripIcon)
        }
}
