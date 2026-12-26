use super::*;

const KEY: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

fn input() -> AccountInput {
    AccountInput {
        id: None,
        name: "  Работа ".into(),
        login: " user@example.org ".into(),
        password: Some(" p/a:ss ✓ ".into()),
        website: " example.org/login ".into(),
        secret: "jbsw y3dp-ehpk3pxp jbswy3dpehpk3pxp".into(),
    }
}

#[test]
fn legacy_account_can_be_extended_without_replacing_the_key() {
    let mut accounts: Vec<Account> = serde_json::from_value(serde_json::json!([
        { "id": "original", "name": "Old", "secret": KEY }
    ]))
    .unwrap();
    let original = &accounts[0];
    assert_eq!(
        original.clipboard_text(CopyField::Secret).unwrap().as_str(),
        KEY
    );
    assert!(original.clipboard_text(CopyField::Login).is_err());
    assert!(original.clipboard_text(CopyField::Password).is_err());
    assert!(original.clipboard_text(CopyField::Bundle).is_err());
    let mut edit = input();
    edit.id = Some("original".into());
    edit.secret.clear();
    upsert(&mut accounts, edit).unwrap();
    assert_eq!(accounts.len(), 1);
    let account = find_account(&accounts, "original").unwrap();
    assert_eq!(account.secret, KEY);
    assert_eq!(account.name, "Работа");
    assert_eq!(account.password, " p/a:ss ✓ ");
}

#[test]
fn encrypted_round_trip_preserves_credentials_and_keeps_them_out_of_labels() {
    let mut accounts = vec![];
    upsert(&mut accounts, input()).unwrap();
    let encrypted = crate::protect(&serde_json::to_vec(&accounts).unwrap()).unwrap();
    let saved: Vec<Account> =
        serde_json::from_slice(&crate::unprotect(&encrypted).unwrap()).unwrap();
    let account = &saved[0];
    assert_eq!(
        serde_json::to_value(account.label()).unwrap(),
        serde_json::json!({
            "id": accounts[0].id, "name":"Работа", "website":"https://example.org/login",
            "login":"user@example.org", "hasPassword":true
        })
    );
    for (field, expected) in [
        (CopyField::Login, "user@example.org"),
        (CopyField::Password, " p/a:ss ✓ "),
        (CopyField::Secret, KEY),
        (
            CopyField::Bundle,
            "user@example.org\r\n p/a:ss ✓ \r\nJBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
        ),
    ] {
        assert_eq!(account.clipboard_text(field).unwrap().as_str(), expected);
    }
    assert_eq!(
        crate::totp(&account.secret)
            .unwrap()
            .generate(123456)
            .to_string(),
        crate::totp(KEY).unwrap().generate(123456).to_string()
    );
}

#[test]
fn editing_can_keep_replace_or_clear_password() {
    let mut accounts = vec![];
    upsert(&mut accounts, input()).unwrap();
    let id = accounts[0].id.clone();
    for (password, expected) in [(None, " p/a:ss ✓ "), (Some("new"), "new"), (Some(""), "")] {
        let mut edit = input();
        edit.id = Some(id.clone());
        edit.password = password.map(String::from);
        edit.secret.clear();
        upsert(&mut accounts, edit).unwrap();
        assert_eq!(accounts[0].password, expected);
        assert_eq!(accounts[0].secret, KEY);
    }
    assert!(!accounts[0].label().has_password);
    assert!(accounts[0].clipboard_text(CopyField::Bundle).is_err());
}

#[test]
fn invalid_input_does_not_change_the_vault() {
    let mut accounts = vec![];
    let mut missing = input();
    missing.secret.clear();
    assert!(upsert(&mut accounts, missing).is_err());
    assert!(accounts.is_empty());
    upsert(&mut accounts, input()).unwrap();
    let mut edit = input();
    edit.id = Some(accounts[0].id.clone());
    edit.password = Some("changed".into());
    edit.secret = "invalid!".into();
    assert!(upsert(&mut accounts, edit).is_err());
    let mut missing_id = input();
    missing_id.id = Some("unknown".into());
    assert!(upsert(&mut accounts, missing_id).is_err());
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].password, " p/a:ss ✓ ");
    assert_eq!(accounts[0].secret, KEY);
}

#[test]
fn only_web_links_without_embedded_credentials_are_accepted() {
    for url in [
        "",
        "file:///C:/test",
        "javascript:alert(1)",
        "data:text/plain,hello",
        "ftp://example.org",
        "https://user:pass@example.org",
        "not a url",
        "https://",
    ] {
        assert!(website_url(url).is_err(), "{url}");
    }
    assert_eq!(
        website_url("example.org").unwrap().as_str(),
        "https://example.org/"
    );
    assert_eq!(
        website_url("http://localhost:8080/login").unwrap().scheme(),
        "http"
    );
}

#[test]
fn import_is_repeatable_and_keeps_distinct_accounts_and_local_edits() {
    let mut source = Vec::new();
    upsert(&mut source, input()).unwrap();
    upsert(&mut source, input()).unwrap();
    let mut other = input();
    other.secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".into();
    upsert(&mut source, other).unwrap();
    let backup = serde_json::to_vec(&source).unwrap();

    let mut local = parse_backup(&backup).unwrap();
    assert_ne!(local[0].id, source[0].id);
    assert_ne!(local[0].id, local[1].id);
    local[0].password = "local edit".into();
    local.truncate(2);
    assert_eq!(
        merge_accounts(&mut local, parse_backup(&backup).unwrap()),
        2
    );
    assert_eq!(local[0].password, "local edit");
    assert_eq!(local[1].credentials(), source[0].credentials());
    assert_eq!(local[2].credentials(), source[1].credentials());
    assert_eq!(local[3].credentials(), source[2].credentials());
    assert_eq!(
        merge_accounts(&mut local, parse_backup(&backup).unwrap()),
        0
    );
    assert_eq!(local.len(), 4);
}

#[test]
fn import_rejects_the_whole_list_if_a_row_is_invalid() {
    let mut source = Vec::new();
    upsert(&mut source, input()).unwrap();
    upsert(&mut source, input()).unwrap();
    for (field, invalid) in [
        ("secret", "bad!"),
        ("secret", ""),
        ("website", "file:///test"),
        ("login", "bad\nlogin"),
        ("name", " "),
    ] {
        let mut data = serde_json::to_value(&source).unwrap();
        data[1][field] = invalid.into();
        let error = parse_backup(&serde_json::to_vec(&data).unwrap())
            .err()
            .unwrap();
        assert!(error.contains("№2"));
        assert!(!error.contains(KEY));
    }
    assert!(parse_backup(b"[]").is_err());
    assert!(parse_backup(b"not json").is_err());
}
