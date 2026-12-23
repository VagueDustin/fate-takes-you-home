// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Who the application is, as far as Windows can tell.

/// Keeps every copy of the publisher's applications in one namespace. The C# application used the
/// same prefix, so the two versions see each other and never run side by side.
const NAMESPACE: &str = "VagueDustinEnterprises";

/// The names an application goes by: its mutex, messages, window class and autostart entry.
///
/// Passed in everywhere rather than being a constant, so that a preview build with a key of its
/// own can never answer for, wake or replace the installed application.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AppIdentity {
    /// The machine-readable name, also the name of the autostart entry.
    pub key: String,
    /// The name people see.
    pub product_name: String,
}

impl AppIdentity {
    /// An identity with this key and product name.
    #[must_use]
    pub fn new(key: impl Into<String>, product_name: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            product_name: product_name.into(),
        }
    }

    /// Session-scoped: two people signed in at once each get a copy of their own, which is right
    /// because the settings and the protected token are per user anyway.
    pub(crate) fn mutex_name(&self) -> String {
        format!(r"Local\{NAMESPACE}.{}.Instance", self.key)
    }

    pub(crate) fn activation_message(&self) -> String {
        format!("{NAMESPACE}.{}.Activate", self.key)
    }

    pub(crate) fn window_class(&self) -> String {
        format!("{NAMESPACE}.{}.Shell", self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_keys_share_no_name_windows_knows_them_by() {
        let installed = AppIdentity::new("LongTable", "Long Table");
        let preview = AppIdentity::new("LongTable.Preview", "Long Table");

        assert_ne!(installed.mutex_name(), preview.mutex_name());
        assert_ne!(installed.activation_message(), preview.activation_message());
        assert_ne!(installed.window_class(), preview.window_class());
    }

    #[test]
    fn the_names_are_the_ones_the_wpf_version_used() {
        let app = AppIdentity::new("LongTable", "Long Table");

        assert_eq!(
            app.mutex_name(),
            r"Local\VagueDustinEnterprises.LongTable.Instance"
        );
        assert_eq!(
            app.activation_message(),
            "VagueDustinEnterprises.LongTable.Activate"
        );
    }
}
