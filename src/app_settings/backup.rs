//! Settings backup: Export/Import as JSON.
//!
//! A backup holds every saved setting and never a key. Server and custom
//! connector keys live in Credential Manager, never in settings, and
//! `capture.routing` never persists a Jev API key (see
//! [`super::capture::CaptureRouting`]: loading clears it, so a hand-edited
//! backup that smuggles one in comes back with `None`).
use super::AppSettings;

/// The settings as a backup file holds them, pretty-printed JSON.
pub(crate) fn export_json(settings: &AppSettings) -> Result<String, String> {
    serde_json::to_string_pretty(settings).map_err(|error| format!("{error:#}"))
}

/// Reads a backup file's settings. A file that is not settings JSON, or
/// settings of the wrong shape, fails here with the reason.
pub(crate) fn import_json(json: &str) -> Result<AppSettings, String> {
    serde_json::from_str(json).map_err(|error| format!("{error:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_round_trips() {
        let settings = AppSettings::default();
        let json = export_json(&settings).expect("default settings export");
        let imported = import_json(&json).expect("an exported backup imports");
        assert_eq!(imported, settings);
    }

    #[test]
    fn a_backup_never_carries_a_key() {
        let json = export_json(&AppSettings::default()).expect("default settings export");
        // A key would show as a JSON string value; `null` is no key at all.
        assert!(
            !json.contains("\"jev_api_key\": \""),
            "backup carries a Jev API key"
        );
        assert!(!json.contains("\"api_key\""), "backup carries an API key");
        // A hand-edited backup that smuggles a Jev key in imports with it
        // cleared, exactly as the settings loader clears it.
        let smuggled = json.replace("\"jev_api_key\": null", "\"jev_api_key\": \"sk-smuggled\"");
        let imported = import_json(&smuggled).expect("a backup with a smuggled key imports");
        let json = export_json(&imported).expect("the imported settings export again");
        assert!(
            !json.contains("\"jev_api_key\": \""),
            "an imported backup keeps a smuggled key"
        );
    }
}
