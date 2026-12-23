// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the editor's lists hold, worked out from a draft.

use fate_theme::{
    Advice, CURVE_NAMES, ColourRole, Easing, Knob, KnobKind, KnobSection, KnobValue, RadialWash,
    RoleGroup, Severity, Theme, ThemeDocument, curve_place, washes_match,
};
use slint::{ModelRc, SharedString, VecModel};

use crate::paint::{colour, px};
use crate::ui::{AdviceData, KnobData, KnobLook, RoleData};

/// Where the numbers for the layers of light behind the page begin. The roles come first.
const FIRST_WASH: usize = 100;

/// A colour the picker can be opened on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Swatch {
    Role(ColourRole),
    /// One layer of the light behind the page.
    Wash(usize),
}

impl Swatch {
    pub(super) fn from_id(id: i32) -> Option<Self> {
        let id = usize::try_from(id).ok()?;
        match id.checked_sub(FIRST_WASH) {
            Some(layer) => Some(Self::Wash(layer)),
            None => ColourRole::ALL.get(id).copied().map(Self::Role),
        }
    }

    pub(super) fn id(self) -> i32 {
        let id = match self {
            Self::Role(role) => ColourRole::ALL
                .iter()
                .position(|other| *other == role)
                .unwrap_or_default(),
            Self::Wash(layer) => FIRST_WASH + layer,
        };
        i32::try_from(id).unwrap_or(-1)
    }

    /// Its colour in a theme, or nothing when the layer has gone.
    pub(super) fn colour(self, theme: &Theme) -> Option<fate_theme::Colour> {
        match self {
            Self::Role(role) => Some(theme.colours.get(role)),
            Self::Wash(layer) => Some(theme.colours.depth_wash.get(layer)?.colour),
        }
    }
}

/// Every colour that can be changed, under its headings. `inherited` is the light behind the page
/// that the theme would have without its own.
pub(super) fn roles(
    document: &ThemeDocument,
    theme: &Theme,
    inherited: &[RadialWash],
    advice: &[Advice],
) -> Vec<RoleData> {
    let declared = document.colours.as_ref();
    let mut rows = Vec::new();
    for group in RoleGroup::ALL {
        rows.push(heading(group.title()));
        rows.extend(group.roles().map(|role| RoleData {
            header: false,
            id: Swatch::Role(role).id(),
            title: role.name().into(),
            detail: role.purpose().into(),
            colour: colour(theme.colours.get(role)),
            hex: theme.colours.get(role).to_css().into(),
            trouble: advice.iter().any(|advice| advice.role == Some(role)),
            own: declared.is_some_and(|colours| colours.get(role).is_some()),
            resets: SharedString::default(),
        }));
    }
    if theme.ornament.depth_wash && !theme.colours.depth_wash.is_empty() {
        const NAMES: [&str; 3] = ["Nearest light", "Second light", "Third light"];
        rows.push(heading("Light behind the page"));
        // A stack with more lights in it, or fewer, can only go back as a whole.
        let one_by_one = washes_match(&theme.colours.depth_wash, inherited);
        rows.extend(
            theme
                .colours
                .depth_wash
                .iter()
                .enumerate()
                .map(|(layer, wash)| RoleData {
                    header: false,
                    id: Swatch::Wash(layer).id(),
                    title: NAMES.get(layer).map_or_else(
                        || format!("Light {}", layer + 1).into(),
                        |name| (*name).into(),
                    ),
                    detail: if one_by_one {
                        "Fades from its middle to nothing"
                    } else {
                        "Goes back together with the other lights"
                    }
                    .into(),
                    colour: colour(wash.colour),
                    hex: wash.colour.to_css().into(),
                    trouble: false,
                    own: !one_by_one || inherited.get(layer) != Some(wash),
                    resets: if one_by_one { "" } else { "All the lights" }.into(),
                }),
        );
    }
    rows
}

fn heading(title: &str) -> RoleData {
    RoleData {
        header: true,
        id: -2,
        title: title.into(),
        ..RoleData::default()
    }
}

/// The knobs of a section. `before` is the same list as it was, whose choices are used again: new
/// ones would look like a change.
pub(super) fn knobs(
    section: KnobSection,
    document: &ThemeDocument,
    theme: &Theme,
    before: &[KnobData],
) -> Vec<KnobData> {
    Knob::of(section)
        .map(|knob| {
            let id = id_of(knob);
            let value = knob.read(theme);
            let mut row = KnobData {
                id,
                title: knob.title().into(),
                detail: knob.detail().into(),
                text: knob.say(value).into(),
                own: knob.is_declared(document),
                ..KnobData::default()
            };
            let options = |names: &[&str]| {
                before
                    .iter()
                    .find(|old| old.id == id)
                    .map_or_else(|| words(names), |old| old.options.clone())
            };
            match knob.kind() {
                KnobKind::Range {
                    minimum,
                    maximum,
                    step,
                } => {
                    row.look = KnobLook::Range;
                    (row.minimum, row.maximum, row.step) = (px(minimum), px(maximum), px(step));
                }
                KnobKind::Choice(names) => {
                    row.look = KnobLook::Choice;
                    row.options = options(names);
                }
                KnobKind::Curve => {
                    row.look = KnobLook::Curve;
                    row.options = options(CURVE_NAMES);
                }
                KnobKind::Switch => row.look = KnobLook::Switch,
            }
            match value {
                KnobValue::Number(number) => row.value = px(number),
                KnobValue::Choice(index) => row.current = place(index),
                KnobValue::Curve(curve) => {
                    row.current = place(curve_place(curve));
                    row.curve = graph(curve).into();
                }
                KnobValue::Switch(on) => row.on = on,
            }
            row
        })
        .collect()
}

/// Has a curve show the field it is written in, even while it matches a preset.
pub(super) fn write_out(knobs: &mut [KnobData], writing: Knob) {
    if let Some(row) = knobs.iter_mut().find(|row| row.id == id_of(writing)) {
        row.current = place(CURVE_NAMES.len() - 1);
    }
}

pub(super) fn knob(id: i32) -> Option<Knob> {
    Knob::ALL.get(usize::try_from(id).ok()?).copied()
}

fn id_of(knob: Knob) -> i32 {
    place(
        Knob::ALL
            .iter()
            .position(|other| *other == knob)
            .unwrap_or_default(),
    )
}

fn place(index: usize) -> i32 {
    i32::try_from(index).unwrap_or(-1)
}

fn words(names: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from_iter(
        names.iter().map(|name| SharedString::from(*name)),
    ))
}

/// A curve as path commands on a 100 by 100 grid, with room above and below for one that goes too
/// far.
fn graph(curve: Easing) -> String {
    const STEPS: u32 = 32;
    const ROOM: f64 = 0.35;
    let mut path = String::new();
    for step in 0..=STEPS {
        let t = f64::from(step) / f64::from(STEPS);
        let height = (curve.sample(t) + ROOM) / (1.0 + 2.0 * ROOM);
        let word = if step == 0 { 'M' } else { 'L' };
        path.push_str(&format!(
            "{word}{:.1},{:.1} ",
            t * 100.0,
            (1.0 - height.clamp(0.0, 1.0)) * 100.0
        ));
    }
    path
}

pub(super) fn advice(found: &[Advice]) -> Vec<AdviceData> {
    found
        .iter()
        .map(|advice| AdviceData {
            title: advice.title.as_str().into(),
            detail: advice.detail.as_str().into(),
            fixable: advice.remedy.is_some(),
            serious: advice.severity == Severity::Error,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use fate_theme::ThemeRepository;

    use super::*;

    #[test]
    fn every_colour_and_knob_is_found_again_by_its_number() {
        let repository = ThemeRepository::new("nowhere");
        let document = ThemeDocument::default();
        let theme = repository.resolve_draft(&document);
        let rows = roles(&document, &theme, &theme.colours.depth_wash, &[]);
        let colours: Vec<&RoleData> = rows.iter().filter(|row| !row.header).collect();
        assert_eq!(colours.len(), ColourRole::ALL.len() + 3);
        for row in colours {
            let swatch = Swatch::from_id(row.id).unwrap();
            assert_eq!(swatch.id(), row.id);
            assert_eq!(swatch.colour(&theme).unwrap().to_css(), row.hex.as_str());
        }
        assert_eq!(Swatch::from_id(-1), None);
        assert!(knob(-1).is_none());
        for section in [
            KnobSection::Shape,
            KnobSection::Type,
            KnobSection::Motion,
            KnobSection::Ornament,
        ] {
            for row in knobs(section, &document, &theme, &[]) {
                assert_eq!(knob(row.id).unwrap().title(), row.title.as_str());
            }
        }
    }

    /// The rows for the lights of a draft that changes some of them.
    fn lights(
        change: impl FnOnce(&mut fate_theme::ColoursDocument, &[RadialWash]),
    ) -> Vec<RoleData> {
        let repository = ThemeRepository::new("nowhere");
        let mut document = ThemeDocument::default();
        let inherited = repository.inherited_wash(&document);
        change(document.colours.get_or_insert_default(), &inherited);
        assert_eq!(repository.inherited_wash(&document), inherited);
        let theme = repository.resolve_draft(&document);
        roles(&document, &theme, &inherited, &[])
            .into_iter()
            .filter(|row| matches!(Swatch::from_id(row.id), Some(Swatch::Wash(_))))
            .collect()
    }

    #[test]
    fn only_a_light_that_was_changed_can_go_back() {
        let own = |rows: &[RoleData]| rows.iter().map(|row| row.own).collect::<Vec<_>>();
        let red = fate_theme::Colour::rgb(0x99, 0, 0);
        assert_eq!(own(&lights(|_, _| {})), [false; 3]);
        let rows = lights(|colours, inherited| colours.set_wash_colour(inherited, 1, red));
        assert_eq!(own(&rows), [false, true, false]);
        assert_eq!(rows[1].resets, "");

        let rows = lights(|colours, inherited| colours.set_wash_colour(&inherited[..2], 1, red));
        assert_eq!(own(&rows), [true; 2]);
        assert_eq!(rows[0].resets, "All the lights");
    }

    #[test]
    fn a_knob_that_did_not_change_makes_an_equal_row() {
        let repository = ThemeRepository::new("nowhere");
        let document = ThemeDocument::default();
        let theme = repository.resolve_draft(&document);
        let first = knobs(KnobSection::Motion, &document, &theme, &[]);
        let second = knobs(KnobSection::Motion, &document, &theme, &first);
        assert!(first == second);
    }

    #[test]
    fn a_curve_that_overshoots_still_fits_its_graph() {
        for curve in [Easing::FATE_SPRING, Easing::new(0.0, -4.0, 1.0, 6.0)] {
            let numbers = graph(curve);
            assert!(numbers.starts_with("M0.0,"));
            assert!(!numbers.contains('-'), "{numbers}");
        }
    }
}
