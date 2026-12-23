// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The colour names a theme file may use, with the values the web gives them.

use crate::Colour;

/// Finds a named colour, ignoring case.
///
/// The table spells it "gray", so "grey" is respelt on the way in: CSS accepts both.
pub(crate) fn find(name: &str) -> Option<Colour> {
    let name = name.to_ascii_lowercase().replace("grey", "gray");
    NAMED
        .binary_search_by_key(&name.as_str(), |(known, _)| known)
        .ok()
        .map(|index| NAMED[index].1)
}

// Sorted, because it is searched by bisection.
const NAMED: [(&str, Colour); 140] = [
    ("aliceblue", Colour::hex(0xF0F8FF)),
    ("antiquewhite", Colour::hex(0xFAEBD7)),
    ("aqua", Colour::hex(0x00FFFF)),
    ("aquamarine", Colour::hex(0x7FFFD4)),
    ("azure", Colour::hex(0xF0FFFF)),
    ("beige", Colour::hex(0xF5F5DC)),
    ("bisque", Colour::hex(0xFFE4C4)),
    ("black", Colour::hex(0x000000)),
    ("blanchedalmond", Colour::hex(0xFFEBCD)),
    ("blue", Colour::hex(0x0000FF)),
    ("blueviolet", Colour::hex(0x8A2BE2)),
    ("brown", Colour::hex(0xA52A2A)),
    ("burlywood", Colour::hex(0xDEB887)),
    ("cadetblue", Colour::hex(0x5F9EA0)),
    ("chartreuse", Colour::hex(0x7FFF00)),
    ("chocolate", Colour::hex(0xD2691E)),
    ("coral", Colour::hex(0xFF7F50)),
    ("cornflowerblue", Colour::hex(0x6495ED)),
    ("cornsilk", Colour::hex(0xFFF8DC)),
    ("crimson", Colour::hex(0xDC143C)),
    ("cyan", Colour::hex(0x00FFFF)),
    ("darkblue", Colour::hex(0x00008B)),
    ("darkcyan", Colour::hex(0x008B8B)),
    ("darkgoldenrod", Colour::hex(0xB8860B)),
    ("darkgray", Colour::hex(0xA9A9A9)),
    ("darkgreen", Colour::hex(0x006400)),
    ("darkkhaki", Colour::hex(0xBDB76B)),
    ("darkmagenta", Colour::hex(0x8B008B)),
    ("darkolivegreen", Colour::hex(0x556B2F)),
    ("darkorange", Colour::hex(0xFF8C00)),
    ("darkorchid", Colour::hex(0x9932CC)),
    ("darkred", Colour::hex(0x8B0000)),
    ("darksalmon", Colour::hex(0xE9967A)),
    ("darkseagreen", Colour::hex(0x8FBC8F)),
    ("darkslateblue", Colour::hex(0x483D8B)),
    ("darkslategray", Colour::hex(0x2F4F4F)),
    ("darkturquoise", Colour::hex(0x00CED1)),
    ("darkviolet", Colour::hex(0x9400D3)),
    ("deeppink", Colour::hex(0xFF1493)),
    ("deepskyblue", Colour::hex(0x00BFFF)),
    ("dimgray", Colour::hex(0x696969)),
    ("dodgerblue", Colour::hex(0x1E90FF)),
    ("firebrick", Colour::hex(0xB22222)),
    ("floralwhite", Colour::hex(0xFFFAF0)),
    ("forestgreen", Colour::hex(0x228B22)),
    ("fuchsia", Colour::hex(0xFF00FF)),
    ("gainsboro", Colour::hex(0xDCDCDC)),
    ("ghostwhite", Colour::hex(0xF8F8FF)),
    ("gold", Colour::hex(0xFFD700)),
    ("goldenrod", Colour::hex(0xDAA520)),
    ("gray", Colour::hex(0x808080)),
    ("green", Colour::hex(0x008000)),
    ("greenyellow", Colour::hex(0xADFF2F)),
    ("honeydew", Colour::hex(0xF0FFF0)),
    ("hotpink", Colour::hex(0xFF69B4)),
    ("indianred", Colour::hex(0xCD5C5C)),
    ("indigo", Colour::hex(0x4B0082)),
    ("ivory", Colour::hex(0xFFFFF0)),
    ("khaki", Colour::hex(0xF0E68C)),
    ("lavender", Colour::hex(0xE6E6FA)),
    ("lavenderblush", Colour::hex(0xFFF0F5)),
    ("lawngreen", Colour::hex(0x7CFC00)),
    ("lemonchiffon", Colour::hex(0xFFFACD)),
    ("lightblue", Colour::hex(0xADD8E6)),
    ("lightcoral", Colour::hex(0xF08080)),
    ("lightcyan", Colour::hex(0xE0FFFF)),
    ("lightgoldenrodyellow", Colour::hex(0xFAFAD2)),
    ("lightgray", Colour::hex(0xD3D3D3)),
    ("lightgreen", Colour::hex(0x90EE90)),
    ("lightpink", Colour::hex(0xFFB6C1)),
    ("lightsalmon", Colour::hex(0xFFA07A)),
    ("lightseagreen", Colour::hex(0x20B2AA)),
    ("lightskyblue", Colour::hex(0x87CEFA)),
    ("lightslategray", Colour::hex(0x778899)),
    ("lightsteelblue", Colour::hex(0xB0C4DE)),
    ("lightyellow", Colour::hex(0xFFFFE0)),
    ("lime", Colour::hex(0x00FF00)),
    ("limegreen", Colour::hex(0x32CD32)),
    ("linen", Colour::hex(0xFAF0E6)),
    ("magenta", Colour::hex(0xFF00FF)),
    ("maroon", Colour::hex(0x800000)),
    ("mediumaquamarine", Colour::hex(0x66CDAA)),
    ("mediumblue", Colour::hex(0x0000CD)),
    ("mediumorchid", Colour::hex(0xBA55D3)),
    ("mediumpurple", Colour::hex(0x9370DB)),
    ("mediumseagreen", Colour::hex(0x3CB371)),
    ("mediumslateblue", Colour::hex(0x7B68EE)),
    ("mediumspringgreen", Colour::hex(0x00FA9A)),
    ("mediumturquoise", Colour::hex(0x48D1CC)),
    ("mediumvioletred", Colour::hex(0xC71585)),
    ("midnightblue", Colour::hex(0x191970)),
    ("mintcream", Colour::hex(0xF5FFFA)),
    ("mistyrose", Colour::hex(0xFFE4E1)),
    ("moccasin", Colour::hex(0xFFE4B5)),
    ("navajowhite", Colour::hex(0xFFDEAD)),
    ("navy", Colour::hex(0x000080)),
    ("oldlace", Colour::hex(0xFDF5E6)),
    ("olive", Colour::hex(0x808000)),
    ("olivedrab", Colour::hex(0x6B8E23)),
    ("orange", Colour::hex(0xFFA500)),
    ("orangered", Colour::hex(0xFF4500)),
    ("orchid", Colour::hex(0xDA70D6)),
    ("palegoldenrod", Colour::hex(0xEEE8AA)),
    ("palegreen", Colour::hex(0x98FB98)),
    ("paleturquoise", Colour::hex(0xAFEEEE)),
    ("palevioletred", Colour::hex(0xDB7093)),
    ("papayawhip", Colour::hex(0xFFEFD5)),
    ("peachpuff", Colour::hex(0xFFDAB9)),
    ("peru", Colour::hex(0xCD853F)),
    ("pink", Colour::hex(0xFFC0CB)),
    ("plum", Colour::hex(0xDDA0DD)),
    ("powderblue", Colour::hex(0xB0E0E6)),
    ("purple", Colour::hex(0x800080)),
    ("red", Colour::hex(0xFF0000)),
    ("rosybrown", Colour::hex(0xBC8F8F)),
    ("royalblue", Colour::hex(0x4169E1)),
    ("saddlebrown", Colour::hex(0x8B4513)),
    ("salmon", Colour::hex(0xFA8072)),
    ("sandybrown", Colour::hex(0xF4A460)),
    ("seagreen", Colour::hex(0x2E8B57)),
    ("seashell", Colour::hex(0xFFF5EE)),
    ("sienna", Colour::hex(0xA0522D)),
    ("silver", Colour::hex(0xC0C0C0)),
    ("skyblue", Colour::hex(0x87CEEB)),
    ("slateblue", Colour::hex(0x6A5ACD)),
    ("slategray", Colour::hex(0x708090)),
    ("snow", Colour::hex(0xFFFAFA)),
    ("springgreen", Colour::hex(0x00FF7F)),
    ("steelblue", Colour::hex(0x4682B4)),
    ("tan", Colour::hex(0xD2B48C)),
    ("teal", Colour::hex(0x008080)),
    ("thistle", Colour::hex(0xD8BFD8)),
    ("tomato", Colour::hex(0xFF6347)),
    ("turquoise", Colour::hex(0x40E0D0)),
    ("violet", Colour::hex(0xEE82EE)),
    ("wheat", Colour::hex(0xF5DEB3)),
    ("white", Colour::hex(0xFFFFFF)),
    ("whitesmoke", Colour::hex(0xF5F5F5)),
    ("yellow", Colour::hex(0xFFFF00)),
    ("yellowgreen", Colour::hex(0x9ACD32)),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_in_the_table_can_be_found() {
        for (name, colour) in NAMED {
            assert_eq!(find(name), Some(colour), "{name}");
        }
        assert_eq!(find("goldish"), None);
    }
}
