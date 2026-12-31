//! The single decision for whether post-dictation AI Cleanup runs.

use crate::app_settings::{CleanupProvider, DictationProvider};

/// Single source of truth for whether post-dictation AI Cleanup will run for
/// the next dictation given the current toggle, cleanup provider, and active
/// dictation provider. Offline dictation never runs cleanup (no cloud calls),
/// whatever the toggle and provider say.
pub(crate) fn cleanup_will_run(
    cleanup_enabled: bool,
    cleanup_provider: CleanupProvider,
    dictation_provider: DictationProvider,
) -> bool {
    cleanup_enabled
        && cleanup_provider != CleanupProvider::Off
        && dictation_provider != DictationProvider::Offline
}
