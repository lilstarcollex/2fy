use crate::{AuthSession, accounts, ensure_unlocked, load_accounts, save_accounts};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, OsRng, Payload, rand_core::RngCore},
};
use serde::Serialize;
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};
use tauri::{Manager, WebviewWindow, async_runtime::spawn_blocking};
use zeroize::Zeroizing;

// Version 1: magic, Argon2id salt, XChaCha20 nonce, encrypted JSON and Poly1305 tag.
const MAGIC: &[u8] = b"2FAM\x01";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;
const HEADER_LEN: usize = MAGIC.len() + SALT_LEN + NONCE_LEN;
const MAX_FILE_SIZE: usize = 16 * 1024 * 1024;
const TOO_LARGE: &str = "Размер резервной копии превышает 16 МБ";
const INVALID: &str = "Выберите резервную копию 2FA Manager поддерживаемой версии";

fn cipher(password: &str, salt: &[u8]) -> Result<XChaCha20Poly1305, String> {
    let error = "Не удалось подготовить ключ шифрования";
    let params = Params::new(65536, 3, 1, None).map_err(|_| error)?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, key.as_mut())
        .map_err(|_| error)?;
    Ok(XChaCha20Poly1305::new((&*key).into()))
}

fn encrypt(accounts: &[accounts::Account], password: &str) -> Result<Vec<u8>, String> {
    if accounts.is_empty() {
        return Err("Нет сохранённых аккаунтов для экспорта".into());
    }
    if password.trim().chars().count() < 12 {
        return Err("Придумайте пароль длиной от 12 символов".into());
    }
    let plaintext = Zeroizing::new(serde_json::to_vec(accounts).map_err(|_| "Ошибка экспорта")?);
    if HEADER_LEN + plaintext.len() + 16 > MAX_FILE_SIZE {
        return Err(TOO_LARGE.into());
    }
    let mut header = [0u8; HEADER_LEN];
    header[..MAGIC.len()].copy_from_slice(MAGIC);
    OsRng
        .try_fill_bytes(&mut header[MAGIC.len()..])
        .map_err(|_| "Не удалось получить случайные данные")?;
    let (salt, nonce) = header[MAGIC.len()..].split_at(SALT_LEN);
    let ciphertext = cipher(password, salt)?
        .encrypt(
            XNonce::from_slice(nonce),
            Payload {
                msg: &plaintext,
                aad: &header,
            },
        )
        .map_err(|_| "Не удалось зашифровать копию")?;
    Ok([&header[..], &ciphertext].concat())
}

fn decrypt(data: &[u8], password: &str) -> Result<Vec<accounts::Account>, String> {
    if data.len() < HEADER_LEN + 16 || !data.starts_with(MAGIC) {
        return Err(INVALID.into());
    }
    let (header, ciphertext) = data.split_at(HEADER_LEN);
    let (salt, nonce) = header[MAGIC.len()..].split_at(SALT_LEN);
    let plaintext = Zeroizing::new(
        cipher(password, salt)?
            .decrypt(
                XNonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad: header,
                },
            )
            .map_err(|_| "Неверный пароль или файл повреждён")?,
    );
    accounts::parse_backup(&plaintext)
}

fn read_backup(path: &Path) -> Result<Vec<u8>, String> {
    let error = "Не удалось прочитать файл резервной копии";
    let mut data = Vec::new();
    File::open(path)
        .map_err(|_| error)?
        .take(MAX_FILE_SIZE as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| error)?;
    if data.len() > MAX_FILE_SIZE {
        return Err(TOO_LARGE.into());
    }
    Ok(data)
}

fn write_backup(path: &Path, data: &[u8]) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("2fabak"))
    {
        return Err("Сохраните файл с расширением .2fabak".into());
    }
    let error = "Не удалось сохранить копию. Проверьте права доступа и свободное место.";
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(error)?).map_err(|_| error)?;
    temp.write_all(data).map_err(|_| error)?;
    temp.as_file().sync_all().map_err(|_| error)?;
    temp.persist(path).map_err(|_| error)?;
    Ok(())
}

fn dialog(window: &WebviewWindow) -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new()
        .set_parent(window)
        .add_filter("Резервная копия 2FA Manager", &["2fabak"])
}

#[tauri::command]
pub async fn export_accounts(
    window: WebviewWindow,
    password: String,
) -> Result<Option<usize>, String> {
    let password = Zeroizing::new(password);
    let app = window.app_handle().clone();
    ensure_unlocked(&app.state::<AuthSession>())?;
    let Some(file) = dialog(&window)
        .set_title("Экспорт всех аккаунтов")
        .set_file_name("2FA-Manager.2fabak")
        .save_file()
        .await
    else {
        return Ok(None);
    };
    spawn_blocking(move || {
        let session = app.state::<AuthSession>();
        ensure_unlocked(&session)?;
        let accounts = load_accounts(&app)?;
        let data = encrypt(&accounts, &password)?;
        ensure_unlocked(&session)?;
        write_backup(file.path(), &data)?;
        Ok(Some(accounts.len()))
    })
    .await
    .map_err(|_| "Ошибка экспорта")?
}

#[derive(Serialize)]
pub struct ImportResult {
    added: usize,
    skipped: usize,
}

#[tauri::command]
pub async fn import_accounts(
    window: WebviewWindow,
    password: String,
) -> Result<Option<ImportResult>, String> {
    let password = Zeroizing::new(password);
    let app = window.app_handle().clone();
    ensure_unlocked(&app.state::<AuthSession>())?;
    let Some(file) = dialog(&window)
        .set_title("Импорт аккаунтов")
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    spawn_blocking(move || {
        let session = app.state::<AuthSession>();
        ensure_unlocked(&session)?;
        let incoming = decrypt(&read_backup(file.path())?, &password)?;
        let total = incoming.len();
        let _guard = session.begin_write()?;
        let mut accounts = load_accounts(&app)?;
        let added = accounts::merge_accounts(&mut accounts, incoming);
        if added > 0 {
            save_accounts(&app, &accounts)?;
        }
        Ok(Some(ImportResult {
            added,
            skipped: total - added,
        }))
    })
    .await
    .map_err(|_| "Ошибка импорта")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use accounts::{Account, CopyField};

    const PASSWORD: &str = "тестовый пароль с пробелами";
    const SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

    fn sample() -> Vec<Account> {
        serde_json::from_value(serde_json::json!([
            {"id":"old", "name":"Без логина", "secret":SECRET},
            {"id":"new", "name":"Работа", "website":"https://example.org/",
             "login":"user", "password":" p/a:ss ✓ ", "secret":"GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"}
        ]))
        .unwrap()
    }

    #[test]
    fn portable_file_round_trip_and_authentication() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("копия.2fabak");
        let original = sample();
        let data = encrypt(&original, PASSWORD).unwrap();
        for value in [PASSWORD, SECRET, "Работа", " p/a:ss ✓ "] {
            assert!(
                !data
                    .windows(value.len())
                    .any(|part| part == value.as_bytes())
            );
        }
        std::fs::write(&path, "previous file").unwrap();
        write_backup(&path, &data).unwrap();
        let mut stored = read_backup(&path).unwrap();
        let restored = decrypt(&stored, PASSWORD).unwrap();
        assert_eq!(restored.len(), original.len());
        for (old, new) in original.iter().zip(&restored) {
            let mut expected = serde_json::to_value(old).unwrap();
            expected["id"] = new.id.clone().into();
            assert_eq!(serde_json::to_value(new).unwrap(), expected);
        }
        assert!(restored[0].clipboard_text(CopyField::Password).is_err());
        assert!(decrypt(&stored, "неверный пароль").is_err());
        stored[HEADER_LEN] ^= 1;
        assert!(decrypt(&stored, PASSWORD).is_err());
    }

    #[test]
    fn invalid_files_and_empty_exports_are_rejected() {
        assert!(encrypt(&[], PASSWORD).is_err());
        assert!(encrypt(&sample(), "short").is_err());
        assert!(decrypt(MAGIC, PASSWORD).is_err());
        assert!(decrypt(&[0; 100], PASSWORD).is_err());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.dat");
        assert!(write_backup(&path, b"data").is_err());
        assert!(!path.exists());
        File::create(&path)
            .unwrap()
            .set_len(MAX_FILE_SIZE as u64 + 1)
            .unwrap();
        assert_eq!(read_backup(&path).unwrap_err(), TOO_LARGE);
    }
}
