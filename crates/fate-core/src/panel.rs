// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the tray panel says when it has nothing to show.

/// How the connection stands, as far as the panel cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelConnection {
    /// Trying for the first time, or not trying yet.
    Connecting,
    /// Up.
    Connected,
    /// Lost, and trying again.
    Reconnecting,
    /// Given up.
    Failed,
}

/// Where the placeholder's button goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceholderAction {
    /// The settings page.
    OpenSettings,
    /// The browser, to pin something.
    ChoosePins,
}

impl PlaceholderAction {
    /// The button's label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OpenSettings => "Open settings",
            Self::ChoosePins => "Choose what appears here",
        }
    }
}

/// What the panel shows instead of tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placeholder<'a> {
    /// The headline.
    pub title: &'static str,
    /// The explanation.
    pub detail: &'a str,
    /// What to do about it.
    pub action: PlaceholderAction,
}

/// The placeholder, or `None` when there are tiles or a layout to show.
///
/// `status` is the connection's own message.
#[must_use]
pub fn placeholder(
    is_configured: bool,
    connection: PanelConnection,
    has_content: bool,
    status: &str,
) -> Option<Placeholder<'_>> {
    if !is_configured {
        return Some(Placeholder {
            title: "Not connected yet",
            detail: "Add your Home Assistant address and access token to get started.",
            action: PlaceholderAction::OpenSettings,
        });
    }
    let title = match connection {
        PanelConnection::Connected if has_content => return None,
        PanelConnection::Connected => {
            return Some(Placeholder {
                title: "Nothing pinned yet",
                detail: "Pin the lights, scenes and automations you reach for most, and they \
                         will appear here.",
                action: PlaceholderAction::ChoosePins,
            });
        }
        PanelConnection::Failed => "Could not connect",
        PanelConnection::Reconnecting => "Reconnecting",
        PanelConnection::Connecting => "Connecting",
    };
    Some(Placeholder {
        title,
        detail: status,
        action: PlaceholderAction::OpenSettings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_explains_itself_only_while_it_has_nothing_to_show() {
        let title = |configured, connection, content| {
            placeholder(configured, connection, content, "Refused.").map(|p| (p.title, p.detail))
        };
        use PanelConnection::{Connected, Failed};
        assert_eq!(
            title(false, Connected, true).unwrap().0,
            "Not connected yet"
        );
        assert_eq!(title(true, Connected, true), None);
        assert_eq!(
            title(true, Connected, false).unwrap().0,
            "Nothing pinned yet"
        );
        assert_eq!(
            title(true, Failed, true),
            Some(("Could not connect", "Refused."))
        );
    }
}
