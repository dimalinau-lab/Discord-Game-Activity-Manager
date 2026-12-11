use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::Duration;
use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::icon_cache::AppIconMeta;

const DETECTABLE_API_URL: &str = "https://discord.com/api/v10/applications/detectable";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DbGame {
    pub name: String,
    pub exe: String,
    #[serde(default)]
    pub id: String,
}

#[derive(Deserialize)]
struct DetectableExecutable {
    #[serde(default)]
    name: String,
    #[serde(default)]
    os: String,
    #[serde(default)]
    is_launcher: bool,
}

#[derive(Deserialize)]
struct ThirdPartySku {
    #[serde(default)]
    distributor: String,
    #[serde(default)]
    id: String,
}

#[derive(Deserialize)]
struct DetectableApp {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    executables: Vec<DetectableExecutable>,
    #[serde(default)]
    icon_hash: Option<String>,
    #[serde(default)]
    cover_image_hash: Option<String>,
    #[serde(default)]
    third_party_skus: Vec<ThirdPartySku>,
}

pub enum DetectableSyncEvent {
    Updated {
        remote_games: Vec<DbGame>,
        icon_meta: HashMap<String, AppIconMeta>,
    },
    Failed(String),
}

fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn games_cache_path() -> PathBuf {
    app_dir().join("games_db_cache.json")
}

pub fn icon_meta_cache_path() -> PathBuf {
    app_dir().join("icon_cache").join("meta.json")
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(value) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

pub fn load_cached_icon_meta() -> HashMap<String, AppIconMeta> {
    let path = icon_meta_cache_path();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn custom_games_path() -> PathBuf {
    app_dir().join("custom_games.json")
}

pub fn load_custom_games() -> Vec<DbGame> {
    std::fs::read_to_string(custom_games_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_custom_games(games: &[DbGame]) -> Result<(), String> {
    let path = custom_games_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let json = serde_json::to_string_pretty(games)
        .map_err(|e| format!("Ошибка сериализации custom_games.json: {}", e))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("Ошибка записи: {}", e))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Ошибка сохранения: {}", e))?;
    Ok(())
}

pub fn load_initial_games(embedded_raw: &str, cleaner: fn(&str, &str) -> String) -> Vec<DbGame> {
    let base: Vec<DbGame> = serde_json::from_str(embedded_raw).unwrap_or_default();
    let cached: Vec<DbGame> = std::fs::read_to_string(games_cache_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let custom = load_custom_games();
    let (with_custom, _) = merge_games(custom, base, cleaner);
    let (merged, _) = merge_games(with_custom, cached, cleaner);
    merged
}

#[derive(Clone, Debug, Default)]
pub struct PublicAppRpcInfo {
    pub name: Option<String>,
    pub icon_hash: Option<String>,
}

#[derive(Deserialize)]
struct PublicAppRpcPayload {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    icon: Option<String>,
}

/// Запрашивает публичные метаданные игры (название и icon hash) без токена по App ID.
pub fn spawn_public_app_lookup(
    app_id: String,
    ctx: egui::Context,
) -> Receiver<Result<PublicAppRpcInfo, String>> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        let clean_id = app_id.trim().to_string();
        if clean_id.is_empty() || !clean_id.chars().all(|c| c.is_ascii_digit()) {
            let _ = tx.send(Err("Некорректный App ID (ожидаются цифры)".to_string()));
            ctx.request_repaint();
            return;
        }
        let url = format!("https://discord.com/api/v10/applications/{}/rpc", clean_id);
        let res = match ureq::get(&url)
            .set("User-Agent", "DiscordGameActivityManager")
            .timeout(Duration::from_secs(8))
            .call()
        {
            Ok(r) => match r.into_json::<PublicAppRpcPayload>() {
                Ok(p) => Ok(PublicAppRpcInfo {
                    name: non_empty_opt(p.name),
                    icon_hash: non_empty_opt(p.icon),
                }),
                Err(e) => Err(format!("Ошибка разбора ответа Discord: {}", e)),
            },
            Err(e) => Err(format!("Приложение {} не найдено: {}", clean_id, e)),
        };
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

/// Объединяет базовую и удалённую базы игр: сохраняет ручные записи, дозаполняет пустые .exe и добавляет новинки.
pub fn merge_games(
    base: Vec<DbGame>,
    remote: Vec<DbGame>,
    cleaner: fn(&str, &str) -> String,
) -> (Vec<DbGame>, usize) {
    let mut merged: Vec<DbGame> = Vec::with_capacity(base.len() + 64);
    let mut id_to_idx: HashMap<String, usize> = HashMap::new();
    let mut name_to_idx: HashMap<String, usize> = HashMap::new();

    for mut g in base {
        if g.name.trim().is_empty() || (g.exe.trim().is_empty() && g.id.trim().is_empty()) {
            continue;
        }
        g.name = cleaner(&g.name, &g.exe);
        if g.name.trim().is_empty() {
            continue;
        }
        let name_key = g.name.to_lowercase();
        if name_to_idx.contains_key(&name_key) {
            continue;
        }
        let idx = merged.len();
        if !g.id.trim().is_empty() {
            id_to_idx.insert(g.id.trim().to_string(), idx);
        }
        name_to_idx.insert(name_key, idx);
        merged.push(g);
    }

    let mut added_count = 0usize;
    for mut g in remote {
        if g.name.trim().is_empty() || (g.exe.trim().is_empty() && g.id.trim().is_empty()) {
            continue;
        }
        g.name = cleaner(&g.name, &g.exe);
        if g.name.trim().is_empty() {
            continue;
        }
        let id_key = g.id.trim().to_string();
        let name_key = g.name.to_lowercase();

        let existing_idx = (!id_key.is_empty())
            .then(|| id_to_idx.get(&id_key).copied())
            .flatten()
            .or_else(|| name_to_idx.get(&name_key).copied());

        if let Some(idx) = existing_idx {
            if merged[idx].exe.trim().is_empty() && !g.exe.trim().is_empty() {
                merged[idx].exe = g.exe;
            }
            if merged[idx].id.trim().is_empty() && !id_key.is_empty() {
                merged[idx].id = id_key.clone();
                id_to_idx.insert(id_key, idx);
            }
            continue;
        }

        let idx = merged.len();
        if !id_key.is_empty() {
            id_to_idx.insert(id_key, idx);
        }
        name_to_idx.insert(name_key, idx);
        merged.push(g);
        added_count += 1;
    }

    merged.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    let mut seen = HashSet::new();
    merged.retain(|g| seen.insert(g.name.to_lowercase()));

    (merged, added_count)
}

fn pick_win32_exe(executables: &[DetectableExecutable]) -> String {
    executables
        .iter()
        .find(|e| e.os.eq_ignore_ascii_case("win32") && !e.is_launcher && !e.name.trim().is_empty())
        .or_else(|| {
            executables
                .iter()
                .find(|e| e.os.eq_ignore_ascii_case("win32") && !e.name.trim().is_empty())
        })
        .map(|e| e.name.trim().to_string())
        .unwrap_or_default()
}

fn non_empty_opt(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn parse_detectable_payload(apps: Vec<DetectableApp>) -> (Vec<DbGame>, HashMap<String, AppIconMeta>) {
    let mut remote_games = Vec::with_capacity(apps.len());
    let mut icon_meta = HashMap::with_capacity(apps.len());

    for app in apps {
        let id = app.id.trim().to_string();
        let name = app.name.trim().to_string();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let exe = pick_win32_exe(&app.executables);
        let steam_id = app
            .third_party_skus
            .into_iter()
            .find(|s| s.distributor.eq_ignore_ascii_case("steam") && !s.id.trim().is_empty())
            .map(|s| s.id.trim().to_string());

        let meta = AppIconMeta {
            icon_hash: non_empty_opt(app.icon_hash),
            cover_image_hash: non_empty_opt(app.cover_image_hash),
            steam_id,
        };
        if meta.icon_hash.is_some() || meta.cover_image_hash.is_some() || meta.steam_id.is_some() {
            icon_meta.insert(id.clone(), meta);
        }

        remote_games.push(DbGame { name, exe, id });
    }

    (remote_games, icon_meta)
}

pub fn spawn_detectable_sync(ctx: egui::Context) -> Receiver<DetectableSyncEvent> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        let resp = ureq::get(DETECTABLE_API_URL)
            .set("User-Agent", "DiscordGameActivityManager")
            .timeout(Duration::from_secs(25))
            .call();

        let event = match resp {
            Ok(r) => match r.into_json::<Vec<DetectableApp>>() {
                Ok(apps) => {
                    let (remote_games, icon_meta) = parse_detectable_payload(apps);
                    write_json_atomic(&games_cache_path(), &remote_games);
                    write_json_atomic(&icon_meta_cache_path(), &icon_meta);
                    DetectableSyncEvent::Updated {
                        remote_games,
                        icon_meta,
                    }
                }
                Err(e) => DetectableSyncEvent::Failed(format!("Ошибка разбора базы Discord: {}", e)),
            },
            Err(e) => DetectableSyncEvent::Failed(format!("Не удалось обновить базу Discord: {}", e)),
        };

        let _ = tx.send(event);
        ctx.request_repaint();
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity_clean(name: &str, _exe: &str) -> String {
        name.trim().to_string()
    }

    #[test]
    fn merge_games_preserves_manual_exe_and_adds_new_games() {
        let base = vec![
            DbGame {
                name: "Grand Theft Auto VI".to_string(),
                exe: "gta6.exe".to_string(),
                id: "1445160676522856458".to_string(),
            },
            DbGame {
                name: "Empty Exe Game".to_string(),
                exe: "".to_string(),
                id: "999".to_string(),
            },
        ];
        let remote = vec![
            DbGame {
                name: "Grand Theft Auto VI".to_string(),
                exe: "".to_string(),
                id: "1445160676522856458".to_string(),
            },
            DbGame {
                name: "Empty Exe Game".to_string(),
                exe: "game.exe".to_string(),
                id: "999".to_string(),
            },
            DbGame {
                name: "Brand New Discord Game".to_string(),
                exe: "newgame.exe".to_string(),
                id: "123456".to_string(),
            },
        ];

        let (merged, added) = merge_games(base, remote, identity_clean);
        assert_eq!(added, 1);
        assert_eq!(merged.len(), 3);

        let gta = merged.iter().find(|g| g.id == "1445160676522856458").unwrap();
        assert_eq!(gta.exe, "gta6.exe");

        let enriched = merged.iter().find(|g| g.id == "999").unwrap();
        assert_eq!(enriched.exe, "game.exe");

        let brand_new = merged.iter().find(|g| g.id == "123456").unwrap();
        assert_eq!(brand_new.name, "Brand New Discord Game");
    }

    #[test]
    fn parse_detectable_payload_prefers_non_launcher_win32_and_extracts_meta() {
        let raw = r#"[
            {
                "id": "1001",
                "name": "Sample Game",
                "icon_hash": "abc123",
                "cover_image_hash": "cov456",
                "executables": [
                    {"name": "launcher.exe", "os": "win32", "is_launcher": true},
                    {"name": "sample.exe", "os": "win32", "is_launcher": false}
                ],
                "third_party_skus": [
                    {"distributor": "steam", "id": "440"}
                ]
            },
            {
                "id": "1002",
                "name": "No Exe App",
                "executables": []
            }
        ]"#;
        let apps: Vec<DetectableApp> = serde_json::from_str(raw).unwrap();
        let (games, meta) = parse_detectable_payload(apps);

        assert_eq!(games.len(), 2);
        assert_eq!(games[0].exe, "sample.exe");
        assert_eq!(games[1].exe, "");

        let m = meta.get("1001").unwrap();
        assert_eq!(m.icon_hash.as_deref(), Some("abc123"));
        assert_eq!(m.cover_image_hash.as_deref(), Some("cov456"));
        assert_eq!(m.steam_id.as_deref(), Some("440"));
        assert!(!meta.contains_key("1002"));
    }

    #[test]
    fn custom_games_take_precedence_in_merge() {
        let custom = vec![DbGame {
            name: "Custom Quest Game".to_string(),
            exe: "custom_quest.exe".to_string(),
            id: "777888".to_string(),
        }];
        let remote = vec![DbGame {
            name: "Custom Quest Game".to_string(),
            exe: "".to_string(),
            id: "777888".to_string(),
        }];
        let (merged, added) = merge_games(custom, remote, identity_clean);
        assert_eq!(added, 0);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].exe, "custom_quest.exe");
    }
}
