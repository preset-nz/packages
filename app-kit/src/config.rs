//! Which of the menu standard's built-in items an app shows, from one TOML file the app
//! builds in (`include_str!("../menu.toml")`). Design: guidance
//! `projects/app-kit/design/menu-config.md`.
//!
//! Only on and off: labels, accelerators and positions belong to the standard. A missing key
//! takes the default (on for the document commands and Settings, off for the opt-in
//! `edit.select_all`); an unknown key is an error, so a typo fails the app's own test instead
//! of silently doing nothing.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct FileSlots {
    pub new: bool,
    pub open: bool,
    pub open_recent: bool,
    pub close: bool,
    pub save: bool,
    pub save_as: bool,
    pub revert: bool,
}

impl Default for FileSlots {
    fn default() -> Self {
        FileSlots {
            new: true,
            open: true,
            open_recent: true,
            close: true,
            save: true,
            save_as: true,
            revert: true,
        }
    }
}

impl FileSlots {
    /// The slots that only make sense with a [`Document`](crate::Document) behind them.
    pub fn document_slots_on(&self) -> Vec<&'static str> {
        [
            ("file.new", self.new),
            ("file.open", self.open),
            ("file.open_recent", self.open_recent),
            ("file.save", self.save),
            ("file.save_as", self.save_as),
            ("file.revert", self.revert),
        ]
        .into_iter()
        .filter_map(|(k, on)| on.then_some(k))
        .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AppSlots {
    pub settings: bool,
}

impl Default for AppSlots {
    fn default() -> Self {
        AppSlots { settings: true }
    }
}

/// Opt-in Edit slots. Off keeps the platform's own item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct EditSlots {
    /// Select All is the app's command `edit.select_all` outside text fields, in place of the
    /// predefined item. In a text field it still selects the field's text.
    pub select_all: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MenuConfig {
    pub file: FileSlots,
    pub app: AppSlots,
    pub edit: EditSlots,
}

impl MenuConfig {
    /// Parse the app's `menu.toml`. Unknown sections and keys are errors.
    pub fn parse(source: &str) -> Result<Self, String> {
        toml::from_str(source).map_err(|e| format!("menu config: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_keys_take_the_defaults() {
        assert_eq!(MenuConfig::parse("").unwrap(), MenuConfig::default());
        let c = MenuConfig::parse("[file]\nnew = false\n").unwrap();
        assert!(!c.file.new && c.file.open && c.app.settings);
    }

    #[test]
    fn a_library_turns_the_document_set_off() {
        let c = MenuConfig::parse(
            "[file]\nnew = false\nopen = false\nopen_recent = false\nclose = false\nsave = false\nsave_as = false\nrevert = false\n",
        )
        .unwrap();
        assert!(c.file.document_slots_on().is_empty());
        assert_eq!(MenuConfig::default().file.document_slots_on().len(), 6);
    }

    #[test]
    fn select_all_is_opt_in() {
        assert!(!MenuConfig::default().edit.select_all);
        assert!(!MenuConfig::parse("[file]\n").unwrap().edit.select_all);
        let c = MenuConfig::parse("[edit]\nselect_all = true\n").unwrap();
        assert!(c.edit.select_all);
        assert!(MenuConfig::parse("[edit]\nselectall = true\n").is_err());
    }

    #[test]
    fn typos_are_errors() {
        assert!(MenuConfig::parse("[file]\nsav = false\n").is_err());
        assert!(MenuConfig::parse("[flie]\nsave = false\n").is_err());
        assert!(MenuConfig::parse("[file]\nsave = 0\n").is_err());
    }
}
