use crate::error::DbError;
use crate::vault_crypto::{
    decode_hex, decrypt_blob, derive_master_key, encode_hex, encrypt_blob, fill_random, KEY_LEN,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const VAULT_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VaultFile {
    version: u32,
    entries: BTreeMap<String, String>,
}

impl Default for VaultFile {
    fn default() -> Self {
        Self {
            version: VAULT_VERSION,
            entries: BTreeMap::new(),
        }
    }
}

enum VaultReadErr {
    Io(DbError),
    CorruptJson(String),
    UnsupportedVersion(u32),
}

impl From<VaultReadErr> for DbError {
    fn from(e: VaultReadErr) -> Self {
        match e {
            VaultReadErr::Io(err) => err,
            VaultReadErr::CorruptJson(msg) => DbError::InvalidArgument(msg),
            VaultReadErr::UnsupportedVersion(v) => {
                DbError::InvalidArgument(format!("unsupported vault version {v}"))
            }
        }
    }
}

/// Encrypted local-file credential store using ChaCha20 + HMAC-SHA256 (Encrypt-then-MAC).
#[derive(Debug, Clone)]
pub struct FileSecretVault {
    vault_path: PathBuf,
}

impl FileSecretVault {
    pub fn new(vault_path: PathBuf) -> Self {
        Self { vault_path }
    }

    pub fn vault_path(&self) -> &Path {
        &self.vault_path
    }

    pub fn key_path(&self) -> PathBuf {
        let mut p = self.vault_path.clone();
        p.set_file_name(".vault.key");
        p
    }

    pub fn contains(&self, profile_id: &str) -> bool {
        self.load_vault_file()
            .map(|vf| vf.entries.contains_key(profile_id))
            .unwrap_or(false)
    }

    pub fn get(&self, profile_id: &str) -> Result<Option<String>, DbError> {
        if !self.vault_path.exists() {
            return Ok(None);
        }
        let vf = self.load_vault_file()?;
        let Some(hex_blob) = vf.entries.get(profile_id) else {
            return Ok(None);
        };
        let key_path = self.key_path();
        if !key_path.exists() {
            return Err(DbError::InvalidArgument("vault key file missing".into()));
        }
        let file_key = read_key_file(&key_path)?;
        let master = derive_master_key(&file_key);
        let plain = decrypt_blob(&master, profile_id.as_bytes(), hex_blob)?;
        String::from_utf8(plain)
            .map(Some)
            .map_err(|e| DbError::InvalidArgument(format!("invalid UTF-8 secret: {e}")))
    }

    pub fn set(&self, profile_id: &str, password: &str) -> Result<(), DbError> {
        let file_key = self.ensure_key_file()?;
        let master = derive_master_key(&file_key);
        let hex_blob = encrypt_blob(&master, profile_id.as_bytes(), password.as_bytes())?;
        let mut vf = if self.vault_path.exists() {
            match self.load_vault_file_classified() {
                Ok(vf) => vf,
                Err(VaultReadErr::CorruptJson(_)) => {
                    let backup = self.vault_path.with_extension("vault.corrupt");
                    let _ = fs::rename(&self.vault_path, &backup);
                    VaultFile::default()
                }
                Err(other) => return Err(other.into()),
            }
        } else {
            VaultFile::default()
        };
        vf.version = VAULT_VERSION;
        vf.entries.insert(profile_id.to_string(), hex_blob);
        self.save_vault_file(&vf)
    }

    pub fn remove(&self, profile_id: &str) -> Result<(), DbError> {
        if !self.vault_path.exists() {
            return Ok(());
        }
        let mut vf = self.load_vault_file()?;
        if vf.entries.remove(profile_id).is_some() {
            self.save_vault_file(&vf)?;
        }
        Ok(())
    }

    fn ensure_key_file(&self) -> Result<[u8; KEY_LEN], DbError> {
        let key_path = self.key_path();
        if key_path.exists() {
            return read_key_file(&key_path);
        }
        ensure_parent_dir(&key_path)?;
        let mut key = [0u8; KEY_LEN];
        fill_random(&mut key)?;
        let hex = encode_hex(&key);
        atomic_write_restricted(&key_path, hex.as_bytes())?;
        Ok(key)
    }

    fn load_vault_file(&self) -> Result<VaultFile, DbError> {
        self.load_vault_file_classified().map_err(Into::into)
    }

    fn load_vault_file_classified(&self) -> Result<VaultFile, VaultReadErr> {
        if !self.vault_path.exists() {
            return Ok(VaultFile::default());
        }
        let raw = fs::read_to_string(&self.vault_path).map_err(|e| VaultReadErr::Io(e.into()))?;
        let vf: VaultFile =
            serde_json::from_str(&raw).map_err(|e| VaultReadErr::CorruptJson(e.to_string()))?;
        if vf.version != VAULT_VERSION {
            return Err(VaultReadErr::UnsupportedVersion(vf.version));
        }
        Ok(vf)
    }

    fn save_vault_file(&self, vf: &VaultFile) -> Result<(), DbError> {
        ensure_parent_dir(&self.vault_path)?;
        let json = serde_json::to_string_pretty(vf)
            .map_err(|e| DbError::InvalidArgument(e.to_string()))?;
        atomic_write_restricted(&self.vault_path, json.as_bytes())
    }
}

fn ensure_parent_dir(path: &Path) -> Result<(), DbError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

fn read_key_file(path: &Path) -> Result<[u8; KEY_LEN], DbError> {
    let raw = fs::read_to_string(path)?;
    let bytes = decode_hex(raw.trim())?;
    if bytes.len() != KEY_LEN {
        return Err(DbError::InvalidArgument("invalid vault key length".into()));
    }
    let mut key = [0u8; KEY_LEN];
    key.copy_from_slice(&bytes);
    Ok(key)
}

fn atomic_write_restricted(path: &Path, data: &[u8]) -> Result<(), DbError> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    restrict_file_permissions(&tmp);
    if fs::rename(&tmp, path).is_err() {
        fs::write(path, data)?;
        let _ = fs::remove_file(&tmp);
    }
    restrict_file_permissions(path);
    Ok(())
}

#[cfg(unix)]
fn restrict_file_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_file_permissions(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_vault_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("{prefix}_{nanos}"))
    }

    #[test]
    fn vault_roundtrip_tamper_and_aad_binding() {
        let dir = temp_vault_dir("zbase_vault");
        let vault_path = dir.join("secrets.vault");
        let vault = FileSecretVault::new(vault_path.clone());

        assert_eq!(vault.get("p1").expect("missing vault"), None);
        assert!(!vault_path.exists());
        assert!(!vault.key_path().exists());

        vault.set("p1", "P@ssw0rd!#1").expect("set p1");
        vault.set("p2", "OtherSecret").expect("set p2");
        assert_eq!(vault.get("p1").expect("get p1").as_deref(), Some("P@ssw0rd!#1"));
        assert_eq!(vault.get("p2").expect("get p2").as_deref(), Some("OtherSecret"));
        assert!(vault.contains("p1"));

        let raw = fs::read_to_string(&vault_path).expect("read vault");
        assert!(!raw.contains("P@ssw0rd!#1"));

        vault.set("p1", "RotatedSecret").expect("update p1");
        assert_eq!(
            vault.get("p1").expect("get updated p1").as_deref(),
            Some("RotatedSecret")
        );

        let mut vf: VaultFile = serde_json::from_str(&fs::read_to_string(&vault_path).expect("r"))
            .expect("parse");
        let stolen = vf.entries.get("p1").expect("p1 blob").clone();
        vf.entries.insert("p3".into(), stolen);
        fs::write(&vault_path, serde_json::to_string_pretty(&vf).expect("ser")).expect("w");
        assert!(vault.get("p3").is_err());

        let mut bytes = decode_hex(&vf.entries["p2"]).expect("hex");
        bytes[14] ^= 0x01;
        vf.entries.insert("p2".into(), encode_hex(&bytes));
        fs::write(&vault_path, serde_json::to_string_pretty(&vf).expect("ser")).expect("w");
        assert!(vault.get("p2").is_err());

        vault.remove("p1").expect("remove p1");
        assert_eq!(vault.get("p1").expect("after remove"), None);
        assert!(!vault.contains("p1"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn relative_vault_path_without_parent_dir_and_corrupt_json_recovery() {
        assert!(ensure_parent_dir(Path::new("secrets.vault")).is_ok());

        let dir = temp_vault_dir("zbase_vault_corrupt");
        let vault_path = dir.join("secrets.vault");
        let vault = FileSecretVault::new(vault_path.clone());
        fs::create_dir_all(&dir).expect("mkdir");

        // Truncated/corrupt JSON returns Err on get(), but set() quarantines and recovers.
        fs::write(&vault_path, "{broken json").expect("write corrupt");
        assert!(vault.get("p1").is_err());
        vault.set("p1", "FreshPass").expect("recover on set");
        assert!(vault_path.with_extension("vault.corrupt").exists());
        assert_eq!(
            vault.get("p1").expect("get recovered").as_deref(),
            Some("FreshPass")
        );

        // Unsupported future version must fail closed rather than overwriting.
        fs::write(
            &vault_path,
            r#"{"version":99,"entries":{"p1":"deadbeef"}}"#,
        )
        .expect("write v99");
        assert!(vault.set("p2", "NewPass").is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
