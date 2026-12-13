//! Подключённые персонажи и их refresh-токены.
//!
//! Файл `esi_accounts.json` в папке данных приложения. Refresh-токен хранится только в
//! зашифрованном виде: на Windows — DPAPI (`CryptProtectData`, ключ текущего пользователя Windows),
//! на других ОС (только для разработки) — без шифрования, файл с правами 0600.
//! Токены никогда не пишутся в лог и не уходят в интерфейс.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub char_id: u64,
    pub name: String,
    pub scopes: Vec<String>,
    /// base64(DPAPI(refresh_token))
    refresh_enc: String,
    pub last_sync: Option<String>,
    pub error: Option<String>,
}

impl Account {
    pub fn new(
        char_id: u64,
        name: String,
        scopes: Vec<String>,
        refresh: &str,
    ) -> Result<Self, String> {
        let mut a = Self {
            char_id,
            name,
            scopes,
            refresh_enc: String::new(),
            last_sync: None,
            error: None,
        };
        a.set_refresh(refresh)?;
        Ok(a)
    }

    pub fn refresh_token(&self) -> Result<String, String> {
        let raw = STANDARD
            .decode(&self.refresh_enc)
            .map_err(|_| "повреждён файл токенов".to_string())?;
        let plain = unprotect(&raw).map_err(|_| "вход устарел — нажмите «Войти через EVE» заново".to_string())?;
        String::from_utf8(plain).map_err(|_| "повреждён файл токенов".to_string())
    }

    pub fn set_refresh(&mut self, token: &str) -> Result<(), String> {
        self.refresh_enc = STANDARD.encode(protect(token.as_bytes())?);
        Ok(())
    }

    pub fn has_scope(&self, s: &str) -> bool {
        self.scopes.iter().any(|x| x == s)
    }
}

pub struct AccountStore {
    path: PathBuf,
    pub accounts: Vec<Account>,
}

impl AccountStore {
    pub fn load(path: PathBuf) -> Self {
        let accounts = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self { path, accounts }
    }

    pub fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&self.accounts).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        let _ = std::fs::remove_file(&tmp);
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        // не Windows: файл сразу создаётся с правами 0600 (без окна, когда он доступен всем)
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        {
            use std::io::Write;
            let mut f = opts.open(&tmp).map_err(|e| e.to_string())?;
            f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            f.sync_all().map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())
    }

    pub fn get_mut(&mut self, char_id: u64) -> Option<&mut Account> {
        self.accounts.iter_mut().find(|a| a.char_id == char_id)
    }

    pub fn upsert(&mut self, a: Account) {
        match self.get_mut(a.char_id) {
            Some(old) => *old = a,
            None => self.accounts.push(a),
        }
    }

    pub fn remove(&mut self, char_id: u64) {
        self.accounts.retain(|a| a.char_id != char_id);
    }
}

// ---------------------------------------------------------------- шифрование

#[cfg(windows)]
mod dpapi {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    /// Дополнительная энтропия: чужая программа того же пользователя не расшифрует блоб «просто так».
    const ENTROPY: &[u8] = b"abyss-helper/esi-refresh-token";

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        }
    }

    fn run(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
        let input = blob(data);
        let entropy = blob(ENTROPY);
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: входные блобы указывают на живые срезы; выходной буфер выделяет Windows,
        // копируем его и освобождаем LocalFree.
        let ok = unsafe {
            if encrypt {
                CryptProtectData(
                    &input,
                    std::ptr::null(),
                    &entropy,
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            } else {
                CryptUnprotectData(
                    &input,
                    std::ptr::null_mut(),
                    &entropy,
                    std::ptr::null(),
                    std::ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            }
        };
        if ok == 0 || out.pbData.is_null() {
            return Err(if encrypt {
                "DPAPI: не удалось зашифровать токен"
            } else {
                "DPAPI: не удалось расшифровать токен — войдите заново"
            }
            .into());
        }
        let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        unsafe { LocalFree(out.pbData as _) };
        Ok(v)
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
        run(data, true)
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        run(data, false)
    }
}

/// Те же функции шифруют и API-ключ обмена результатами (`share_key.json`).
#[cfg(windows)]
pub(crate) use dpapi::{protect, unprotect};

/// Не Windows — только для разработки: без шифрования (файл 0600).
#[cfg(not(windows))]
pub(crate) fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
    Ok(data.to_vec())
}

#[cfg(not(windows))]
pub(crate) fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    Ok(data.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_rotation() {
        let dir = std::env::temp_dir().join(format!("abyss-tokens-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = AccountStore::load(dir.join("esi_accounts.json"));
        s.upsert(Account::new(1, "A".into(), vec!["x".into()], "REFRESH-1").unwrap());
        s.save().unwrap();
        let mut s = AccountStore::load(dir.join("esi_accounts.json"));
        let a = s.get_mut(1).unwrap();
        assert_eq!(a.refresh_token().unwrap(), "REFRESH-1");
        a.set_refresh("REFRESH-2").unwrap();
        assert_eq!(a.refresh_token().unwrap(), "REFRESH-2");
        s.remove(1);
        assert!(s.accounts.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
