use serde::{Deserialize, Serialize};
use std::{cell::Cell, collections::HashMap};
use tauri::Url;
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

#[derive(Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Account {
    pub id: String,
    name: String,
    #[serde(default)]
    website: String,
    #[serde(default)]
    login: String,
    #[serde(default)]
    password: String,
    pub secret: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountLabel {
    id: String,
    name: String,
    website: String,
    login: String,
    has_password: bool,
}

#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct AccountInput {
    id: Option<String>,
    name: String,
    website: String,
    login: String,
    // On edit, null keeps the saved password and an empty string removes it.
    password: Option<String>,
    secret: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CopyField {
    Login,
    Password,
    Secret,
    Bundle,
}

fn website_url(value: &str) -> Result<Url, String> {
    let error = "Укажите адрес сайта, например https://example.com";
    let value = value.trim();
    if value.is_empty()
        || value.starts_with('/')
        || value.contains(['\\', ' '])
        || value.chars().any(char::is_control)
    {
        return Err(error.into());
    }
    let url = if value.contains("://") {
        Url::parse(value)
    } else {
        Url::parse(&format!("https://{value}"))
    }
    .map_err(|_| error)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(error.into());
    }
    Ok(url)
}

impl Account {
    fn credentials(&self) -> (&str, &str, &str, &str, &str) {
        (
            &self.name,
            &self.website,
            &self.login,
            &self.password,
            &self.secret,
        )
    }

    pub fn label(&self) -> AccountLabel {
        AccountLabel {
            id: self.id.clone(),
            name: self.name.clone(),
            website: self.website.clone(),
            login: self.login.clone(),
            has_password: !self.password.is_empty(),
        }
    }

    pub fn url(&self) -> Result<Url, String> {
        website_url(&self.website)
    }

    pub fn clipboard_text(&self, field: CopyField) -> Result<Zeroizing<String>, String> {
        let value = match field {
            CopyField::Login if !self.login.is_empty() => self.login.clone(),
            CopyField::Password if !self.password.is_empty() => self.password.clone(),
            CopyField::Secret => self.secret.clone(),
            CopyField::Bundle if !self.login.is_empty() && !self.password.is_empty() => {
                format!("{}\r\n{}\r\n{}", self.login, self.password, self.secret)
            }
            _ => return Err("Сначала заполните данные аккаунта".into()),
        };
        Ok(Zeroizing::new(value))
    }
}

pub fn parse_backup(data: &[u8]) -> Result<Vec<Account>, String> {
    let inputs: Vec<AccountInput> =
        serde_json::from_slice(data).map_err(|_| "Неверный формат списка аккаунтов")?;
    if inputs.is_empty() {
        return Err("В файле нет аккаунтов".into());
    }
    let mut accounts = Vec::with_capacity(inputs.len());
    for (index, mut input) in inputs.into_iter().enumerate() {
        // A backup must never address or edit a local account by ID.
        input.id = None;
        upsert(&mut accounts, input)
            .map_err(|_| format!("Проверьте данные аккаунта №{} в копии", index + 1))?;
    }
    Ok(accounts)
}

pub fn merge_accounts(accounts: &mut Vec<Account>, mut incoming: Vec<Account>) -> usize {
    // Preserve intentionally repeated rows, even when restoring the same file twice.
    let mut existing = HashMap::new();
    for account in accounts.iter() {
        *existing
            .entry(account.credentials())
            .or_insert(Cell::new(0usize))
            .get_mut() += 1;
    }
    incoming.retain(|account| {
        if let Some(count) = existing.get(&account.credentials())
            && count.get() > 0
        {
            count.set(count.get() - 1);
            return false;
        }
        true
    });
    let added = incoming.len();
    accounts.extend(incoming);
    added
}

pub fn find_account<'a>(accounts: &'a [Account], id: &str) -> Result<&'a Account, String> {
    accounts
        .iter()
        .find(|a| a.id == id)
        .ok_or_else(|| "Аккаунт не найден".into())
}

pub fn upsert(accounts: &mut Vec<Account>, mut input: AccountInput) -> Result<(), String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Введите название аккаунта".into());
    }
    let website = if input.website.trim().is_empty() {
        String::new()
    } else {
        website_url(&input.website)?.to_string()
    };
    if input.login.contains(['\r', '\n', '\0'])
        || input
            .password
            .as_ref()
            .is_some_and(|p| p.contains(['\r', '\n', '\0']))
    {
        return Err("Логин и пароль должны занимать по одной строке".into());
    }
    let creating = input.id.is_none();
    let keep_password = input.password.is_none();
    let keep_secret = input.secret.trim().is_empty();
    if keep_secret && creating {
        return Err("Введите 2FA-ключ в формате Base32".into());
    }
    if !keep_secret {
        super::totp(&input.secret)?;
    }

    let mut account = Account {
        id: input
            .id
            .take()
            .unwrap_or_else(|| Uuid::new_v4().to_string()),
        name: name.to_owned(),
        website,
        login: input.login.trim().to_owned(),
        password: input.password.take().unwrap_or_default(),
        secret: super::normalize_secret(&input.secret),
    };
    if creating {
        accounts.push(account);
    } else {
        let previous = accounts
            .iter_mut()
            .find(|a| a.id == account.id)
            .ok_or("Аккаунт не найден")?;
        if keep_password {
            account.password = std::mem::take(&mut previous.password);
        }
        if keep_secret {
            account.secret = std::mem::take(&mut previous.secret);
        }
        *previous = account;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
