// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{Density, DrawCommand, MotionPreference, Point, Viewport};
use lavashell_core::scene::tree::{ContentGeneration, NodeKey};
use librehup_screens_test_support::{DrawnLeaf, Screen, SupportError};
use librehup_vehicle_apps::DriverSide;
use librehup_vehicle_data::{Heading, Position, SensorValues, Speed};

use super::card::parked;
use super::{Shown, TestError, TestResult, WIDE, cruising, driving_states};

const CURVED_ROAD_EDGE_STRIPS: usize = 11;
const CURVED_ROAD_STRIP_VERTICES: usize = 64;
const CURVED_LIGHT_STRIP_VERTICES: usize = 36;

fn assert_no_effect_layers(commands: &[DrawCommand], case: &str) {
    assert!(!commands.is_empty(), "{case} produced no draw commands");
    let count = commands
        .iter()
        .filter(|command| matches!(command, DrawCommand::EffectLayer { .. }))
        .count();
    assert_eq!(count, 0, "{case} emitted {count} EffectLayer commands");
}

fn leaf_has_text(commands: &[DrawCommand], expected: &str) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, DrawCommand::Text { text, .. } if text == expected))
}

fn leaf_is_scene(commands: &[DrawCommand]) -> bool {
    let paths = commands
        .iter()
        .filter(|command| matches!(command, DrawCommand::Path { .. }))
        .count();
    let has_text = commands
        .iter()
        .any(|command| matches!(command, DrawCommand::Text { .. }));
    paths >= 10 && !has_text
}

fn leaf_is_speed_dial(commands: &[DrawCommand]) -> bool {
    leaf_has_text(commands, "110") && leaf_has_text(commands, "240")
}

fn leaf_is_compass(commands: &[DrawCommand]) -> bool {
    leaf_has_text(commands, "202°")
}

fn leaf_is_gear_disc(commands: &[DrawCommand]) -> bool {
    leaf_has_text(commands, "6")
        && commands
            .iter()
            .any(|command| matches!(command, DrawCommand::Circle { .. }))
}

fn find_leaf<'a>(
    leaves: &'a [DrawnLeaf],
    predicate: fn(&[DrawCommand]) -> bool,
    name: &str,
) -> Result<&'a DrawnLeaf, TestError> {
    let mut matching = leaves.iter().filter(|leaf| predicate(&leaf.commands));
    match (matching.next(), matching.next()) {
        (Some(leaf), None) => Ok(leaf),
        (None, _) => Err(SupportError::NotDrawn(name.to_owned()).into()),
        (Some(_), Some(_)) => Err(SupportError::DrawnSeveralTimes(name.to_owned()).into()),
    }
}

struct ClusterLeaves {
    scene: (NodeKey, ContentGeneration),
    speed: (NodeKey, ContentGeneration),
    compass: (NodeKey, ContentGeneration),
    gear: (NodeKey, ContentGeneration),
}

fn cluster_leaves(screen: &Screen) -> Result<ClusterLeaves, TestError> {
    let leaves = screen.leaves();
    let identity = |predicate, name| {
        find_leaf(&leaves, predicate, name).map(|leaf| (leaf.key, leaf.generation.clone()))
    };
    Ok(ClusterLeaves {
        scene: identity(leaf_is_scene, "scene")?,
        speed: identity(leaf_is_speed_dial, "speed dial")?,
        compass: identity(leaf_is_compass, "compass")?,
        gear: identity(leaf_is_gear_disc, "gear disc")?,
    })
}

fn leaf_generation(screen: &Screen, key: NodeKey) -> Option<ContentGeneration> {
    screen
        .leaves()
        .into_iter()
        .find(|leaf| leaf.key == key)
        .map(|leaf| leaf.generation)
}

fn scene_commands(screen: &Screen) -> Result<Vec<DrawCommand>, TestError> {
    let leaves = screen.leaves();
    Ok(find_leaf(&leaves, leaf_is_scene, "scene")?.commands.clone())
}

fn circle_count(commands: &[DrawCommand]) -> usize {
    commands
        .iter()
        .filter(|command| matches!(command, DrawCommand::Circle { .. }))
        .count()
}

fn point_is_finite(point: Point) -> bool {
    point.x.get().is_finite() && point.y.get().is_finite()
}

fn filled_closed_path_vertices(commands: &[DrawCommand]) -> Vec<usize> {
    commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Path {
                start,
                segments,
                closed: true,
                stroke: None,
                ..
            } => {
                assert!(point_is_finite(*start));
                for segment in segments.as_slice() {
                    assert!(segment.points().all(point_is_finite));
                }
                Some(segments.as_slice().len() + 1)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_cluster_and_card_emit_no_effect_layers_across_driving_states() -> TestResult {
    for (index, values) in driving_states()?.into_iter().enumerate() {
        let shown = Shown::new(values, WIDE, DriverSide::Left)?;
        assert_no_effect_layers(&shown.screen.commands(), &format!("driving state {index}"));
    }

    let screen = (Viewport::new(WIDE, Density::ONE), DriverSide::Left);
    let mut braking = Shown::framed(screen, MotionPreference::Full)?;
    braking.send(cruising()?);
    braking.screen.advance(Duration::from_secs(2))?;
    assert_no_effect_layers(&braking.screen.commands(), "cruising full motion");
    let cruising_scene = scene_commands(&braking.screen)?;
    let cruising_circles = circle_count(&cruising_scene);

    braking.send(vec![SensorValues::Speed {
        speed: Speed::new(40.0)?,
        cruise_control: None,
    }]);
    braking.screen.advance(Duration::from_millis(50))?;
    assert_no_effect_layers(&braking.screen.commands(), "braking");
    let braking_scene = scene_commands(&braking.screen)?;
    assert_ne!(braking_scene, cruising_scene);
    assert_eq!(circle_count(&braking_scene), cruising_circles + 1);

    let (cruising_card, _) = Shown::card(cruising()?, DriverSide::Left)?;
    assert_no_effect_layers(&cruising_card.screen.commands(), "cruising card");

    let (parked_card, _) = Shown::card(parked()?, DriverSide::Left)?;
    assert_no_effect_layers(&parked_card.screen.commands(), "parked card");
    Ok(())
}

#[test]
fn steady_cruising_animates_only_the_scene_canvas_without_repainting_dials() -> TestResult {
    let screen = (Viewport::new(WIDE, Density::ONE), DriverSide::Left);
    let mut shown = Shown::framed(screen, MotionPreference::Full)?;
    shown.send(cruising()?);
    shown.screen.advance(Duration::from_secs(3))?;

    let before = cluster_leaves(&shown.screen)?;
    let keys = [
        before.scene.0,
        before.speed.0,
        before.compass.0,
        before.gear.0,
    ];
    for first in 0..keys.len() {
        for second in (first + 1)..keys.len() {
            assert_ne!(keys[first], keys[second]);
        }
    }

    let stats_before = shown.screen.view().stats();
    (0..5).try_for_each(|_| shown.screen.frame())?;
    let stats_after = shown.screen.view().stats();
    assert_eq!(
        stats_after.painted_components,
        stats_before.painted_components
    );

    assert_ne!(
        leaf_generation(&shown.screen, before.scene.0).as_ref(),
        Some(&before.scene.1)
    );
    assert_eq!(
        leaf_generation(&shown.screen, before.speed.0).as_ref(),
        Some(&before.speed.1)
    );
    assert_eq!(
        leaf_generation(&shown.screen, before.compass.0).as_ref(),
        Some(&before.compass.1)
    );
    assert_eq!(
        leaf_generation(&shown.screen, before.gear.0).as_ref(),
        Some(&before.gear.1)
    );

    shown.send(vec![SensorValues::Location {
        position: Position::new(48.021_55, 11.347_29, None)?,
        altitude: None,
        gps_speed: None,
        heading: Some(Heading::new(240.0)?),
    }]);
    (0..2).try_for_each(|_| shown.screen.frame())?;
    assert_ne!(
        leaf_generation(&shown.screen, before.compass.0).as_ref(),
        Some(&before.compass.1)
    );
    Ok(())
}

#[test]
fn straight_and_curved_roads_adapt_strip_tessellation() -> TestResult {
    let screen = (Viewport::new(WIDE, Density::ONE), DriverSide::Left);
    let mut shown = Shown::framed(screen, MotionPreference::Full)?;
    shown.send(cruising()?);
    shown.screen.advance(Duration::from_millis(100))?;

    let straight_scene = scene_commands(&shown.screen)?;
    assert_no_effect_layers(&straight_scene, "straight road");
    let straight_vertices = filled_closed_path_vertices(&straight_scene);
    let straight_quads = straight_vertices
        .iter()
        .filter(|&&count| count == 4)
        .count();
    assert!(straight_quads >= CURVED_ROAD_EDGE_STRIPS + 2);
    assert!(!straight_vertices.contains(&CURVED_ROAD_STRIP_VERTICES));
    assert!(!straight_vertices.contains(&CURVED_LIGHT_STRIP_VERTICES));

    shown.send(vec![SensorValues::Location {
        position: Position::new(48.022_15, 11.348_10, None)?,
        altitude: None,
        gps_speed: None,
        heading: Some(Heading::new(228.0)?),
    }]);
    shown.screen.advance(Duration::from_millis(100))?;

    let curved_scene = scene_commands(&shown.screen)?;
    assert_no_effect_layers(&curved_scene, "curved road");
    let curved_vertices = filled_closed_path_vertices(&curved_scene);
    let curved_quads = curved_vertices.iter().filter(|&&count| count == 4).count();
    let curved_road_strips = curved_vertices
        .iter()
        .filter(|&&count| count == CURVED_ROAD_STRIP_VERTICES)
        .count();
    assert_eq!(curved_road_strips, CURVED_ROAD_EDGE_STRIPS);
    assert!(curved_vertices.contains(&CURVED_LIGHT_STRIP_VERTICES));
    assert!(straight_quads > curved_quads);
    Ok(())
}
