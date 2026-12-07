//! The floating mic HUD's dictation toggle, on the Linux host handle.

use color_eyre::eyre::Result;

use super::HostHandle;

impl HostHandle {
    /// Toggles dictation from the floating mic HUD, as the shortcut would:
    /// the listener, once it reports its session (a listener still loading
    /// its model would replay the command late).
    pub(crate) fn toggle_dictation(&self) -> Result<()> {
        let route = self.lock().shortcut_route();
        crate::linux::service::route_shortcut(
            route.as_ref(),
            crate::linux::input::ShortcutCommand::DictationToggle,
        )
    }
}
