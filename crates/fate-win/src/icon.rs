// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Bitmaps for the notification area, and the icon handles made from them.

use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, HICON, LR_DEFAULTCOLOR, SM_CXSMICON,
};

/// The sizes the notification area asks for at 100, 125, 150, 175, 200, 250 and 300% scaling.
/// Drawing the icon at each of them means Windows never has to resize it.
pub const TRAY_ICON_SIZES: [u32; 7] = [16, 20, 24, 28, 32, 40, 48];

const HEADER_SIZE: usize = 40;

/// The version `CreateIconFromResourceEx` insists on, however new Windows is.
const RESOURCE_VERSION: u32 = 0x0003_0000;

/// A square bitmap: straight (not premultiplied) RGBA, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconImage {
    size: u32,
    rgba: Vec<u8>,
}

impl IconImage {
    /// A bitmap from its pixels, or `None` when there are not exactly `size` × `size` of them.
    #[must_use]
    pub fn new(size: u32, rgba: Vec<u8>) -> Option<Self> {
        let expected = (size as usize).checked_mul(size as usize)?.checked_mul(4)?;
        (size > 0 && rgba.len() == expected).then_some(Self { size, rgba })
    }

    /// The width and height in pixels.
    #[must_use]
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// The bitmap as an icon resource: a header, the colours bottom row first, then a 1-bit mask.
    ///
    /// The alpha channel does the masking, so the mask stays blank, but it has to be there with
    /// its rows padded or the icon comes out garbled.
    fn to_resource(&self) -> Vec<u8> {
        let size = self.size as usize;
        let mask_stride = size.div_ceil(32) * 4;
        let mut resource = Vec::with_capacity(HEADER_SIZE + self.rgba.len() + mask_stride * size);

        resource.extend((HEADER_SIZE as u32).to_le_bytes());
        resource.extend(self.size.to_le_bytes());
        // Doubled: the header describes the colours and the mask stacked together.
        resource.extend((self.size * 2).to_le_bytes());
        resource.extend(1_u16.to_le_bytes());
        resource.extend(32_u16.to_le_bytes());
        resource.extend(0_u32.to_le_bytes());
        resource.extend((self.rgba.len() as u32).to_le_bytes());
        resource.resize(HEADER_SIZE, 0);

        for row in self.rgba.chunks_exact(size * 4).rev() {
            for &[r, g, b, a] in row.as_chunks().0 {
                resource.extend([b, g, r, a]);
            }
        }

        resource.resize(resource.len() + mask_stride * size, 0);
        resource
    }
}

/// The tray icon drawn at several sizes. The right one is chosen for the taskbar's display, and
/// chosen again when its scaling changes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrayIconImages(Vec<IconImage>);

impl TrayIconImages {
    /// The same drawing at each of the given sizes.
    #[must_use]
    pub fn new(mut images: Vec<IconImage>) -> Self {
        images.sort_by_key(IconImage::size);
        Self(images)
    }

    /// No icon at all: the shell thread still runs, but shows nothing in the notification area.
    #[must_use]
    pub const fn none() -> Self {
        Self(Vec::new())
    }

    /// The exact size, or the nearest larger one, since shrinking looks better than stretching.
    fn best_for(&self, size: u32) -> Option<&IconImage> {
        self.0
            .iter()
            .find(|image| image.size >= size)
            .or_else(|| self.0.last())
    }

    /// The icon for a display, or `None` when there is no drawing to make it from.
    pub(crate) fn icon_for(&self, dpi: u32) -> Option<windows::core::Result<Icon>> {
        let size = tray_icon_size(dpi);
        self.best_for(size).map(|image| Icon::new(image, size))
    }
}

/// The icon size the notification area wants on a display.
#[must_use]
pub fn tray_icon_size(dpi: u32) -> u32 {
    // SAFETY: takes and returns plain numbers.
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) };
    u32::try_from(size)
        .ok()
        .filter(|&size| size > 0)
        .unwrap_or(16)
}

/// An icon handle this process owns.
#[derive(Debug)]
pub(crate) struct Icon(HICON);

impl Icon {
    fn new(image: &IconImage, size: u32) -> windows::core::Result<Self> {
        let size = size.cast_signed();

        // SAFETY: the resource is laid out as the call expects, and Windows copies it.
        let handle = unsafe {
            CreateIconFromResourceEx(
                &image.to_resource(),
                true,
                RESOURCE_VERSION,
                size,
                size,
                LR_DEFAULTCOLOR,
            )
        }?;

        Ok(Self(handle))
    }

    pub(crate) const fn handle(&self) -> HICON {
        self.0
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: the handle came from `CreateIconFromResourceEx` and is destroyed only here.
        if let Err(error) = unsafe { DestroyIcon(self.0) } {
            log::debug!("Could not destroy a tray icon handle: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank(size: u32) -> IconImage {
        IconImage::new(size, vec![0; (size * size * 4) as usize]).unwrap()
    }

    #[test]
    fn a_bitmap_with_the_wrong_number_of_pixels_is_refused() {
        assert_eq!(IconImage::new(16, vec![0; 16 * 16 * 3]), None);
        assert_eq!(IconImage::new(0, Vec::new()), None);
    }

    #[test]
    fn the_resource_is_bottom_up_bgra_with_a_padded_mask() {
        let mut rgba = vec![0; 16];
        rgba[..4].copy_from_slice(&[1, 2, 3, 4]);
        let resource = IconImage::new(2, rgba).unwrap().to_resource();

        assert_eq!(resource[8..12], 4_u32.to_le_bytes(), "height is doubled");
        assert_eq!(resource[48..52], [3, 2, 1, 4], "the top row comes last");
        assert_eq!(resource.len(), 40 + 16 + 2 * 4);
    }

    #[test]
    fn the_nearest_larger_drawing_is_used_before_a_smaller_one() {
        let images = TrayIconImages::new(vec![blank(32), blank(16), blank(24)]);
        let chosen = |size| images.best_for(size).map(IconImage::size);

        assert_eq!(chosen(16), Some(16));
        assert_eq!(chosen(20), Some(24));
        assert_eq!(chosen(48), Some(32));
        assert_eq!(TrayIconImages::none().best_for(16), None);
    }

    #[test]
    fn windows_accepts_the_icon_at_every_tray_size() {
        for size in TRAY_ICON_SIZES {
            assert!(
                Icon::new(&blank(size), size).is_ok(),
                "{size}px was refused"
            );
        }
    }
}
