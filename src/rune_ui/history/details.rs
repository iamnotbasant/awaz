//! Storage usage/expiry helpers and History detail rendering (cleanup result,
//! full metadata, progress bar + timeline, expandable view, Export TXT).

use crate::history::{CleanupRecord, HistoryRetention, PendingExpiry, StorageUsage};

impl super::HistoryPane {
    pub(in crate::rune_ui) fn storage_usage_snapshot(&self) -> StorageUsage {
        self.store()
            .map(|store| store.storage_usage())
            .unwrap_or_default()
    }

    pub(in crate::rune_ui) fn pending_expiry(
        &self,
        recording_retention: HistoryRetention,
    ) -> Option<PendingExpiry> {
        let pending = self.store()?.pending_expiry(recording_retention);
        (!pending.is_empty()).then_some(pending)
    }

    pub(in crate::rune_ui) fn confirm_expiry(
        &mut self,
        recording_retention: HistoryRetention,
        stats_on: bool,
    ) {
        if let Some(store) = self.store()
            && let Err(error) = store.confirm_expiry(recording_retention)
        {
            tracing::warn!(%error, "could not delete expired history/recordings");
        }
        self.expiry_snoozed = false;
        self.reload(stats_on);
    }

    pub(in crate::rune_ui) fn latest_cleanup(&self) -> Option<CleanupRecord> {
        self.store()?.latest_cleanup()
    }
}
