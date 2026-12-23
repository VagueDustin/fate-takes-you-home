// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The tray icon, taken from the icon file the build already draws at each size.

use std::io::Cursor;

use fate_win::icon::{IconImage, TrayIconImages};

const ICON: &[u8] = include_bytes!("../../../src/FateTakesYouHome/Assets/Icons/app.ico");

/// The largest size worth keeping for the notification area.
const LARGEST: u32 = 64;

/// The icon at every size the file has for the tray.
pub(crate) fn images() -> TrayIconImages {
    TrayIconImages::new(entries(ICON).filter_map(decode).collect())
}

/// The images inside an icon file: a six-byte header, then sixteen bytes about each.
fn entries(file: &[u8]) -> impl Iterator<Item = &[u8]> {
    let count = file
        .get(4..6)
        .map_or(0, |count| u16::from_le_bytes([count[0], count[1]]));
    file.get(6..)
        .unwrap_or_default()
        .as_chunks::<16>()
        .0
        .iter()
        .take(count.into())
        .filter_map(|entry| {
            let word = |at: usize| {
                Some(u32::from_le_bytes(entry.get(at..at + 4)?.try_into().ok()?) as usize)
            };
            let (length, start) = (word(8)?, word(12)?);
            file.get(start..start.checked_add(length)?)
        })
}

fn decode(image: &[u8]) -> Option<IconImage> {
    let mut reader = png::Decoder::new(Cursor::new(image)).read_info().ok()?;
    let (size, colour) = (reader.info().width, reader.info().color_type);
    if size > LARGEST || colour != png::ColorType::Rgba {
        return None;
    }
    let mut pixels = vec![0; reader.output_buffer_size()?];
    reader.next_frame(&mut pixels).ok()?;
    IconImage::new(size, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_file_has_the_small_sizes_the_tray_asks_for() {
        let sizes: Vec<u32> = entries(ICON)
            .filter_map(decode)
            .map(|image| image.size())
            .collect();
        for size in [16, 20, 24, 32, 48] {
            assert!(sizes.contains(&size), "{size} is missing from {sizes:?}");
        }
    }

    #[test]
    fn a_damaged_icon_file_is_no_icon_rather_than_a_crash() {
        assert_eq!(entries(&ICON[..40]).filter_map(decode).count(), 0);
        assert_eq!(entries(&[]).count(), 0);
    }
}
