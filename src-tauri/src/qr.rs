const MAX_DECODE_SIDE: u32 = 2048;

pub fn decode(image_bytes: &[u8]) -> Result<Option<String>, String> {
    let image = image::load_from_memory(image_bytes)
        .map_err(|e| format!("Failed to decode the image: {e}"))?;
    let image = if image.width().max(image.height()) > MAX_DECODE_SIDE {
        image.thumbnail(MAX_DECODE_SIDE, MAX_DECODE_SIDE)
    } else {
        image
    };
    let pixels = image.to_rgba8();
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(
        pixels.width() as usize,
        pixels.height() as usize,
        |x, y| {
            let [r, g, b, a] = pixels.get_pixel(x as u32, y as u32).0;
            let luma = (299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b)) / 1000;
            ((luma * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8
        },
    );
    let grids = prepared.detect_grids();
    if grids.is_empty() {
        return Ok(None);
    }
    let mut failure = None;
    for grid in grids {
        match grid.decode() {
            Ok((_, content)) => return Ok(Some(content)),
            Err(e) => failure = Some(e),
        }
    }
    Err(format!(
        "Found a QR code but could not read its content: {}",
        failure.expect("at least one grid failed to decode")
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn qr_png(text: &str, transparent: bool) -> Vec<u8> {
        let code = qrcode::QrCode::new(text.as_bytes()).unwrap();
        let width = code.width();
        let colors = code.to_colors();
        let scale = 6;
        let side = ((width + 8) * scale) as u32;
        let background = if transparent {
            [0, 0, 0, 0]
        } else {
            [255, 255, 255, 255]
        };
        let image = image::RgbaImage::from_fn(side, side, |x, y| {
            let (column, row) = (
                (x as usize / scale).wrapping_sub(4),
                (y as usize / scale).wrapping_sub(4),
            );
            let dark = column < width
                && row < width
                && colors[row * width + column] == qrcode::Color::Dark;
            image::Rgba(if dark { [0, 0, 0, 255] } else { background })
        });
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        png.into_inner()
    }

    #[test]
    fn decodes_qr_codes_on_opaque_and_transparent_backgrounds() {
        let text = "https://clipleaf.app/?utm_source=poster";
        assert_eq!(decode(&qr_png(text, false)).unwrap().as_deref(), Some(text));
        assert_eq!(decode(&qr_png(text, true)).unwrap().as_deref(), Some(text));
    }

    #[test]
    fn images_without_codes_decode_to_none() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(64, 64)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        assert_eq!(decode(&png.into_inner()).unwrap(), None);
        assert!(decode(b"not an image").is_err());
    }
}
