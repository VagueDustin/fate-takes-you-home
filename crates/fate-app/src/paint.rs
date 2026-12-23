// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Hands a resolved theme to a window.

use std::time::Duration;

use fate_theme::{Appearance, ButtonStyle, Colour, PanelEdge, Theme};
use slint::{Color, Image, SharedString};

use crate::ui;

/// Writes every value of `theme` into one window's globals. Each window has its own, so this is
/// called once for each; `sky` is made once and shared.
pub(crate) fn apply(to: &ui::Theme<'_>, theme: &Theme, sky: &Image) {
    let c = &theme.colours;
    to.set_dark(theme.appearance == Appearance::Dark);

    to.set_surface_base(colour(c.surface_base));
    to.set_surface_raised(colour(c.surface_raised));
    to.set_surface_overlay(colour(c.surface_overlay));
    to.set_surface_sunken(colour(c.surface_sunken));
    to.set_surface_highest(colour(c.surface_highest));
    to.set_border_subtle(colour(c.border_subtle));
    to.set_border_default(colour(c.border_default));
    to.set_border_emphasis(colour(c.border_emphasis));
    to.set_text_primary(colour(c.text_primary));
    to.set_text_muted(colour(c.text_muted));
    to.set_text_faint(colour(c.text_faint));
    to.set_text_inverse(colour(c.text_inverse));
    to.set_text_accent(colour(c.text_accent));
    to.set_accent(colour(c.accent_default));
    to.set_accent_hover(colour(c.accent_hover));
    to.set_accent_pressed(colour(c.accent_pressed));
    to.set_accent_subtle(colour(c.accent_subtle));
    to.set_accent_glow(colour(c.accent_glow));
    to.set_success(colour(c.status_success));
    to.set_warning(colour(c.status_warning));
    to.set_danger(colour(c.status_danger));
    to.set_info(colour(c.status_info));
    to.set_shadow(colour(
        Colour::BLACK.with_alpha(theme.backdrop.shadow_opacity),
    ));
    to.set_highlight(colour(c.accent_hover.with_alpha(0.09)));

    let t = &theme.typography;
    to.set_font_display(family(&t.display_family, "Georgia"));
    to.set_font_body(family(&t.body_family, "Segoe UI"));
    to.set_font_mono(family(&t.mono_family, "Consolas"));
    to.set_tracking_wordmark(px(t.tracking_wordmark));
    to.set_tracking_label(px(t.tracking_label));
    to.set_tracking_display(px(t.tracking_display));
    to.set_size_caption(px(t.scaled(t.size_caption)));
    to.set_size_body(px(t.scaled(t.size_body)));
    to.set_size_subtitle(px(t.scaled(t.size_subtitle)));
    to.set_size_title(px(t.scaled(t.size_title)));
    to.set_size_display(px(t.scaled(t.size_display)));

    let s = &theme.shape;
    to.set_radius_sm(px(s.radius_sm));
    to.set_radius_md(px(s.radius_md));
    to.set_radius_lg(px(s.radius_lg));
    to.set_radius_button(px(theme.button_radius().min(18.0)));
    to.set_stroke(px(s.stroke_thickness));
    to.set_flyout_radius(px(s.flyout_radius));
    to.set_flyout_width(px(s.flyout_width));
    to.set_flyout_max_height(px(s.flyout_max_height));

    // `Motion::stilled` has already zeroed the durations when motion is off.
    let m = &theme.motion;
    to.set_motion(m.enabled);
    to.set_hover(ms(m.hover));
    to.set_press(ms(m.press));
    to.set_page(ms(m.page_transition));
    to.set_flyout_open(ms(m.flyout_open));
    to.set_flyout_close(ms(m.flyout_close));
    to.set_stagger(if theme.ornament.stagger_entrances {
        ms(m.stagger_step)
    } else {
        0
    });
    to.set_stagger_max(i32::try_from(m.stagger_max_items).unwrap_or(i32::MAX));
    to.set_flyout_travel(px(m.flyout_travel));
    to.set_flyout_scale_from(px(m.flyout_scale_from));
    let standard = m.standard_easing;
    to.on_ease(move |t| px(standard.sample(f64::from(t))));
    let spring = m.flyout_easing;
    to.on_spring(move |t| px(spring.sample(f64::from(t))));

    to.set_press_scale(if m.enabled {
        px(theme.buttons.press_scale)
    } else {
        1.0
    });
    to.set_active_glow(theme.buttons.active_glow && theme.buttons.style != ButtonStyle::Ghost);
    let button = secondary_button(theme);
    to.set_button_face(colour(button.face));
    to.set_button_face_hover(colour(button.face_hover));
    to.set_button_edge(colour(button.edge));
    to.set_button_edge_hover(colour(button.edge_hover));
    to.set_button_lit(colour(button.lit));
    to.set_button_halo(theme.buttons.style == ButtonStyle::Glow);
    to.set_lit_edges(theme.ornament.panel_edge == PanelEdge::Gradient);
    to.set_gilded_titles(theme.ornament.gradient_display_fill);
    to.set_row_room(px(s.tile_height - ORDINARY_ROW));
    to.set_sky(theme.ornament.starfield);
    to.set_sky_image(sky.clone());
    to.set_shadow_blur(px(theme.backdrop.shadow_blur));
    to.set_shadow_depth(px(theme.backdrop.shadow_depth));
}

/// The `tileHeight` at which a row in the panel is the height it was drawn for.
const ORDINARY_ROW: f64 = 52.0;

/// What an ordinary button is drawn in. The one that is filled looks the same in every style,
/// because it is how a page says which button it means.
struct SecondaryButton {
    face: Colour,
    face_hover: Colour,
    edge: Colour,
    edge_hover: Colour,
    lit: Colour,
}

fn secondary_button(theme: &Theme) -> SecondaryButton {
    let c = &theme.colours;
    // Nothing, in the colour it will turn into, so that fading in does not pass through black.
    let clear = |colour: Colour| colour.with_alpha(0.0);
    let solid = SecondaryButton {
        face: c.surface_overlay,
        face_hover: c.surface_highest,
        edge: c.border_default,
        edge_hover: c.border_emphasis.with_alpha(0.6),
        lit: clear(c.accent_hover),
    };
    match theme.buttons.style {
        ButtonStyle::Engraved => SecondaryButton {
            lit: c.accent_hover.with_alpha(0.09),
            ..solid
        },
        ButtonStyle::Glow => SecondaryButton {
            edge_hover: c.accent_default,
            ..solid
        },
        ButtonStyle::Foil | ButtonStyle::Pill => SecondaryButton {
            face: c.accent_default.with_alpha(0.14),
            face_hover: c.accent_default.with_alpha(0.26),
            edge: c.accent_default.with_alpha(0.45),
            edge_hover: c.accent_hover,
            ..solid
        },
        ButtonStyle::Outline => SecondaryButton {
            face: clear(c.accent_default),
            face_hover: c.accent_default.with_alpha(0.12),
            edge_hover: c.accent_default,
            ..solid
        },
        ButtonStyle::Ghost => SecondaryButton {
            face: clear(c.surface_highest),
            edge: clear(c.border_default),
            edge_hover: c.border_default,
            ..solid
        },
    }
}

/// A theme colour as Slint's.
pub(crate) fn colour(from: Colour) -> Color {
    Color::from_argb_u8(from.a, from.r, from.g, from.b)
}

/// A measurement as Slint takes it.
pub(crate) fn px(value: f64) -> f32 {
    value as f32
}

fn ms(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

/// A font family, or one every copy of Windows has when the theme leaves it blank.
fn family(name: &str, otherwise: &str) -> SharedString {
    if name.trim().is_empty() {
        otherwise
    } else {
        name
    }
    .into()
}
