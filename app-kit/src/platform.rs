//! Which operating system the app runs on, and what that allows.
//!
//! The AI features (models, the agent panel, depth maps and the like) run only on macOS for
//! now. They are never compiled out: a `#[cfg(target_os = ...)]` gate would leave one side
//! untested on every machine that isn't that OS. Instead the platform is an input.
//! [`Platform::current`] reads it with `cfg!`, an ordinary `bool`, so every branch compiles
//! and is tested everywhere, and [`ai_available`] takes the platform as a parameter so a test
//! can ask about any of them.
//!
//! The app does the gating itself: it declares its AI menu items, Settings section and
//! models only when `ai_available(Platform::current())` is true. The webview asks the same
//! question through `app_kit_platform_ai_available`.
//!
//! ```
//! use preset_app_kit::platform::{ai_available, Platform};
//!
//! assert!(ai_available(Platform::MacOs));
//! assert!(!ai_available(Platform::Windows));
//! let _here = ai_available(Platform::current());
//! ```

/// An operating system the family builds for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    MacOs,
    Windows,
    Linux,
}

impl Platform {
    /// The platform this build targets. Any target that is neither macOS nor Windows
    /// (Linux and the BSDs) counts as `Linux`.
    pub fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::MacOs
        } else if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }
}

/// Whether the AI features are available on `platform`: true only on macOS.
pub fn ai_available(platform: Platform) -> bool {
    matches!(platform, Platform::MacOs)
}

/// Whether the AI features are available on this machine, for the webview: it doesn't mount
/// the agent panel or the AI tools when this is false.
#[tauri::command]
pub fn app_kit_platform_ai_available() -> bool {
    ai_available(Platform::current())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_is_available_only_on_macos() {
        assert!(ai_available(Platform::MacOs));
        assert!(!ai_available(Platform::Windows));
        assert!(!ai_available(Platform::Linux));
    }

    #[test]
    fn current_matches_the_build_target() {
        let expected = match std::env::consts::OS {
            "macos" => Platform::MacOs,
            "windows" => Platform::Windows,
            _ => Platform::Linux,
        };
        assert_eq!(Platform::current(), expected);
    }

    #[test]
    fn the_command_answers_for_this_machine() {
        assert_eq!(
            app_kit_platform_ai_available(),
            ai_available(Platform::current())
        );
    }
}
