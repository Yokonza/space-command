//! API keys live in Windows Credential Manager, never in files or logs.

/// Where keys come from. Tests use a map.
pub trait Keys: Send + Sync {
    fn get(&self, id: &str) -> Option<String>;
}

/// Generic credential "SpaceCommand/<id>", password stored as UTF-8. The app writes them on `connect`.
pub struct CredentialManager;

pub fn target(id: &str) -> String {
    format!("SpaceCommand/{id}")
}

#[cfg(windows)]
impl Keys for CredentialManager {
    fn get(&self, id: &str) -> Option<String> {
        use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW};
        use windows::core::HSTRING;
        let name = HSTRING::from(target(id));
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: CredReadW fills `cred` on success; we copy the blob and free it once.
        unsafe {
            CredReadW(&name, CRED_TYPE_GENERIC, None, &mut cred).ok()?;
            let c = &*cred;
            let blob = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
            let key = String::from_utf8(blob.to_vec()).ok();
            CredFree(cred as *const _);
            key.filter(|k| !k.is_empty())
        }
    }
}

#[cfg(not(windows))]
impl Keys for CredentialManager {
    fn get(&self, _: &str) -> Option<String> {
        None
    }
}

impl Keys for std::collections::HashMap<String, String> {
    fn get(&self, id: &str) -> Option<String> {
        std::collections::HashMap::get(self, id).cloned()
    }
}
