use crate::storage::ClipItem;
use image::{codecs::jpeg::JpegEncoder, imageops, ImageReader, RgbImage, Rgba, RgbaImage};
use std::io::{self, BufRead, BufWriter, Cursor, Seek, Write};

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

const QUALITIES: [u8; 3] = [88, 70, 60];

pub(super) struct Compression {
    pub(super) pixels: RgbImage,
    thumbnail: Option<RgbImage>,
    has_transparency: bool,
    original: (u32, u32),
    original_bytes: usize,
    previous: Option<usize>,
    tier: usize,
}

fn white_background(image: RgbaImage) -> (RgbImage, bool) {
    let (width, height) = image.dimensions();
    let mut pixels = image.into_raw();
    let mut has_transparency = false;
    for index in 0..pixels.len() / 4 {
        let alpha = u16::from(pixels[index * 4 + 3]);
        has_transparency |= alpha < 255;
        for channel in 0..3 {
            let value = u16::from(pixels[index * 4 + channel]);
            pixels[index * 3 + channel] = ((value * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
        }
    }
    pixels.truncate(pixels.len() / 4 * 3);
    (
        RgbImage::from_raw(width, height, pixels).unwrap(),
        has_transparency,
    )
}

fn fits(original: usize, previous: Option<usize>, bytes: usize) -> bool {
    match previous {
        Some(last) => bytes * 5 <= last * 4,
        None => bytes * 10 <= original * 9,
    }
}

struct JpegOutput<'a> {
    bytes: Vec<u8>,
    check: &'a dyn Fn() -> Result<(), String>,
}

impl Write for JpegOutput<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (self.check)().map_err(io::Error::other)?;
        self.bytes.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn jpeg(
    image: &RgbImage,
    quality: u8,
    check: &dyn Fn() -> Result<(), String>,
) -> Result<Vec<u8>, String> {
    let mut output = BufWriter::new(JpegOutput {
        bytes: Vec::new(),
        check,
    });
    JpegEncoder::new_with_quality(&mut output, quality)
        .encode_image(image)
        .map_err(|e| e.to_string())?;
    output
        .into_inner()
        .map(|output| output.bytes)
        .map_err(|e| e.to_string())
}

fn scaled_size((width, height): (u32, u32), limit: u32) -> (u32, u32) {
    let longest = width.max(height);
    let scale = |n: u32| ((n * limit + longest / 2) / longest).max(1);
    (scale(width), scale(height))
}

impl Compression {
    pub(super) fn new(bytes: &[u8]) -> Result<Self, String> {
        let original = dimensions(bytes)?;
        if original.0.max(original.1) > u32::from(u16::MAX) {
            return Err(TOO_LARGE.into());
        }
        let image = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
        let (pixels, has_transparency) = if image.color().has_alpha() {
            white_background(image.into_rgba8())
        } else {
            (image.into_rgb8(), false)
        };
        Ok(Self {
            pixels,
            thumbnail: None,
            has_transparency,
            original,
            original_bytes: bytes.len(),
            previous: None,
            tier: 0,
        })
    }

    fn thumbnail(&mut self) -> &RgbImage {
        self.thumbnail.get_or_insert_with(|| {
            let (width, height) = scaled_size(self.original, 1600);
            imageops::thumbnail(&self.pixels, width, height)
        })
    }

    pub(super) fn remaining(&self) -> bool {
        self.tier < QUALITIES.len()
    }

    pub(super) fn next(
        &mut self,
        token: u32,
        check: impl Fn() -> Result<(), String>,
    ) -> Result<Option<(super::ImagePreview, Vec<u8>)>, String> {
        while self.remaining() {
            check()?;
            let tier = self.tier;
            self.tier += 1;
            let quality = QUALITIES[tier];
            if tier == 2 && self.original.0.max(self.original.1) > 1600 {
                self.thumbnail();
                self.pixels = self.thumbnail.take().unwrap();
                check()?;
            }
            let file = jpeg(&self.pixels, quality, &check)?;
            check()?;
            if !fits(self.original_bytes, self.previous, file.len()) {
                continue;
            }
            self.previous = Some(file.len());
            let (width, height) = self.pixels.dimensions();
            let thumbnail;
            let preview = if width.max(height) > 1600 {
                thumbnail = jpeg(self.thumbnail(), quality, &check)?;
                &thumbnail
            } else {
                &file
            };
            let preview = super::ImagePreview {
                token,
                tier: Some(tier),
                url: format!(
                    "data:image/jpeg;base64,{}",
                    data_encoding::BASE64.encode(preview)
                ),
                bytes: file.len(),
                width,
                height,
                original_bytes: self.original_bytes,
                original_width: self.original.0,
                original_height: self.original.1,
                has_transparency: self.has_transparency,
            };
            return Ok(Some((preview, file)));
        }
        Ok(None)
    }
}

type Size = (u32, u32);

fn layout(sizes: &[Size], horizontal: bool, align: bool) -> Result<(Size, Vec<Size>), String> {
    let mut items: Vec<(u64, u64)> = sizes
        .iter()
        .map(|&(width, height)| {
            if horizontal {
                (height.into(), width.into())
            } else {
                (width.into(), height.into())
            }
        })
        .collect();
    let full = items.iter().map(|item| item.0).max().unwrap_or(0);
    if align {
        for (side, length) in &mut items {
            *length = ((*length * full * 2 + *side) / (*side * 2)).max(1);
            *side = full;
        }
    }
    let total: u64 = items.iter().map(|item| item.1).sum();
    let mut limit = full;
    if u128::from(full) * u128::from(total) > u128::from(MAX_PIXELS) {
        limit = (((MAX_PIXELS * full) as f64 / total as f64).sqrt() as u64).max(1);
        for (side, length) in &mut items {
            *side = (*side * limit / full).max(1);
            *length = (*length * limit / full).max(1);
        }
    }
    let total: u64 = items.iter().map(|item| item.1).sum();
    let size = |side: u64, length: u64| -> Result<Size, String> {
        let side = u32::try_from(side).map_err(|_| TOO_LARGE)?;
        let length = u32::try_from(length).map_err(|_| TOO_LARGE)?;
        Ok(if horizontal {
            (length, side)
        } else {
            (side, length)
        })
    };
    let bounds = size(limit, total)?;
    check_size(bounds)?;
    let sizes = items
        .into_iter()
        .map(|(side, length)| size(side, length))
        .collect::<Result<_, _>>()?;
    Ok((bounds, sizes))
}

pub(super) fn stitch(
    ids: &[String],
    horizontal: bool,
    align: bool,
    load: impl Fn(&str) -> Result<ClipItem, String>,
) -> Result<RgbaImage, String> {
    let mut sources = Vec::with_capacity(ids.len());
    for id in ids {
        let item = load(id)?;
        sources.push(dimensions(&super::png(&item)?)?);
    }
    let ((width, height), sizes) = layout(&sources, horizontal, align)?;
    let mut output = RgbaImage::from_pixel(width, height, Rgba([255; 4]));
    let mut offset = 0;
    for ((id, source), (w, h)) in ids.iter().zip(sources).zip(sizes) {
        let item = load(id)?;
        let bytes = super::png(&item)?;
        if dimensions(&bytes)? != source {
            return Err("Image dimensions changed".into());
        }
        let mut image = image::load_from_memory(&bytes)
            .map_err(|e| e.to_string())?
            .into_rgba8();
        if source != (w, h) {
            image = imageops::resize(&image, w, h, imageops::FilterType::CatmullRom);
        }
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
    fn compression_filters_against_the_input_then_the_last_visible_tier() {
        assert!(!fits(1000, None, 1001));
        assert!(!fits(1000, None, 901));
        assert!(fits(1000, None, 900));
        assert!(!fits(1000, Some(900), 721));
        assert!(fits(1000, Some(900), 720));
        let png = encoded(RgbaImage::from_pixel(40, 40, Rgba([255, 0, 0, 0])));
        assert!(Compression::new(&png)
            .unwrap()
            .next(1, || Ok(()))
            .unwrap()
            .is_none());
    }

    #[test]
    fn transparency_is_white_in_jpeg() {
        let mut pixels = RgbaImage::from_pixel(256, 256, Rgba([255, 0, 0, 0]));
        for y in 0..32 {
            for x in 0..256 {
                pixels.put_pixel(x, y, Rgba([(x * y) as u8, (x ^ y) as u8, 0, 255]));
            }
        }
        let mut source = Compression::new(&encoded(pixels)).unwrap();
        let (preview, file) = source.next(1, || Ok(())).unwrap().unwrap();
        assert!(preview.has_transparency);
        let decoded = image::load_from_memory(&file).unwrap().into_rgb8();
        let center = decoded.get_pixel(decoded.width() / 2, decoded.height() / 2);
        assert!(center.0.iter().all(|&channel| channel >= 253));
    }

    #[test]
    fn one_translucent_pixel_requires_a_white_background() {
        let mut pixels = RgbaImage::from_pixel(2, 1, Rgba([0, 0, 0, 255]));
        pixels.put_pixel(1, 0, Rgba([0, 0, 0, 254]));
        let (rgb, has_transparency) = white_background(pixels);
        assert!(has_transparency);
        assert_eq!(rgb.get_pixel(1, 0).0, [1; 3]);
    }

    #[test]
    fn smallest_only_reduces_long_edges_above_1600() {
        for (width, height, expected) in [
            (2000, 1300, (1600, 1040)),
            (400, 2000, (320, 1600)),
            (1600, 60, (1600, 60)),
            (300, 200, (300, 200)),
        ] {
            let mut source = Compression {
                pixels: RgbImage::new(width, height),
                thumbnail: None,
                original: (width, height),
                original_bytes: 1_000_000,
                has_transparency: false,
                previous: None,
                tier: 2,
            };
            let (preview, file) = source.next(1, || Ok(())).unwrap().unwrap();
            assert_eq!(preview.tier, Some(2));
            assert_eq!(dimensions(&file).unwrap(), expected);
            assert!(!source.remaining());
        }
    }

    #[test]
    fn stitch_layout_matches_the_frontend_formula() {
        let mixed = [(1290, 2796), (1920, 1080), (80, 40)];
        assert_eq!(
            layout(&mixed, false, true).unwrap(),
            ((1920, 6201), vec![(1920, 4161), (1920, 1080), (1920, 960)])
        );
        assert_eq!(
            layout(&mixed, false, false).unwrap(),
            ((1920, 3916), mixed.to_vec())
        );
        assert_eq!(
            layout(&mixed, true, true).unwrap(),
            (
                (11644, 2747),
                vec![(1267, 2747), (4883, 2747), (5494, 2747)]
            )
        );
        let phones = [(1290, 2796); 12];
        assert_eq!(
            layout(&phones, false, true).unwrap(),
            ((1109, 28836), vec![(1109, 2403); 12])
        );
        assert!(layout(&[(1, 32_000_000); 2], false, true).is_err());
    }

    #[test]
    fn stitching_scales_to_the_largest_side_and_centers_original_sizes() {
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
        let vertical = stitch(&ids, false, false, load).unwrap();
        assert_eq!(vertical.dimensions(), (3, 4));
        assert_eq!(*vertical.get_pixel(1, 0), blue);
        assert_eq!(*vertical.get_pixel(0, 0), Rgba([255; 4]));
        assert_eq!(*vertical.get_pixel(2, 3), red);
        let horizontal = stitch(&ids, true, false, load).unwrap();
        assert_eq!(horizontal.dimensions(), (4, 3));
        assert_eq!(*horizontal.get_pixel(0, 2), blue);
        assert_eq!(*horizontal.get_pixel(3, 1), red);
        assert_eq!(*horizontal.get_pixel(3, 2), Rgba([255; 4]));
        let aligned = stitch(&ids, false, true, load).unwrap();
        assert_eq!(aligned.dimensions(), (3, 10));
        assert_eq!(*aligned.get_pixel(0, 8), blue);
        assert_eq!(*aligned.get_pixel(2, 9), red);
    }
}
