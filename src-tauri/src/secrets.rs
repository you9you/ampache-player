//! 机密存储：密码 / `ApiKey` 存系统钥匙串（Secret Service / Credential Manager /
//! Keychain），`setting.json` 只落脱敏副本。实现参照 `FluxShell` 的 `devices.rs` 的
//! 钥匙串套路：写后读回校验、探测条目自清理、不可用回退明文并由前端告警。
//!
//! ⚠️ 测试绝不调用真实钥匙串（FluxShell 曾因此在 Secret Service 里累积
//! 710 条测试残留）：本模块只测纯逻辑（key 白名单），读写路径靠人工/真机验证。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// 系统钥匙串服务名（机密按 key 名存储：ampachePassword / ampacheApiKey）。
const KEYRING_SERVICE: &str = "ampache-player";

/// 密码机密的钥匙串 key（与 `AppSettings.ampachePassword` 字段名一致）。
pub const PASSWORD_KEY: &str = "ampachePassword";
/// `ApiKey` 机密的钥匙串 key（与 `AppSettings.ampacheApiKey` 字段名一致）。
pub const APIKEY_KEY: &str = "ampacheApiKey";

/// 允许写入钥匙串的 key 白名单——前端传来的 key 必须在此内，防任意写入。
fn is_secret_key(key: &str) -> bool {
    matches!(key, PASSWORD_KEY | APIKEY_KEY)
}

/// 带自定义标签的条目（系统密钥环界面显示用；keyring 4 的 Entry 不暴露标签，
/// 经 keyring-core 的 label 修饰符传入，新建条目采用、删除重建时同步）。
fn labeled_entry(key: &str) -> Result<keyring::Entry, keyring::Error> {
    keyring::Entry::store_status();
    let label = format!("Ampache Player: {key}");
    let mods = HashMap::from([("label", label.as_str())]);
    Ok(keyring::Entry {
        inner: keyring_core::Entry::new_with_modifiers(KEYRING_SERVICE, key, &mods)?,
    })
}

/// 机密写入系统钥匙串（空串=删除条目）。更新时删除重建以使标签同步。
fn keyring_set(key: &str, secret: &str) -> Result<(), keyring::Error> {
    let entry = labeled_entry(key)?;
    if secret.is_empty() {
        return entry.delete_credential();
    }
    let _ = entry.delete_credential();
    entry.set_password(secret)
}

/// 写钥匙串并读回校验（部分环境的钥匙串写入"成功"但实际落不了库或有延迟，
/// 不校验会导致脱敏后机密丢失）。读回带短重试；失败返回原因，调用方回退明文。
fn keyring_store(key: &str, secret: &str) -> Result<(), String> {
    if secret.is_empty() {
        keyring_delete(key);
        return Ok(());
    }
    if let Err(e) = keyring_set(key, secret) {
        return Err(format!("写入失败：{e}"));
    }
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        match keyring_get(key) {
            Ok(g) if g == secret => return Ok(()),
            Ok(g) => return Err(format!("读回不符：{g:?}")),
            Err(e) => {
                if attempt == 2 {
                    return Err(format!("读回失败：{e}"));
                }
            }
        }
    }
    unreachable!("读回循环必返回")
}

/// 从系统钥匙串读取机密。
fn keyring_get(key: &str) -> Result<String, keyring::Error> {
    keyring::Entry::new(KEYRING_SERVICE, key)?.get_password()
}

/// 删除钥匙串条目（忽略不存在等错误）。
fn keyring_delete(key: &str) {
    let _ = keyring::Entry::new(KEYRING_SERVICE, key).and_then(|e| e.delete_credential());
}

/// 钥匙串可用性诊断：None=可用，Some(原因)=不可用及原因。
pub fn keyring_diagnostic() -> Option<String> {
    // 探测条目按调用唯一：同进程并发探测共用一条会互相删，产生假阴性
    static PROBE_SEQ: AtomicU64 = AtomicU64::new(0);
    let probe = format!(
        "ampache-player-probe-{}-{}",
        std::process::id(),
        PROBE_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let entry = match keyring::Entry::new(KEYRING_SERVICE, &probe) {
        Ok(e) => e,
        Err(e) => return Some(format!("连接系统钥匙串失败：{e}")),
    };
    if let Err(e) = entry.set_password("x") {
        let _ = entry.delete_credential();
        return Some(format!("写入钥匙串失败：{e}"));
    }
    let readback = entry.get_password();
    let ok = matches!(readback.as_deref(), Ok("x"));
    let _ = entry.delete_credential();
    if ok {
        None
    } else {
        let detail = readback.map_err(|e| e.to_string()).unwrap_or_default();
        Some(format!(
            "写入钥匙串后无法读回（{detail}），钥匙串守护进程状态异常"
        ))
    }
}

/// 探测系统钥匙串是否真正可用（写入临时条目并读回，失败即清理）。
/// 失败重试一次：守护进程瞬时忙会导致单次探测假阴性，误走明文回退反而泄密。
pub fn keyring_available() -> bool {
    keyring_diagnostic().is_none() || keyring_diagnostic().is_none()
}

/// 写入机密到系统钥匙串。返回 `true` 表示已入串（调用方应脱敏落盘），
/// `false` 表示钥匙串不可用或写入失败——调用方回退明文并告警。
#[tauri::command]
pub fn secret_set(key: String, value: String) -> bool {
    if !is_secret_key(&key) {
        return false;
    }
    // 先探测一次：不可用就直接回退，避免逐次写入撞读回重试的 500ms 睡眠
    if !keyring_available() {
        return false;
    }
    match keyring_store(&key, &value) {
        Ok(()) => true,
        Err(r) => {
            eprintln!("[ampache-player] 机密 {key} 无法写入系统钥匙串（{r}），回退明文");
            false
        }
    }
}

/// 从系统钥匙串读取机密；未存储或不可用时为 `None`。
#[tauri::command]
pub fn secret_get(key: String) -> Option<String> {
    if !is_secret_key(&key) {
        return None;
    }
    keyring_get(&key).ok()
}

/// 删除机密（忽略不存在等错误）。
#[tauri::command]
pub fn secret_delete(key: String) {
    if is_secret_key(&key) {
        keyring_delete(&key);
    }
}

/// 探测系统钥匙串是否可用（供设置页提醒）。
#[tauri::command]
pub fn secrets_keyring_available() -> bool {
    keyring_available()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_key_allowlist() {
        assert!(is_secret_key(PASSWORD_KEY));
        assert!(is_secret_key(APIKEY_KEY));
        assert!(!is_secret_key("ampacheURL"));
        assert!(!is_secret_key(""));
        assert!(!is_secret_key("password"));
    }
}
