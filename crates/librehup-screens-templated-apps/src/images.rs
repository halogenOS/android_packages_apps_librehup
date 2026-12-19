// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::Cursor;
use std::sync::{Arc, Mutex, PoisonError};

use lavashell_core::image::ImageContent;
use lavashell_core::prelude::{Color, Gamut, Image, PixelFormat, PixelSize};
use librehup_templated_apps::ImageKey;
use num_traits::ToPrimitive;
use png::{BitDepth, ColorType, Decoder, Transformations};

use crate::draw::{IconRole, MINIMUM_LIGHTNESS_GAP, oklab_lightness};

const OPAQUE_SAMPLE_ALPHA: u8 = 128;
const TRANSLUCENT_SAMPLE_ALPHA: u8 = 32;
const MONOCHROME_DISTANCE_SQ: f64 = 0.08 * 0.08;
const MAX_IMAGE_SIDE: u32 = 1024;
const MAX_TINTED_ENTRIES: usize = 128;

#[derive(Clone, Default)]
pub struct TemplateImages {
    entries: Arc<HashMap<ImageKey, Image>>,
    cache: Arc<Mutex<ImageCache>>,
}

#[derive(Default)]
struct ImageCache {
    decoded: HashMap<ImageKey, CachedDecode>,
    tinted: HashMap<(ImageKey, [u8; 4]), Option<Image>>,
}

enum CachedDecode {
    Unreadable,
    Multicolor,
    Pixels(DecodedImage),
}

struct DecodedImage {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
    monochrome_lightness: Option<f64>,
}

impl TemplateImages {
    #[must_use]
    pub fn get(&self, key: ImageKey) -> Option<&Image> {
        self.entries.get(&key)
    }

    pub(crate) fn resolve(
        &self,
        key: ImageKey,
        role: IconRole,
        explicit_tint: Option<Color>,
        background: Color,
        ink: Color,
    ) -> Option<Image> {
        let base = self.entries.get(&key)?;
        if explicit_tint.is_none() && role == IconRole::Picture {
            return Some(base.clone());
        }
        let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let cache = &mut *guard;
        let needs_pixels = explicit_tint.is_some();
        let cached = match cache.decoded.entry(key) {
            Entry::Occupied(occupied) => {
                let slot = occupied.into_mut();
                if needs_pixels && matches!(slot, CachedDecode::Multicolor) {
                    *slot = match decode_rgba8(base) {
                        Some(decoded) => CachedDecode::Pixels(decoded),
                        None => CachedDecode::Unreadable,
                    };
                }
                slot
            }
            Entry::Vacant(vacant) => {
                let state = match decode_rgba8(base) {
                    None => CachedDecode::Unreadable,
                    Some(decoded) if !needs_pixels && decoded.monochrome_lightness.is_none() => {
                        CachedDecode::Multicolor
                    }
                    Some(decoded) => CachedDecode::Pixels(decoded),
                };
                vacant.insert(state)
            }
        };
        let CachedDecode::Pixels(decoded) = cached else {
            return Some(base.clone());
        };
        let tint = match explicit_tint {
            Some(tint) => Some(tint),
            None => decoded
                .monochrome_lightness
                .filter(|&lightness| {
                    (lightness - oklab_lightness(background)).abs() < MINIMUM_LIGHTNESS_GAP
                })
                .map(|_| ink),
        };
        let Some(tint) = tint else {
            return Some(base.clone());
        };
        let tint_rgba = color_to_rgba8(tint);
        if let Some(tinted) = cache.tinted.get(&(key, tint_rgba)) {
            return Some(tinted.clone().unwrap_or_else(|| base.clone()));
        }
        let tinted = tint_pixels(decoded, tint_rgba);
        if cache.tinted.len() >= MAX_TINTED_ENTRIES {
            cache.tinted.clear();
        }
        let stored = cache.tinted.entry((key, tint_rgba)).or_insert(tinted);
        Some(stored.clone().unwrap_or_else(|| base.clone()))
    }
}

impl FromIterator<(ImageKey, Image)> for TemplateImages {
    fn from_iter<I: IntoIterator<Item = (ImageKey, Image)>>(images: I) -> Self {
        Self {
            entries: Arc::new(images.into_iter().collect()),
            cache: Arc::new(Mutex::new(ImageCache::default())),
        }
    }
}

impl PartialEq for TemplateImages {
    fn eq(&self, other: &Self) -> bool {
        self.entries.len() == other.entries.len()
            && (self.entries.iter())
                .all(|(key, image)| other.entries.get(key).map(Image::id) == Some(image.id()))
    }
}

fn decode_rgba8(image: &Image) -> Option<DecodedImage> {
    let declared = image.dimensions();
    let (width, height, pixels) = match image.content() {
        ImageContent::Pixels { pixels, format } => {
            let (width, height) = declared;
            if width == 0 || height == 0 || width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
                return None;
            }
            let straight = match format {
                PixelFormat::StraightSrgbRgba8 => pixels.to_vec(),
                PixelFormat::PremultipliedSrgbRgba8 => {
                    pixels.iter().copied().map(unpremultiply_pixel).collect()
                }
            };
            (width, height, straight)
        }
        ImageContent::EncodedFile(bytes) => decode_png_rgba8(bytes, declared)?,
    };
    let expected = usize::try_from(u64::from(width) * u64::from(height)).ok()?;
    if pixels.len() != expected {
        return None;
    }
    let monochrome_lightness = analyze_monochrome(&pixels);
    Some(DecodedImage {
        width,
        height,
        pixels,
        monochrome_lightness,
    })
}

fn decode_png_rgba8(bytes: &[u8], declared: (u32, u32)) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    let mut decoder = Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(
        Transformations::EXPAND | Transformations::STRIP_16 | Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let header = reader.info();
    let (header_width, header_height) = (header.width, header.height);
    if header_width == 0
        || header_height == 0
        || header_width > MAX_IMAGE_SIDE
        || header_height > MAX_IMAGE_SIDE
        || (header_width, header_height) != declared
    {
        return None;
    }
    let buffer_size = reader.output_buffer_size()?;
    let mut buffer = vec![0_u8; buffer_size];
    let info = reader.next_frame(&mut buffer).ok()?;
    if info.width != header_width
        || info.height != header_height
        || info.bit_depth != BitDepth::Eight
    {
        return None;
    }
    let frame = buffer.get(..info.buffer_size())?;
    let pixels = match info.color_type {
        ColorType::Rgba => frame.as_chunks::<4>().0.to_vec(),
        ColorType::Rgb => frame
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[r, g, b]| [r, g, b, u8::MAX])
            .collect(),
        ColorType::Grayscale => frame.iter().map(|&g| [g, g, g, u8::MAX]).collect(),
        ColorType::GrayscaleAlpha => frame
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[g, a]| [g, g, g, a])
            .collect(),
        ColorType::Indexed => return None,
    };
    Some((info.width, info.height, pixels))
}

fn analyze_monochrome(pixels: &[[u8; 4]]) -> Option<f64> {
    let threshold = if pixels
        .iter()
        .any(|&[.., alpha]| alpha >= OPAQUE_SAMPLE_ALPHA)
    {
        OPAQUE_SAMPLE_ALPHA
    } else {
        TRANSLUCENT_SAMPLE_ALPHA
    };
    let mut count = 0_usize;
    let (mut sum_l, mut sum_a, mut sum_b) = (0.0, 0.0, 0.0);
    for &pixel in pixels {
        if pixel[3] >= threshold {
            let [l, a, b] = pixel_oklab(pixel);
            sum_l += l;
            sum_a += a;
            sum_b += b;
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    let count_f = count.to_f64()?;
    let (mean_l, mean_a, mean_b) = (sum_l / count_f, sum_a / count_f, sum_b / count_f);
    let matching = pixels
        .iter()
        .copied()
        .filter(|&pixel| {
            if pixel[3] < threshold {
                return false;
            }
            let [l, a, b] = pixel_oklab(pixel);
            let (dl, da, db) = (l - mean_l, a - mean_a, b - mean_b);
            dl * dl + da * da + db * db <= MONOCHROME_DISTANCE_SQ
        })
        .count();
    (matching.saturating_mul(100) >= count.saturating_mul(95)).then_some(mean_l)
}

fn pixel_oklab([r, g, b, _]: [u8; 4]) -> [f64; 3] {
    Color::encoded(
        [
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
        ],
        1.0,
        Gamut::Srgb,
    )
    .to_oklab()
}

fn unpremultiply_pixel([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    if a == 0 {
        return [0, 0, 0, 0];
    }
    if a == u8::MAX {
        return [r, g, b, a];
    }
    let alpha = u16::from(a);
    let unpremultiply = |channel: u8| {
        let value = ((u16::from(channel) * 255 + alpha / 2) / alpha).min(255);
        u8::try_from(value).unwrap_or(u8::MAX)
    };
    [unpremultiply(r), unpremultiply(g), unpremultiply(b), a]
}

fn color_to_rgba8(color: Color) -> [u8; 4] {
    let [a, r, g, b] = color.to_argb8().to_be_bytes();
    [r, g, b, a]
}

fn scale_byte(first: u8, second: u8) -> u8 {
    let scaled = (u16::from(first) * u16::from(second) + 127) / 255;
    u8::try_from(scaled).unwrap_or(u8::MAX)
}

fn tint_pixels(decoded: &DecodedImage, [tint_r, tint_g, tint_b, tint_a]: [u8; 4]) -> Option<Image> {
    let mut bytes = Vec::with_capacity(decoded.pixels.len().checked_mul(4)?);
    for &[.., alpha] in &decoded.pixels {
        let out_alpha = scale_byte(alpha, tint_a);
        if out_alpha == 0 {
            bytes.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            bytes.extend_from_slice(&[tint_r, tint_g, tint_b, out_alpha]);
        }
    }
    Image::from_pixels(
        bytes,
        PixelSize::new(decoded.width, decoded.height),
        PixelFormat::StraightSrgbRgba8,
    )
    .ok()
}
