// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

pub mod motion;
mod painted;
mod wallpaper;

use std::error::Error;
use std::fmt::{Display, Formatter};
use std::time::Duration;

use lavashell_core::prelude::{
    Color, Dp, DrawCommand, FrameTime, Icon, Image, InputEvent, InputTime, Point, Rect,
    SceneBuilder, Segment, Size, TextMeasurer, TextStyle, TouchId, TouchSample, View, Viewport,
};
use lavashell_core::scene::tree::{ContentGeneration, LeafContent, NodeKey};
use lavashell_core::ui::{NodeTag, ViewTag};
use lavashell_core::view::frame_into_at;
use lavashell_test_fixtures::{FrameFailure, WithoutFailures};

pub use painted::{
    OutlineOnScreen, PaintedFill, drawn_icon_paths, fill_index_around, has_stroke_around,
    icon_outlines, icon_path_indices, nearly_equal, rects_nearly_equal, stroke_index_around,
};
pub use wallpaper::Wallpaper;

const REFRESH: Duration = Duration::from_nanos(16_666_667);

const SETTLING_FRAMES: u32 = 2;

const FINGER: TouchId = TouchId { seat: 0, point: 0 };

pub struct HalfWidthText;

impl TextMeasurer for HalfWidthText {
    fn measure(&mut self, text: &str, style: &TextStyle<Dp>, width: Dp) -> Size {
        let advance: Dp = text.chars().map(|_| style.size / 2.0).sum();
        let lines = if advance > width && width > Dp::ZERO {
            (advance.get() / width.get()).ceil()
        } else {
            1.0
        };
        Size::new(advance.min(width), style.size * lines)
    }
}

#[must_use]
pub fn encloses(outer: Rect, inner: Rect) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

#[derive(Debug)]
pub enum SupportError {
    Frame(FrameFailure),
    NotComposed(NodeTag),
    NotDrawn(String),
    DrawnSeveralTimes(String),
    StillMoving { frames: u32 },
}

impl Display for SupportError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Frame(_) => formatter.write_str("a frame of the view failed"),
            Self::NotComposed(tag) => write!(formatter, "{tag:?} is not composed"),
            Self::NotDrawn(text) => write!(formatter, "{text} is not drawn"),
            Self::DrawnSeveralTimes(text) => write!(formatter, "{text} is drawn several times"),
            Self::StillMoving { frames } => {
                write!(
                    formatter,
                    "the view still needs a frame after {frames} frames"
                )
            }
        }
    }
}

impl Error for SupportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Frame(failure) => Some(failure),
            Self::NotComposed(_)
            | Self::NotDrawn(_)
            | Self::DrawnSeveralTimes(_)
            | Self::StillMoving { .. } => None,
        }
    }
}

impl From<FrameFailure> for SupportError {
    fn from(failure: FrameFailure) -> Self {
        Self::Frame(failure)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkLayer {
    pub opacity: f64,
    pub outline: OutlineOnScreen,
    pub surface: Option<PaintedFill>,
    pub covered_by: Option<PaintedFill>,
}

impl InkLayer {
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.covered_by.is_none() && 0.0 < self.opacity && self.opacity < 1.0
    }

    #[must_use]
    pub fn lies_on_its_surface(&self) -> bool {
        self.surface.is_some_and(|surface| {
            surface.color.alpha() > 0.0 && surface.outline.lines_up_with(&self.outline)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkLayers {
    pub resting: Option<InkLayer>,
    pub hovered: Option<InkLayer>,
    pub left: Option<InkLayer>,
    pub touched: Option<InkLayer>,
    pub lifted: Option<InkLayer>,
}

impl InkLayers {
    #[must_use]
    pub fn follow_the_pointer(&self) -> bool {
        let shown = |layer: Option<InkLayer>| layer.is_some_and(|layer| layer.is_visible());
        [self.resting, self.left, self.lifted]
            .into_iter()
            .all(|layer| !shown(layer))
            && shown(self.hovered)
            && shown(self.touched)
    }

    #[must_use]
    pub fn lie_on_their_surface(&self) -> bool {
        [self.hovered, self.touched]
            .iter()
            .all(|layer| layer.is_some_and(|layer| layer.lies_on_its_surface()))
    }

    #[must_use]
    pub fn shrink_their_surface_while_touched(&self) -> bool {
        let surface = |layer: Option<InkLayer>| layer.and_then(|layer| layer.surface);
        match (surface(self.touched), surface(self.hovered)) {
            (Some(touched), Some(hovered)) => {
                (touched.outline).is_shrunk_about_the_centre_of(&hovered.outline)
            }
            _ => false,
        }
    }
}

pub struct DrawnLeaf {
    pub key: NodeKey,
    pub generation: ContentGeneration,
    pub commands: Vec<DrawCommand>,
}

pub struct Screen {
    view: View,
    viewport: Viewport,
    scene: SceneBuilder,
    presented: Duration,
    sequence: u64,
}

impl Screen {
    #[must_use]
    pub fn new(view: View, viewport: Viewport) -> Self {
        Self {
            view,
            viewport,
            scene: SceneBuilder::default(),
            presented: Duration::ZERO,
            sequence: 0,
        }
    }

    #[must_use]
    pub fn view(&self) -> &View {
        &self.view
    }

    pub fn set_viewport(&mut self, viewport: Viewport) {
        self.viewport = viewport;
    }

    /// # Errors
    /// Returns an error when the frame fails.
    pub fn frame(&mut self) -> Result<(), SupportError> {
        self.presented += REFRESH;
        self.sequence += 1;
        let timing = FrameTime {
            now: self.presented,
            presentation: self.presented,
            delta: REFRESH,
            refresh: Some(REFRESH),
            sequence: self.sequence,
        };
        let mut text = HalfWidthText;
        frame_into_at(
            &mut self.view,
            self.viewport,
            &mut text,
            timing,
            &mut self.scene,
        )
        .without_failures()?;
        Ok(())
    }

    /// # Errors
    /// Returns an error when a frame fails.
    pub fn advance(&mut self, motion: Duration) -> Result<(), SupportError> {
        (0..Self::frames_in(motion)).try_for_each(|_| self.frame())
    }

    #[must_use]
    pub fn frames_in(motion: Duration) -> u128 {
        motion.as_nanos().div_ceil(REFRESH.as_nanos())
    }

    /// # Errors
    /// Returns an error when a frame fails or the screen still moves after them.
    pub fn settle(&mut self, motion: Duration) -> Result<(), SupportError> {
        let moving = Self::frames_in(motion);
        let frames =
            u32::try_from(moving).map_or(u32::MAX, |moving| moving.saturating_add(SETTLING_FRAMES));
        for _ in 0..frames {
            self.frame()?;
            if !self.view.needs_frame() && self.scene_is_still() {
                return Ok(());
            }
        }
        Err(SupportError::StillMoving { frames })
    }

    /// # Errors
    /// Returns an error when a frame fails or a motion still runs or waits after them.
    pub fn come_to_rest(&mut self, motion: Duration) -> Result<(), SupportError> {
        let frames = Self::frames_in(motion);
        for _ in 0..frames {
            self.frame()?;
            if self.is_at_rest() {
                return Ok(());
            }
        }
        Err(SupportError::StillMoving {
            frames: u32::try_from(frames).unwrap_or(u32::MAX),
        })
    }

    /// # Errors
    /// Returns an error when a frame fails or nothing is composed with `tag` after one.
    pub fn follow<T: ViewTag + Clone>(
        &mut self,
        tag: &T,
        motion: Duration,
    ) -> Result<Vec<Rect>, SupportError> {
        let mut path = Vec::new();
        for _ in 0..Self::frames_in(motion) {
            self.frame()?;
            path.push(self.bounds(tag)?);
            if self.is_at_rest() {
                break;
            }
        }
        Ok(path)
    }

    /// # Errors
    /// Returns an error when a frame fails or nothing is composed with `tag` after them.
    pub fn after_frames<T: ViewTag + Clone>(
        &mut self,
        tag: &T,
        frames: usize,
    ) -> Result<Rect, SupportError> {
        for _ in 0..frames {
            self.frame()?;
        }
        self.bounds(tag)
    }

    fn is_at_rest(&self) -> bool {
        !self.view.needs_frame() && self.view.next_deadline().is_none() && self.scene_is_still()
    }

    fn scene_is_still(&self) -> bool {
        self.scene.snapshot().next_change(self.presented).is_none()
    }

    /// # Errors
    /// Returns an error when nothing is composed with `tag`.
    pub fn bounds<T: ViewTag + Clone>(&self, tag: &T) -> Result<Rect, SupportError> {
        (self.view.bounds_of(tag))
            .ok_or_else(|| SupportError::NotComposed(NodeTag::new(tag.clone())))
    }

    #[must_use]
    pub fn commands(&self) -> Vec<DrawCommand> {
        self.scene.snapshot().at(self.presented).commands()
    }

    #[must_use]
    pub fn leaves(&self) -> Vec<DrawnLeaf> {
        let snapshot = self.scene.snapshot();
        snapshot
            .at(self.presented)
            .paint_order()
            .leaves()
            .map(|leaf| DrawnLeaf {
                key: leaf.key,
                generation: leaf.content.generation().clone(),
                commands: leaf.content.commands().to_vec(),
            })
            .collect()
    }

    #[must_use]
    pub fn images(&self) -> Vec<(Image, Rect)> {
        let snapshot = self.scene.snapshot();
        let leaves = snapshot.at(self.presented).paint_order().leaves();
        leaves
            .filter_map(|leaf| match leaf.content {
                LeafContent::Image(image) => {
                    let destination = image.destination();
                    let corners = [destination.origin(), destination.bottom_right()];
                    let bounds =
                        Rect::bounding(corners.map(|corner| leaf.world.map_point(corner)))?;
                    Some((image.image().clone(), bounds))
                }
                LeafContent::Packet(_) | LeafContent::Stream(_) => None,
            })
            .collect()
    }

    #[must_use]
    pub fn fills_at(&self, at: Point) -> Vec<PaintedFill> {
        painted::fills_at(&self.commands(), at)
    }

    #[must_use]
    pub fn path_bounds_inside(&self, container: Rect) -> Option<Rect> {
        painted::path_bounds_inside(&self.commands(), container)
    }

    #[must_use]
    pub fn text_bounds_inside(&self, expected: &str, container: Rect) -> Option<Rect> {
        painted::text_bounds_inside(&self.commands(), expected, container)
    }

    #[must_use]
    pub fn texts_inside(&self, container: Rect) -> Vec<(String, Rect)> {
        painted::texts_inside(&self.commands(), container)
    }

    #[must_use]
    pub fn fill_bounds_inside(&self, container: Rect) -> Vec<Rect> {
        painted::fill_bounds_inside(&self.commands(), container)
    }

    #[must_use]
    pub fn fills_inside(&self, container: Rect) -> Vec<PaintedFill> {
        painted::fills_inside(&self.commands(), container)
    }

    #[must_use]
    pub fn drawn_icon_paths(&self, icon: &Icon) -> Vec<(Point, Vec<Segment>)> {
        painted::drawn_icon_paths(&self.commands(), icon)
    }

    #[must_use]
    pub fn has_stroke_around(&self, target: Rect, expected: Color) -> bool {
        painted::has_stroke_around(&self.commands(), target, expected)
    }

    /// # Errors
    /// Returns an error when nothing is composed with `tag`.
    pub fn fills_at_centre_of<T: ViewTag + Clone>(
        &self,
        tag: &T,
    ) -> Result<Vec<PaintedFill>, SupportError> {
        Ok(self.fills_at(self.bounds(tag)?.center()))
    }

    /// # Errors
    /// Returns an error when the last frame did not draw `text` exactly once.
    pub fn measured(&self, text: &str, width: Dp) -> Result<Size, SupportError> {
        let mut styles = self
            .commands()
            .into_iter()
            .filter_map(|command| match command {
                DrawCommand::Text {
                    text: drawn, style, ..
                } if drawn == text => Some(style),
                _ => None,
            });
        match (styles.next(), styles.next()) {
            (Some(style), None) => Ok(HalfWidthText.measure(text, &style, width)),
            (None, _) => Err(SupportError::NotDrawn(text.to_owned())),
            (Some(_), Some(_)) => Err(SupportError::DrawnSeveralTimes(text.to_owned())),
        }
    }

    /// # Errors
    /// Returns an error when nothing is composed with `tag`.
    pub fn tap<T: ViewTag + Clone>(&mut self, tag: &T) -> Result<(), SupportError> {
        let at = self.bounds(tag)?.center();
        self.tap_at(at);
        Ok(())
    }

    pub fn tap_at(&mut self, at: Point) {
        self.view.input(InputEvent::Press(at));
        self.view.input(InputEvent::Release(at));
    }

    /// # Errors
    /// Returns an error when nothing is composed with `tag`.
    pub fn hover<T: ViewTag + Clone>(&mut self, tag: &T) -> Result<(), SupportError> {
        let at = self.bounds(tag)?.center();
        self.view.input(InputEvent::Move(at));
        Ok(())
    }

    /// # Errors
    /// Returns an error when nothing is composed with `tag`.
    pub fn touch_down<T: ViewTag + Clone>(&mut self, tag: &T) -> Result<(), SupportError> {
        let at = self.bounds(tag)?.center();
        self.view.input(InputEvent::TouchDown(TouchSample::finger(
            FINGER,
            at,
            InputTime(self.presented),
        )));
        Ok(())
    }

    /// # Errors
    /// Returns an error when nothing is composed with `tag`.
    pub fn touch_up<T: ViewTag + Clone>(&mut self, tag: &T) -> Result<(), SupportError> {
        let at = self.bounds(tag)?.center();
        self.view.input(InputEvent::TouchUp(TouchSample::finger(
            FINGER,
            at,
            InputTime(self.presented),
        )));
        Ok(())
    }

    /// # Errors
    /// Returns an error when nothing is composed with `tag`.
    pub fn ink_layer<T: ViewTag + Clone>(
        &self,
        tag: &T,
        ink: Color,
    ) -> Result<Option<InkLayer>, SupportError> {
        let fills = self.fills_at_centre_of(tag)?;
        let topmost =
            (fills.iter()).rposition(|fill| fill.has_the_hue_of(ink) && !fill.is_opaque());
        let Some((under, [layer, over @ ..])) = topmost.map(|index| fills.split_at(index)) else {
            return Ok(None);
        };
        Ok(Some(InkLayer {
            opacity: layer.color.alpha(),
            outline: layer.outline,
            surface: under.last().copied(),
            covered_by: over.iter().find(|fill| fill.is_opaque()).copied(),
        }))
    }

    /// # Errors
    /// Returns an error when nothing is composed with `tag` or a frame fails.
    pub fn long_press<T: ViewTag + Clone>(
        &mut self,
        tag: &T,
        held: Duration,
    ) -> Result<(), SupportError> {
        self.touch_down(tag)?;
        self.advance(held)?;
        self.touch_up(tag)
    }

    /// # Errors
    /// Returns an error when nothing is composed with `tag` or a frame fails or keeps moving
    /// after `change`.
    pub fn ink_layers<T: ViewTag + Clone>(
        &mut self,
        tag: &T,
        ink: Color,
        change: Duration,
    ) -> Result<InkLayers, SupportError> {
        let resting = self.ink_layer(tag, ink)?;
        self.hover(tag)?;
        self.settle(change)?;
        let hovered = self.ink_layer(tag, ink)?;
        self.view.input(InputEvent::Leave);
        self.settle(change)?;
        let left = self.ink_layer(tag, ink)?;
        self.touch_down(tag)?;
        self.settle(change)?;
        let touched = self.ink_layer(tag, ink)?;
        self.touch_up(tag)?;
        self.settle(change)?;
        let lifted = self.ink_layer(tag, ink)?;
        Ok(InkLayers {
            resting,
            hovered,
            left,
            touched,
            lifted,
        })
    }

    /// # Errors
    /// Returns an error when the frame fails.
    pub fn swipe(&mut self, from: Point, to: Point) -> Result<(), SupportError> {
        let pressed = InputTime(self.presented);
        self.view.input(InputEvent::TouchDown(TouchSample::finger(
            FINGER, from, pressed,
        )));
        self.frame()?;
        let moved = InputTime(self.presented);
        self.view.input(InputEvent::TouchMove(TouchSample::finger(
            FINGER, to, moved,
        )));
        self.view
            .input(InputEvent::TouchUp(TouchSample::finger(FINGER, to, moved)));
        Ok(())
    }

    /// # Errors
    /// Returns an error when a frame fails.
    pub fn drag_and_hold(
        &mut self,
        from: Point,
        to: Point,
        held: Duration,
    ) -> Result<(), SupportError> {
        let pressed = InputTime(self.presented);
        self.view.input(InputEvent::TouchDown(TouchSample::finger(
            FINGER, from, pressed,
        )));
        self.frame()?;
        let moved = InputTime(self.presented);
        self.view.input(InputEvent::TouchMove(TouchSample::finger(
            FINGER, to, moved,
        )));
        self.advance(held)?;
        let lifted = InputTime(self.presented);
        self.view
            .input(InputEvent::TouchUp(TouchSample::finger(FINGER, to, lifted)));
        Ok(())
    }

    pub fn input(&mut self, event: InputEvent) {
        self.view.input(event);
    }
}
