// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the colour roles are called and what they are for, in words for the person choosing them.

use crate::colours::ColourRole;

/// Roles that are chosen together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoleGroup {
    /// Everything that sits behind something else.
    Backgrounds,
    /// Words.
    Text,
    /// What can be pressed.
    Accent,
    /// Edges.
    Lines,
    /// How things are.
    Status,
}

impl RoleGroup {
    /// Every group, in the order to show them.
    pub const ALL: [Self; 5] = [
        Self::Backgrounds,
        Self::Text,
        Self::Accent,
        Self::Lines,
        Self::Status,
    ];

    /// The heading over the group.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Backgrounds => "Backgrounds",
            Self::Text => "Text",
            Self::Accent => "Accent",
            Self::Lines => "Lines",
            Self::Status => "Status",
        }
    }

    /// The roles in the group.
    pub fn roles(self) -> impl Iterator<Item = ColourRole> {
        ColourRole::ALL
            .iter()
            .copied()
            .filter(move |role| role.group() == self)
    }
}

impl ColourRole {
    /// Which roles it belongs with.
    #[must_use]
    pub const fn group(self) -> RoleGroup {
        match self {
            Self::SurfaceBase
            | Self::SurfaceRaised
            | Self::SurfaceOverlay
            | Self::SurfaceSunken
            | Self::SurfaceHighest => RoleGroup::Backgrounds,
            Self::TextPrimary
            | Self::TextMuted
            | Self::TextFaint
            | Self::TextInverse
            | Self::TextAccent => RoleGroup::Text,
            Self::AccentDefault
            | Self::AccentHover
            | Self::AccentPressed
            | Self::AccentSubtle
            | Self::AccentGlow => RoleGroup::Accent,
            Self::BorderSubtle | Self::BorderDefault | Self::BorderEmphasis => RoleGroup::Lines,
            Self::StatusLive
            | Self::StatusSuccess
            | Self::StatusWarning
            | Self::StatusDanger
            | Self::StatusInfo => RoleGroup::Status,
        }
    }

    /// What to call it, on its own and in a sentence.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::SurfaceBase => "Page",
            Self::SurfaceRaised => "Cards",
            Self::SurfaceOverlay => "Tiles and buttons",
            Self::SurfaceSunken => "Fields",
            Self::SurfaceHighest => "Under the pointer",
            Self::BorderSubtle => "Faint lines",
            Self::BorderDefault => "Edges",
            Self::BorderEmphasis => "Focus ring",
            Self::TextPrimary => "Main text",
            Self::TextMuted => "Quiet text",
            Self::TextFaint => "Faint text",
            Self::TextInverse => "Text on the accent",
            Self::TextAccent => "Accent text",
            Self::AccentDefault => "Accent",
            Self::AccentHover => "Accent, lit",
            Self::AccentPressed => "Accent, pressed",
            Self::AccentSubtle => "Accent tint",
            Self::AccentGlow => "Glow",
            Self::StatusLive => "Live",
            Self::StatusSuccess => "Well",
            Self::StatusWarning => "Warning",
            Self::StatusDanger => "Wrong",
            Self::StatusInfo => "Working",
        }
    }

    /// Where it is seen.
    #[must_use]
    pub const fn purpose(self) -> &'static str {
        match self {
            Self::SurfaceBase => "Behind everything",
            Self::SurfaceRaised => "Settings cards and theme cards",
            Self::SurfaceOverlay => "Devices, buttons, menus and dialogs",
            Self::SurfaceSunken => "Where you type, and empty switches",
            Self::SurfaceHighest => "What the pointer is on",
            Self::BorderSubtle => "Hairlines inside a panel",
            Self::BorderDefault => "Around cards, tiles, buttons and fields",
            Self::BorderEmphasis => "Around whatever the keyboard is on",
            Self::TextPrimary => "Names, titles and values",
            Self::TextMuted => "Explanations and second lines",
            Self::TextFaint => "Hints in empty fields, and what is switched off",
            Self::TextInverse => "The words on a filled button",
            Self::TextAccent => "What is on, and the page you are looking at",
            Self::AccentDefault => "Anything that can be pressed or is on",
            Self::AccentHover => "The accent with the pointer on it",
            Self::AccentPressed => "The accent held down",
            Self::AccentSubtle => "Behind what is chosen",
            Self::AccentGlow => "The halo round what is on",
            Self::StatusLive => "Something running this moment",
            Self::StatusSuccess => "Connected, and finished without trouble",
            Self::StatusWarning => "Needs a look",
            Self::StatusDanger => "Failures, and buttons that delete",
            Self::StatusInfo => "Connecting, and waiting for an answer",
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_role_is_in_one_group_and_has_a_name_of_its_own() {
        let grouped: Vec<ColourRole> = RoleGroup::ALL
            .into_iter()
            .flat_map(RoleGroup::roles)
            .collect();
        assert_eq!(grouped.len(), ColourRole::ALL.len());
        let names: HashSet<&str> = grouped.iter().map(|role| role.name()).collect();
        assert_eq!(names.len(), grouped.len());
    }
}
