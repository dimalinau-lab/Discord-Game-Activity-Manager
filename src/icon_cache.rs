use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};
use eframe::egui;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};

mod maintenance;
mod stores;
use maintenance::{Maintenance, valid_png, numeric_id};

const PETIT_PLANET_APP_ID: &str = "1555078804370890823";
const PETIT_PLANET_ICON_PNG: &[u8] = include_bytes!("../assets/petitplanet_icon.png");
const WORKER_COUNT: usize = 4;
const QUEUE_LIMIT: usize = 256;
const TRANSIENT_RETRY_COOLDOWN: Duration = Duration::from_secs(5);
const NONE_MARKER: &[u8] = b"v3";
const MISS_TTL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppIconMeta {
    #[serde(skip)]
    pub public_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_image_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_id: Option<String>,
}

fn embedded_fallback_icon(app_id: &str) -> Option<&'static [u8]> {
    match app_id {
        PETIT_PLANET_APP_ID => Some(PETIT_PLANET_ICON_PNG),
        _ => None,
    }
}

fn persist_png_bytes(png_path: &Path, bytes: &[u8]) {
    if let Some(parent) = png_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp_path = png_path.with_extension("png.tmp");
    if std::fs::write(&tmp_path, bytes).is_ok() {
        let _ = std::fs::rename(&tmp_path, png_path);
    }
}

fn normalize_to_square_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let (width, height) = reader.into_dimensions().ok()?;
    if width == 0 || height == 0 || width.saturating_mul(height) > 4096 * 4096 {
        return None;
    }
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    if w == h && w <= 256 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(bytes.to_vec());
    }

    let square = if w != h {
        let side = w.min(h);
        let x = (w - side) / 2;
        let y = (h - side) / 2;
        img.crop_imm(x, y, side, side)
    } else {
        img
    };

    let resized = if square.width() > 128 {
        square.resize_exact(128, 128, FilterType::Triangle)
    } else {
        square
    };

    let mut out = Vec::new();
    let mut cursor = Cursor::new(&mut out);
    resized.write_to(&mut cursor, image::ImageFormat::Png).ok()?;
    Some(out)
}

#[derive(Deserialize)]
struct DiscordAppRpcMeta {
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

struct FetchResult {
    app_id: String,
    png_bytes: Option<Vec<u8>>,
    description: Option<String>,
    retryable: bool,
}

enum HttpBytesOutcome {
    Ok(Vec<u8>),
    NotFound,
    TransientError,
}

fn fetch_image_bytes(url: &str, timeout_secs: u64) -> HttpBytesOutcome {
    let resp = ureq::get(url)
        .set("User-Agent", "DiscordGameActivityManager")
        .timeout(Duration::from_secs(timeout_secs))
        .call();

    match resp {
        Ok(r) => {
            let mut bytes = Vec::new();
            if std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 4 * 1024 * 1024 + 1), &mut bytes).is_ok()
                && !bytes.is_empty() && bytes.len() <= 4 * 1024 * 1024
            {
                HttpBytesOutcome::Ok(bytes)
            } else {
                HttpBytesOutcome::TransientError
            }
        }
        Err(ureq::Error::Status(code, _)) => {
            if code == 429 || code >= 500 {
                HttpBytesOutcome::TransientError
            } else {
                HttpBytesOutcome::NotFound
            }
        }
        Err(_) => HttpBytesOutcome::TransientError,
    }
}

fn fallback_fetch_result(
    png_path: &Path,
    none_path: &Path,
    app_id: &str,
    description: Option<String>,
) -> Option<FetchResult> {
    let fallback = embedded_fallback_icon(app_id)?;
    let _ = std::fs::remove_file(none_path);
    persist_png_bytes(png_path, fallback);
    Some(FetchResult {
        app_id: app_id.to_string(),
        png_bytes: Some(fallback.to_vec()),
        description,
        retryable: false,
    })
}

/// Кэш иконок и кратких описаний игр из Discord API/CDN и Steam с сохранением на диск.
pub struct IconCache {
    textures: HashMap<String, Option<egui::TextureHandle>>,
    descriptions: HashMap<String, String>,
    requested: HashSet<String>,
    retry_after: HashMap<String, Instant>,
    meta_map: Arc<RwLock<HashMap<String, AppIconMeta>>>,
    queue: Arc<(Mutex<VecDeque<String>>, Condvar)>,
    rx: Receiver<FetchResult>,
    ctx_slot: Arc<Mutex<Option<egui::Context>>>,
    cache_dir: PathBuf,
    maintenance: Maintenance,
}

impl IconCache {
    pub fn new(initial_meta: HashMap<String, AppIconMeta>) -> Self {
        let cache_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("icon_cache")))
            .unwrap_or_else(|| PathBuf::from("icon_cache"));
        Self::with_dir(initial_meta, cache_dir)
    }

    pub(crate) fn with_dir(initial_meta: HashMap<String, AppIconMeta>, cache_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&cache_dir);

        let meta_map = Arc::new(RwLock::new(initial_meta));
        let queue: Arc<(Mutex<VecDeque<String>>, Condvar)> =
            Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
        let (tx, rx) = channel::<FetchResult>();
        let ctx_slot: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));

        let maintenance = Maintenance::default();
        for _ in 0..WORKER_COUNT {
            let gate = maintenance.gate.clone();
            let q_clone = Arc::clone(&queue);
            let tx_clone: Sender<FetchResult> = tx.clone();
            let dir_clone = cache_dir.clone();
            let ctx_clone = Arc::clone(&ctx_slot);
            let meta_clone = Arc::clone(&meta_map);

            thread::spawn(move || loop {
                let (app_id, active) = {
                    let (lock, cvar) = &*q_clone;
                    let mut guard = match lock.lock() {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                    while guard.is_empty() {
                        guard = match cvar.wait(guard) {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                    }
                    // Берём с конца (LIFO), чтобы приоритет имели карточки на текущем экране
                    match guard.pop_back() {
                        Some(id) => (id, gate.read().unwrap()),
                        None => continue,
                    }
                };

                let meta_opt = meta_clone
                    .read()
                    .ok()
                    .and_then(|m| m.get(&app_id).cloned());
                let res = fetch_or_load_cached_with_meta(&dir_clone, &app_id, meta_opt.as_ref());
                let _ = tx_clone.send(res);
                drop(active);
                if let Ok(guard) = ctx_clone.lock() {
                    if let Some(ref ctx) = *guard {
                        ctx.request_repaint();
                    }
                }
            });
        }

        Self {
            textures: HashMap::new(),
            descriptions: HashMap::new(),
            requested: HashSet::new(),
            retry_after: HashMap::new(),
            meta_map,
            queue,
            rx,
            ctx_slot,
            cache_dir,
            maintenance,
        }
    }

    /// Обновляет карту метаданных иконок из Discord detectable API и сбрасывает промахи для новых источников.
    pub fn update_remote_meta(&mut self, new_meta: HashMap<String, AppIconMeta>) {
        self.maintenance.dirty = true;
        if let Ok(mut guard) = self.meta_map.write() {
            for (id, mut meta) in new_meta {
                if !numeric_id(&id) { continue; }
                if let Some(old) = guard.get(&id) {
                    // A manual lookup only supplies an icon hash.
                    if meta.public_title.is_none() {
                        meta.public_title.clone_from(&old.public_title);
                        meta.cover_image_hash.clone_from(&old.cover_image_hash);
                        meta.steam_id.clone_from(&old.steam_id);
                    }
                    if old == &meta { continue; }
                }
                let has_source = meta.icon_hash.is_some() || meta.cover_image_hash.is_some() || meta.steam_id.is_some();
                if has_source && !self.maintenance.exclusive() {
                    let _ = std::fs::remove_file(self.cache_dir.join(format!("{id}.none")));
                    self.retry_after.remove(&id);
                }
                guard.insert(id, meta);
            }
        }
    }

    /// Запрашивает текстуру и описание игры, если она ещё не загружена.
    pub fn ensure_requested(&mut self, app_id: &str) {
        if !numeric_id(app_id) || self.maintenance.exclusive() || self.requested.contains(app_id) {
            return;
        }
        if let Some(&deadline) = self.retry_after.get(app_id) {
            if Instant::now() < deadline {
                return;
            }
            self.retry_after.remove(app_id);
        }
        self.requested.insert(app_id.to_string());

        let (lock, cvar) = &*self.queue;
        if let Ok(mut guard) = lock.lock() {
            if guard.len() >= QUEUE_LIMIT {
                if let Some(dropped) = guard.pop_front() {
                    self.requested.remove(&dropped);
                }
            }
            guard.push_back(app_id.to_string());
            cvar.notify_one();
        }
    }

    /// Принимает загруженные иконки из фоновых потоков и регистрирует их в egui.
    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Ok(mut slot) = self.ctx_slot.lock() {
            if slot.is_none() {
                *slot = Some(ctx.clone());
            }
        }

        self.poll_maintenance();
        while let Ok(res) = self.rx.try_recv() {
            self.maintenance.dirty = true;
            if let Some(desc) = res.description {
                let clean = desc.trim().to_string();
                if !clean.is_empty() {
                    self.descriptions.insert(res.app_id.clone(), clean);
                }
            }

            if res.png_bytes.is_none() {
                self.requested.remove(&res.app_id);
                self.retry_after
                    .insert(res.app_id, Instant::now() + if res.retryable { TRANSIENT_RETRY_COOLDOWN } else { MISS_TTL });
                continue;
            }

            let tex_opt = res
                .png_bytes
                .and_then(|bytes| decode_image_to_texture(ctx, &res.app_id, &bytes));
            self.textures.insert(res.app_id, tex_opt);
        }
    }

    pub fn get_texture(&self, app_id: &str) -> Option<&egui::TextureHandle> {
        self.textures.get(app_id).and_then(|opt| opt.as_ref())
    }

    pub fn png_path(&self, app_id: &str) -> PathBuf {
        self.cache_dir.join(format!("{}.png", app_id))
    }

    pub fn get_description(&self, app_id: &str) -> Option<&str> {
        self.descriptions.get(app_id).map(|s| s.as_str())
    }

    /// Очищает неудачные/отрицательные маркеры для повторной загрузки по кнопке обновления.
    pub fn clear_negative_cache(&mut self) {
        self.retry_after.clear();
        self.textures.retain(|_, v| v.is_some());
        self.requested.retain(|id| self.textures.contains_key(id));
        if self.maintenance.exclusive() { return; }
        self.maintenance.dirty = true;
        if let Ok(entries) = std::fs::read_dir(&self.cache_dir) {
            for entry in entries.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("none")
                    && entry.path().file_stem().and_then(|s| s.to_str()).is_some_and(numeric_id) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

fn decode_image_to_texture(ctx: &egui::Context, app_id: &str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(
        format!("game_icon_{}", app_id),
        color_img,
        egui::TextureOptions::LINEAR,
    ))
}

fn try_icon_url(
    url: &str,
    png_path: &Path,
    none_path: &Path,
    app_id: &str,
    description: Option<String>,
    transient_err: &mut bool,
) -> Option<FetchResult> {
    match fetch_image_bytes(url, 6) {
        HttpBytesOutcome::Ok(raw) => {
            if let Some(png) = normalize_to_square_png(&raw) {
                let _ = std::fs::remove_file(none_path);
                persist_png_bytes(png_path, &png);
                return Some(FetchResult {
                    app_id: app_id.to_string(),
                    png_bytes: Some(png),
                    description,
                    retryable: false,
                });
            }
            None
        }
        HttpBytesOutcome::TransientError => {
            *transient_err = true;
            None
        }
        HttpBytesOutcome::NotFound => None,
    }
}

fn try_steam_fallback(
    steam_id: &str,
    png_path: &Path,
    none_path: &Path,
    app_id: &str,
    description: Option<String>,
    transient_err: &mut bool,
) -> Option<FetchResult> {
    let urls = [
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/header.jpg",
            steam_id
        ),
        format!(
            "https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg",
            steam_id
        ),
    ];
    for url in &urls {
        if let Some(res) = try_icon_url(
            url,
            png_path,
            none_path,
            app_id,
            description.clone(),
            transient_err,
        ) {
            return Some(res);
        }
    }
    None
}

fn fresh_miss(path: &Path) -> bool {
    path.metadata().and_then(|m| m.modified()).ok()
        .and_then(|t| t.elapsed().ok()).is_some_and(|age| age < MISS_TTL)
        && std::fs::read(path).is_ok_and(|b| b == NONE_MARKER)
}

fn fetch_or_load_cached_with_meta(
    cache_dir: &Path,
    app_id: &str,
    meta_opt: Option<&AppIconMeta>,
) -> FetchResult {
    let png_path = cache_dir.join(format!("{}.png", app_id));
    let meta_path = cache_dir.join(format!("{}.txt", app_id));
    let none_path = cache_dir.join(format!("{}.none", app_id));

    let cached_desc = std::fs::read_to_string(&meta_path).ok();
    if png_path.exists() {
        if let Ok(bytes) = std::fs::read(&png_path) {
            if valid_png(&bytes) {
                return FetchResult {
                    app_id: app_id.to_string(),
                    png_bytes: Some(bytes),
                    description: cached_desc,
                    retryable: false,
                };
            }
        }
    }

    // A broken file takes priority over a stale negative cache entry.
    if png_path.exists() {
        let _ = std::fs::remove_file(&none_path);
        if let Some(result) = fallback_fetch_result(&png_path, &none_path, app_id, cached_desc.clone()) {
            return result;
        }
    } else if none_path.exists() {
        if let Some(res) = fallback_fetch_result(&png_path, &none_path, app_id, cached_desc.clone()) {
            return res;
        }
        if fresh_miss(&none_path) {
            return FetchResult {
                app_id: app_id.to_string(),
                png_bytes: None,
                description: cached_desc,
                retryable: false,
            };
        }
    }

    let mut transient_err = false;
    let mut description = cached_desc;

    // 1. Прямой icon_hash из detectable (без лишнего запроса к /rpc)
    if let Some(icon_hash) = meta_opt.and_then(|m| m.icon_hash.as_deref()) {
        let cdn_url = format!(
            "https://cdn.discordapp.com/app-icons/{}/{}.png?size=128",
            app_id, icon_hash
        );
        if let Some(res) = try_icon_url(
            &cdn_url,
            &png_path,
            &none_path,
            app_id,
            description.clone(),
            &mut transient_err,
        ) {
            return res;
        }
    }

    // 2. Метаданные Discord RPC API (и description, и возможный icon)
    let rpc_url = format!("https://discord.com/api/v10/applications/{}/rpc", app_id);
    let rpc_resp = ureq::get(&rpc_url)
        .set("User-Agent", "DiscordGameActivityManager")
        .timeout(Duration::from_secs(6))
        .call();

    match rpc_resp {
        Ok(r) => {
            if let Ok(meta) = r.into_json::<DiscordAppRpcMeta>() {
                if let Some(desc) = meta.description.filter(|d| !d.trim().is_empty()) {
                    let _ = std::fs::write(&meta_path, &desc);
                    description = Some(desc);
                }
                if let Some(icon_hash) = meta.icon.filter(|h| !h.trim().is_empty()) {
                    let cdn_url = format!(
                        "https://cdn.discordapp.com/app-icons/{}/{}.png?size=128",
                        app_id, icon_hash
                    );
                    if let Some(res) = try_icon_url(
                        &cdn_url,
                        &png_path,
                        &none_path,
                        app_id,
                        description.clone(),
                        &mut transient_err,
                    ) {
                        return res;
                    }
                }
            }
        }
        Err(ureq::Error::Status(code, _)) if code == 429 || code >= 500 => {
            transient_err = true;
        }
        Err(ureq::Error::Transport(_)) => {
            transient_err = true;
        }
        Err(_) => {}
    }

    // 3. Fallback на cover_image_hash из detectable
    if let Some(cover_hash) = meta_opt.and_then(|m| m.cover_image_hash.as_deref()) {
        let cover_url = format!(
            "https://cdn.discordapp.com/app-icons/{}/{}.png?size=128",
            app_id, cover_hash
        );
        if let Some(res) = try_icon_url(
            &cover_url,
            &png_path,
            &none_path,
            app_id,
            description.clone(),
            &mut transient_err,
        ) {
            return res;
        }
    }

    // 4. Fallback на Steam-обложку по third_party_skus (с обрезкой в квадрат 128x128)
    if let Some(steam_id) = meta_opt.and_then(|m| m.steam_id.as_deref()) {
        if let Some(res) = try_steam_fallback(
            steam_id,
            &png_path,
            &none_path,
            app_id,
            description.clone(),
            &mut transient_err,
        ) {
            return res;
        }
    }

    // 5. Встроенный fallback (например, Petit Planet)
    if let Some(res) = fallback_fetch_result(&png_path, &none_path, app_id, description.clone()) {
        return res;
    }

    if let Some(url) = stores::store_image(app_id, meta_opt, &mut transient_err) {
        if let Some(res) = try_icon_url(&url, &png_path, &none_path, app_id, description.clone(), &mut transient_err) {
            return res;
        }
    }

    if !transient_err {
        let _ = std::fs::write(&none_path, NONE_MARKER);
    }

    FetchResult {
        app_id: app_id.to_string(),
        png_bytes: None,
        description,
        retryable: transient_err,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_or_expired_negative_entries_are_rechecked() {
        let path = std::env::temp_dir().join(format!("miss-{}.none", std::process::id()));
        std::fs::write(&path, b"v2").unwrap();
        assert!(!fresh_miss(&path));
        std::fs::write(&path, NONE_MARKER).unwrap();
        assert!(fresh_miss(&path));
        std::fs::File::options().write(true).open(&path).unwrap()
            .set_modified(std::time::SystemTime::now() - MISS_TTL - Duration::from_secs(2)).unwrap();
        assert!(!fresh_miss(&path));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn manual_icon_does_not_replace_catalog() {
        let dir = std::env::temp_dir().join(format!("icon-merge-{}", std::process::id()));
        let mut cache = IconCache::with_dir(HashMap::new(), dir.clone());
        let meta = AppIconMeta { public_title: Some("Catalog".into()), steam_id: Some("12".into()), ..Default::default() };
        cache.update_remote_meta(HashMap::from([("1".into(), meta.clone()), ("2".into(), meta)]));
        cache.update_remote_meta(HashMap::from([("1".into(), AppIconMeta {
            icon_hash: Some("abc".into()), ..Default::default()
        })]));
        let map = cache.meta_map.read().unwrap();
        assert_eq!(map.len(), 2);
        assert_eq!(map["1"].icon_hash.as_deref(), Some("abc"));
        assert_eq!(map["1"].steam_id.as_deref(), Some("12"));
        assert_eq!(map["1"].public_title.as_deref(), Some("Catalog"));
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn embedded_fallback_replaces_stale_none_marker_and_persists_png() {
        let dir = std::env::temp_dir().join(format!("dgf_icon_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let none_path = dir.join(format!("{}.none", PETIT_PLANET_APP_ID));
        std::fs::write(&none_path, b"").unwrap();

        let res = fetch_or_load_cached_with_meta(&dir, PETIT_PLANET_APP_ID, None);
        assert_eq!(res.app_id, PETIT_PLANET_APP_ID);
        assert!(res.png_bytes.as_deref() == Some(PETIT_PLANET_ICON_PNG));
        assert!(!res.retryable);
        assert!(!none_path.exists());
        assert_eq!(
            std::fs::read(dir.join(format!("{}.png", PETIT_PLANET_APP_ID))).unwrap(),
            PETIT_PLANET_ICON_PNG
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalize_to_square_png_crops_rectangular_jpeg_to_square_png() {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::new(200, 100));
        let mut jpg_bytes = Vec::new();
        let mut cursor = Cursor::new(&mut jpg_bytes);
        img.write_to(&mut cursor, image::ImageFormat::Jpeg).unwrap();

        let normalized = normalize_to_square_png(&jpg_bytes).unwrap();
        let decoded = image::load_from_memory(&normalized).unwrap();
        assert_eq!(decoded.width(), decoded.height());
        assert_eq!(decoded.width(), 100);
        assert!(normalized.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn valid_cached_png_skips_network_even_with_fresh_miss_marker() {
        let dir = std::env::temp_dir().join(format!(
            "dgf_offline_png_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_micros()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let app_id = "1442737721201393726";
        std::fs::write(dir.join(format!("{app_id}.png")), PETIT_PLANET_ICON_PNG).unwrap();
        std::fs::write(dir.join(format!("{app_id}.none")), NONE_MARKER).unwrap();

        let start = Instant::now();
        let res = fetch_or_load_cached_with_meta(&dir, app_id, None);
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(res.app_id, app_id);
        assert_eq!(res.png_bytes.as_deref(), Some(PETIT_PLANET_ICON_PNG));
        assert!(!res.retryable);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn transient_http_failure_retries_without_writing_none_marker() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let dir = std::env::temp_dir().join(format!(
            "dgf_transient_retry_{}_{}",
            std::process::id(),
            chrono::Local::now().timestamp_micros()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            for attempt in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                if attempt == 0 {
                    let resp = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    stream.write_all(resp.as_bytes()).unwrap();
                } else {
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        PETIT_PLANET_ICON_PNG.len()
                    );
                    stream.write_all(header.as_bytes()).unwrap();
                    stream.write_all(PETIT_PLANET_ICON_PNG).unwrap();
                }
            }
        });

        let url = format!("http://{addr}/cover.png");
        let app_id = "1442737721201393726";
        let png_path = dir.join(format!("{app_id}.png"));
        let none_path = dir.join(format!("{app_id}.none"));

        let mut transient_err = false;
        let first = try_icon_url(&url, &png_path, &none_path, app_id, None, &mut transient_err);
        assert!(first.is_none());
        assert!(transient_err);
        assert!(!none_path.exists());
        assert!(!png_path.exists());

        let mut retry_transient = false;
        let second = try_icon_url(&url, &png_path, &none_path, app_id, None, &mut retry_transient);
        let res = second.expect("retry should recover PNG");
        assert!(!retry_transient);
        assert!(!res.retryable);
        assert!(res.png_bytes.as_deref().is_some_and(valid_png));
        assert!(png_path.exists());
        assert!(!none_path.exists());

        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
