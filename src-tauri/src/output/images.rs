use crate::storage::ClipItem;
use image::{codecs::jpeg::JpegEncoder, imageops, ImageReader, Rgb, RgbImage, Rgba, RgbaImage};
use std::{
    borrow::Cow,
    io::{BufRead, Cursor, Seek},
};

const MAX_PIXELS: u64 = 32_000_000;
const TOO_LARGE: &str = "Image exceeds pixel limit";

pub(crate) fn dimensions(bytes: &[u8]) -> Result<(u32, u32), String> {
    dimensions_from_reader(Cursor::new(bytes))
}

pub(crate) fn dimensions_from_reader<R: BufRead + Seek>(reader: R) -> Result<(u32, u32), String> {
    let size = ImageReader::new(reader)
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    check_size(size)?;
    Ok(size)
}

pub(crate) fn check_size((width, height): (u32, u32)) -> Result<(), String> {
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(TOO_LARGE.into());
    }
    Ok(())
}

pub(super) struct Compressed {
    pub bytes: Vec<u8>,
    pub jpeg: bool,
    pub has_transparency: bool,
    pub width: u32,
    pub height: u32,
    pub original: (u32, u32),
}

fn white_background(image: &RgbaImage) -> (RgbImage, bool) {
    let mut has_transparency = false;
    let rgb = RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, a] = image.get_pixel(x, y).0;
        has_transparency |= a < 255;
        let alpha = u16::from(a);
        Rgb([r, g, b]
            .map(|channel| ((u16::from(channel) * alpha + 255 * (255 - alpha) + 127) / 255) as u8))
    });
    (rgb, has_transparency)
}

pub(super) fn compress(
    png: Cow<'_, [u8]>,
    target: usize,
    check: impl Fn() -> Result<(), String>,
) -> Result<Compressed, String> {
    let original = dimensions(&png)?;
    let (width, height) = original;
    if png.len() <= target {
        return Ok(Compressed {
            bytes: png.into_owned(),
            jpeg: false,
            has_transparency: false,
            width,
            height,
            original,
        });
    }
    if width.max(height) > u32::from(u16::MAX) {
        return Err(TOO_LARGE.into());
    }
    let (mut image, has_transparency) = white_background(
        &image::load_from_memory(&png)
            .map_err(|e| e.to_string())?
            .into_rgba8(),
    );
    loop {
        let (width, height) = image.dimensions();
        let encode = |quality| {
            check()?;
            let mut bytes = Vec::new();
            JpegEncoder::new_with_quality(&mut bytes, quality)
                .encode_image(&image)
                .map_err(|e| e.to_string())?;
            Ok::<_, String>(bytes)
        };
        let (mut low, mut high) = (40, 92);
        let mut bytes = encode(high)?;
        if bytes.len() > target {
            bytes = encode(low)?;
            if bytes.len() > target {
                if width == 1 && height == 1 {
                    return Err("JPEG exceeds target size".into());
                }
                let scale = (target as f64 / bytes.len() as f64).sqrt().min(0.9);
                let reduce = |n: u32| ((n as f64 * scale) as u32).max(1);
                check()?;
                image = imageops::thumbnail(&image, reduce(width), reduce(height));
                continue;
            }
            while high - low > 1 {
                let quality = low + (high - low) / 2;
                let candidate = encode(quality)?;
                if candidate.len() <= target {
                    low = quality;
                    bytes = candidate;
                } else {
                    high = quality;
                }
            }
        }
        return Ok(Compressed {
            bytes,
            jpeg: true,
            has_transparency,
            width,
            height,
            original,
        });
    }
}

fn canvas(size: (u32, u32), next: (u32, u32), horizontal: bool) -> Result<(u32, u32), String> {
    let (w, h) = size;
    let (width, height) = next;
    let bounds = if horizontal {
        (w.checked_add(width).ok_or(TOO_LARGE)?, h.max(height))
    } else {
        (w.max(width), h.checked_add(height).ok_or(TOO_LARGE)?)
    };
    check_size(bounds)?;
    Ok(bounds)
}

pub(super) fn stitch(
    ids: &[String],
    horizontal: bool,
    load: impl Fn(&str) -> Result<ClipItem, String>,
) -> Result<RgbaImage, String> {
    let mut bounds = (0, 0);
    let mut sizes = Vec::with_capacity(ids.len());
    for id in ids {
        let item = load(id)?;
        let size = dimensions(&super::png(&item)?)?;
        bounds = canvas(bounds, size, horizontal)?;
        sizes.push(size);
    }
    let (width, height) = bounds;
    let mut output = RgbaImage::from_pixel(width, height, Rgba([255; 4]));
    let mut offset = 0;
    for (id, size) in ids.iter().zip(sizes) {
        let item = load(id)?;
        let bytes = super::png(&item)?;
        if dimensions(&bytes)? != size {
            return Err("Image dimensions changed".into());
        }
        let image = image::load_from_memory(&bytes)
            .map_err(|e| e.to_string())?
            .into_rgba8();
        let (w, h) = size;
        let (x, y) = if horizontal {
            (offset, (height - h) / 2)
        } else {
            ((width - w) / 2, offset)
        };
        imageops::replace(&mut output, &image, x.into(), y.into());
        offset += if horizontal { w } else { h };
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clipboard::encode_png,
        storage::{test_support::test_item, ContentType},
    };
    use image::DynamicImage;

    fn encoded(pixels: RgbaImage) -> Vec<u8> {
        encode_png(&DynamicImage::ImageRgba8(pixels)).unwrap()
    }

    #[test]
    fn small_original_is_unchanged_and_transparency_is_white_in_jpeg() {
        let png = encoded(RgbaImage::from_pixel(40, 40, Rgba([255, 0, 0, 0])));
        let original = compress(Cow::Borrowed(&png), png.len(), || Ok(())).unwrap();
        assert!(!original.jpeg && !original.has_transparency);
        assert_eq!(original.bytes, png);
        let mut pixels = RgbaImage::from_pixel(256, 256, Rgba([255, 0, 0, 0]));
        for y in 0..32 {
            for x in 0..256 {
                pixels.put_pixel(x, y, Rgba([(x * y) as u8, (x ^ y) as u8, 0, 255]));
            }
        }
        let file = compress(Cow::Owned(encoded(pixels)), 2048, || Ok(())).unwrap();
        assert!(file.jpeg && file.has_transparency);
        let decoded = image::load_from_memory(&file.bytes).unwrap().into_rgb8();
        let center = decoded.get_pixel(decoded.width() / 2, decoded.height() / 2);
        assert!(center.0.iter().all(|&channel| channel >= 253));
    }

    #[test]
    fn one_translucent_pixel_requires_a_white_background() {
        let mut pixels = RgbaImage::from_pixel(2, 1, Rgba([0, 0, 0, 255]));
        pixels.put_pixel(1, 0, Rgba([0, 0, 0, 254]));
        let (rgb, has_transparency) = white_background(&pixels);
        assert!(has_transparency);
        assert_eq!(rgb.get_pixel(1, 0).0, [1; 3]);
    }

    #[test]
    fn jpeg_meets_each_budget_and_never_enlarges() {
        let mut seed = 42_u32;
        let png = encoded(RgbaImage::from_fn(1024, 768, |_, _| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let [_, r, g, b] = seed.to_le_bytes();
            Rgba([r, g, b, 255])
        }));
        for limit in [200, 500, 1024] {
            let file = compress(Cow::Borrowed(&png), limit * 1024, || Ok(())).unwrap();
            assert!(!file.has_transparency);
            assert!(file.jpeg && file.bytes.len() <= limit * 1024);
            assert!(file.width <= 1024 && file.height <= 768);
            if limit == 200 {
                assert!(file.width < 1024);
            }
            assert_eq!(dimensions(&file.bytes).unwrap(), (file.width, file.height));
        }
    }

    #[test]
    fn stitching_centers_in_selection_order_and_checks_the_whole_canvas() {
        let red = Rgba([255, 0, 0, 255]);
        let blue = Rgba([0, 0, 255, 255]);
        let load = |id: &str| {
            let image = if id == "b" {
                RgbaImage::from_pixel(1, 3, blue)
            } else {
                RgbaImage::from_pixel(3, 1, red)
            };
            Ok(ClipItem {
                content_type: ContentType::Image,
                ..test_item(id, &encoded(image), 1, false, None)
            })
        };
        let ids = ["b".into(), "a".into()];
        let vertical = stitch(&ids, false, load).unwrap();
        assert_eq!(vertical.dimensions(), (3, 4));
        assert_eq!(*vertical.get_pixel(1, 0), blue);
        assert_eq!(*vertical.get_pixel(0, 0), Rgba([255; 4]));
        assert_eq!(*vertical.get_pixel(2, 3), red);
        let horizontal = stitch(&ids, true, load).unwrap();
        assert_eq!(horizontal.dimensions(), (4, 3));
        assert_eq!(*horizontal.get_pixel(0, 2), blue);
        assert_eq!(*horizontal.get_pixel(3, 1), red);
        assert_eq!(*horizontal.get_pixel(3, 2), Rgba([255; 4]));
        assert_eq!(
            canvas((10000, 1), (1, 10000), false).unwrap_err(),
            TOO_LARGE
        );
        assert!(canvas((u32::MAX, 1), (1, 1), true).is_err());
    }
}
