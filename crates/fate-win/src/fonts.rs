// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The typefaces installed for this user.

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWriteCreateFactory, IDWriteFactory, IDWriteFont1,
    IDWriteFontFamily, IDWriteLocalizedStrings,
};
use windows::core::{BOOL, Interface, w};

/// One family of typefaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFamily {
    /// The name programs ask for it by.
    pub name: String,
    /// Whether every letter is as wide as every other.
    pub monospaced: bool,
}

/// Every installed family that has letters in it, in alphabetical order. One that is all symbols
/// is left out: an interface written in it could not be read, nor put right again.
///
/// It looks inside every font there is, so it does not belong on the thread that draws.
///
/// # Errors
///
/// When Windows cannot list them.
pub fn families() -> windows::core::Result<Vec<FontFamily>> {
    let mut collection = None;

    // SAFETY: the out parameter is live for the call, and everything after is reference counted.
    let collection = unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        factory.GetSystemFontCollection(&raw mut collection, false)?;
        collection.ok_or_else(windows::core::Error::empty)?
    };

    // SAFETY: only indexes below the count are asked for.
    let mut families: Vec<FontFamily> = unsafe {
        (0..collection.GetFontFamilyCount())
            // One broken font should not hide the rest.
            .filter_map(|index| describe(&collection.GetFontFamily(index).ok()?).ok()?)
            .collect()
    };
    families.sort_by_cached_key(|family| family.name.to_lowercase());
    families.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    Ok(families)
}

fn describe(family: &IDWriteFontFamily) -> windows::core::Result<Option<FontFamily>> {
    // SAFETY: no pointers are passed.
    let (font, names) = unsafe {
        let font = family.GetFirstMatchingFont(
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
        )?;
        (font, family.GetFamilyNames()?)
    };
    // SAFETY: as above.
    if unsafe { font.IsSymbolFont() }.as_bool() {
        return Ok(None);
    }
    let name = name(&names)?;
    // Fonts that start with an at sign are for writing downwards.
    if name.is_empty() || name.starts_with('@') {
        return Ok(None);
    }
    Ok(Some(FontFamily {
        name,
        // SAFETY: as above.
        monospaced: font
            .cast::<IDWriteFont1>()
            .is_ok_and(|font| unsafe { font.IsMonospacedFont() }.as_bool()),
    }))
}

/// The English name, which is the one theme files use, or the first there is.
fn name(names: &IDWriteLocalizedStrings) -> windows::core::Result<String> {
    let (mut index, mut exists) = (0, BOOL::default());

    // SAFETY: the out parameters are live, and the buffer has room for the terminator Windows adds.
    unsafe {
        names.FindLocaleName(w!("en-us"), &raw mut index, &raw mut exists)?;
        if !exists.as_bool() {
            index = 0;
        }
        let mut text = vec![0_u16; names.GetStringLength(index)? as usize + 1];
        names.GetString(index, &mut text)?;
        text.pop();
        Ok(String::from_utf16_lossy(&text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_faces_that_come_with_windows_are_listed_once_and_in_order() {
        let families = families().unwrap();
        let find = |name: &str| {
            families
                .iter()
                .filter(|f| f.name == name)
                .collect::<Vec<_>>()
        };
        assert!(matches!(find("Consolas")[..], [family] if family.monospaced));
        assert!(matches!(find("Segoe UI")[..], [family] if !family.monospaced));
        assert!(find("Wingdings").is_empty());
        assert!(families.is_sorted_by_key(|family| family.name.to_lowercase()));
    }
}
