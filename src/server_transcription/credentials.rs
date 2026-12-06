//! Windows Credential Manager persistence for Server mode API keys.
//!
//! Keys are stored as generic Windows credentials (`CRED_TYPE_GENERIC` with
//! `CRED_PERSIST_LOCAL_MACHINE`) and cached in memory in [`zeroize::Zeroizing`]
//! buffers so `settings.json` never holds a secret.

use std::sync::{OnceLock, RwLock};

use zeroize::Zeroizing;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct ServerCredentials {
    pub access_key: Zeroizing<String>,
    pub sarvam_api_key: Zeroizing<String>,
    pub gemini_api_key: Zeroizing<String>,
    pub groq_api_key: Zeroizing<String>,
}

impl ServerCredentials {
    pub(crate) fn has_required(&self) -> bool {
        !self.access_key.trim().is_empty() && !self.sarvam_api_key.trim().is_empty()
    }

    pub(crate) fn has_groq(&self) -> bool {
        !self.groq_api_key.trim().is_empty()
    }

    pub(crate) fn has_gemini(&self) -> bool {
        !self.gemini_api_key.trim().is_empty()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[allow(clippy::enum_variant_names)]
pub(crate) enum CredentialSlot {
    AccessKey,
    SarvamApiKey,
    GeminiApiKey,
    GroqApiKey,
}

impl CredentialSlot {
    #[cfg(any(target_os = "windows", test))]
    #[allow(dead_code)]
    const fn target_name(self) -> &'static str {
        match self {
            Self::AccessKey => "Awaz/server/access_key",
            Self::SarvamApiKey => "Awaz/server/sarvam_api_key",
            Self::GeminiApiKey => "Awaz/server/gemini_api_key",
            Self::GroqApiKey => "Awaz/server/groq_api_key",
        }
    }
}

fn cache() -> &'static RwLock<Option<ServerCredentials>> {
    static CACHE: OnceLock<RwLock<Option<ServerCredentials>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(None))
}

/// Read all three server credentials, loading from Windows Credential Manager
/// on the first call and updating the in-memory cache.
pub(crate) fn load_credentials() -> ServerCredentials {
    if let Some(cached) = cache()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .as_ref()
        .cloned()
    {
        return cached;
    }
    let loaded = read_from_store();
    *cache().write().unwrap_or_else(|error| error.into_inner()) = Some(loaded.clone());
    loaded
}

/// Save one key to Windows Credential Manager (or delete it when empty) and
/// keep the in-memory cache in sync.
pub(crate) fn save_credential(slot: CredentialSlot, value: &str) -> Result<(), String> {
    let trimmed = Zeroizing::new(value.trim().to_owned());
    write_to_store(slot, &trimmed)?;
    let mut guard = cache().write().unwrap_or_else(|error| error.into_inner());
    let creds = guard.get_or_insert_with(read_from_store);
    match slot {
        CredentialSlot::AccessKey => creds.access_key = trimmed,
        CredentialSlot::SarvamApiKey => creds.sarvam_api_key = trimmed,
        CredentialSlot::GeminiApiKey => creds.gemini_api_key = trimmed,
        CredentialSlot::GroqApiKey => creds.groq_api_key = trimmed,
    }
    Ok(())
}

/// Update only the in-memory cache (for tests where no OS store exists).
#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn set_test_credentials(creds: ServerCredentials) {
    *cache().write().unwrap_or_else(|error| error.into_inner()) = Some(creds);
}

#[cfg(target_os = "windows")]
fn read_from_store() -> ServerCredentials {
    ServerCredentials {
        access_key: read_slot_windows(CredentialSlot::AccessKey).unwrap_or_default(),
        sarvam_api_key: read_slot_windows(CredentialSlot::SarvamApiKey).unwrap_or_default(),
        gemini_api_key: read_slot_windows(CredentialSlot::GeminiApiKey).unwrap_or_default(),
        groq_api_key: read_slot_windows(CredentialSlot::GroqApiKey).unwrap_or_default(),
    }
}

#[cfg(not(target_os = "windows"))]
fn read_from_store() -> ServerCredentials {
    ServerCredentials::default()
}

#[cfg(target_os = "windows")]
fn write_to_store(slot: CredentialSlot, value: &str) -> Result<(), String> {
    write_slot_windows(slot, value)
}

#[cfg(not(target_os = "windows"))]
fn write_to_store(_slot: CredentialSlot, _value: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "windows")]
fn encode_utf16_nul(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn read_slot_windows(slot: CredentialSlot) -> Result<Zeroizing<String>, String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
    };

    let target = encode_utf16_nul(slot.target_name());
    let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
    let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        if err == ERROR_NOT_FOUND {
            return Ok(Zeroizing::new(String::new()));
        }
        return Err(format!(
            "Could not read {} from Windows Credential Manager (error {err})",
            slot.target_name()
        ));
    }
    if ptr.is_null() {
        return Ok(Zeroizing::new(String::new()));
    }
    let result = unsafe {
        let cred = &*ptr;
        if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
            Ok(Zeroizing::new(String::new()))
        } else {
            let bytes =
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
            Ok(Zeroizing::new(String::from_utf8_lossy(bytes).into_owned()))
        }
    };
    unsafe { CredFree(ptr as *const c_void) };
    result
}

#[cfg(target_os = "windows")]
fn write_slot_windows(slot: CredentialSlot, value: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredWriteW,
    };

    let target = encode_utf16_nul(slot.target_name());
    if value.is_empty() {
        let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_NOT_FOUND {
                return Err(format!(
                    "Could not remove {} from Windows Credential Manager (error {err})",
                    slot.target_name()
                ));
            }
        }
        return Ok(());
    }

    let mut target_buf = target;
    let mut user_buf = encode_utf16_nul("awaz");
    let mut secret_bytes = value.as_bytes().to_vec();
    let blob_size = u32::try_from(secret_bytes.len())
        .map_err(|_| "Credential value exceeds Windows Credential Manager size limit".to_owned())?;

    let cred = CREDENTIALW {
        Flags: 0,
        Type: CRED_TYPE_GENERIC,
        TargetName: target_buf.as_mut_ptr(),
        Comment: std::ptr::null_mut(),
        LastWritten: unsafe { std::mem::zeroed() },
        CredentialBlobSize: blob_size,
        CredentialBlob: secret_bytes.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        AttributeCount: 0,
        Attributes: std::ptr::null_mut(),
        TargetAlias: std::ptr::null_mut(),
        UserName: user_buf.as_mut_ptr(),
    };
    let ok = unsafe { CredWriteW(&cred, 0) };
    zeroize::Zeroize::zeroize(&mut secret_bytes);
    if ok == 0 {
        let err = unsafe { GetLastError() };
        return Err(format!(
            "Could not save {} in Windows Credential Manager (error {err})",
            slot.target_name()
        ));
    }
    Ok(())
}
