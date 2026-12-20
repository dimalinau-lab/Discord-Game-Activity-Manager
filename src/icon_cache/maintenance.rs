use super::*;
use crate::{theme, Language};
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) fn numeric_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit())
}

pub(super) fn valid_png(bytes: &[u8]) -> bool {
    bytes.len() >= 24
        && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        && (1..=1024).contains(&u32::from_be_bytes(bytes[16..20].try_into().unwrap()))
        && (1..=1024).contains(&u32::from_be_bytes(bytes[20..24].try_into().unwrap()))
        && image::load_from_memory_with_format(bytes, image::ImageFormat::Png).is_ok()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Scan,
    Clear,
    Repair,
}

#[derive(Default)]
struct Report {
    bytes: u64,
    icons: usize,
    changed: usize,
    failed: usize,
}

#[derive(Default)]
pub(super) struct Maintenance {
    pub(super) gate: Arc<RwLock<()>>,
    running: Option<(Operation, Receiver<std::io::Result<Report>>)>,
    progress: Arc<AtomicUsize>,
    report: Option<(Operation, Report)>,
    error: Option<String>,
    confirm: bool,
    pub(super) dirty: bool,
}

impl Maintenance {
    pub(super) fn exclusive(&self) -> bool {
        matches!(
            self.running,
            Some((Operation::Clear | Operation::Repair, _))
        )
    }
}

fn entry_id(name: &str) -> Option<(&str, bool)> {
    let (id, ext) = name.split_once('.')?;
    (numeric_id(id) && matches!(ext, "png" | "txt" | "none" | "png.tmp"))
        .then_some((id, ext == "png"))
}

fn ordinary_entry(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    !metadata.is_symlink()
}

fn maintain(
    dir: &Path,
    op: Operation,
    progress: &AtomicUsize,
    mut restore: impl FnMut(&str),
) -> std::io::Result<Report> {
    run_operation(dir, op, progress, &mut restore)
}

fn run_operation(
    dir: &Path,
    op: Operation,
    progress: &AtomicUsize,
    restore: &mut dyn FnMut(&str),
) -> std::io::Result<Report> {
    let mut result = Report::default();
    let root = std::fs::symlink_metadata(dir)?;
    if !ordinary_entry(&root) || !root.is_dir() {
        return Err(std::io::Error::other("Invalid icon_cache directory"));
    }
    for item in std::fs::read_dir(dir)? {
        let item = item?;
        let name = item.file_name();
        let Some((id, icon)) = name.to_str().and_then(entry_id) else {
            continue;
        };
        let metadata = match item.metadata() {
            Ok(metadata) if metadata.is_file() && ordinary_entry(&metadata) => metadata,
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                result.failed += 1;
                continue;
            }
        };
        let path = item.path();
        if op == Operation::Clear {
            if std::fs::remove_file(&path).is_ok() {
                result.changed += 1;
                continue;
            }
            result.failed += 1;
        } else if op == Operation::Repair && icon {
            progress.fetch_add(1, Ordering::Relaxed);
            match std::fs::read(&path) {
                Ok(bytes) if valid_png(&bytes) => {}
                Ok(_) => {
                    restore(id);
                    if std::fs::read(&path).is_ok_and(|b| valid_png(&b)) {
                        result.changed += 1;
                    } else {
                        result.failed += 1;
                    }
                }
                Err(_) => result.failed += 1,
            }
        }
        result.icons += usize::from(icon);
        result.bytes += metadata.len();
    }
    if op == Operation::Repair {
        // A replacement can also create a description or remove a negative marker.
        let stats = run_operation(dir, Operation::Scan, progress, restore)?;
        result.bytes = stats.bytes;
        result.icons = stats.icons;
    }
    Ok(result)
}

impl IconCache {
    fn start_maintenance(&mut self, op: Operation, ctx: egui::Context) {
        if self.maintenance.running.is_some() {
            return;
        }
        if op != Operation::Scan {
            // Workers take their read guard before releasing the queue lock.
            self.queue.0.lock().unwrap().clear();
        }
        let gate = self.maintenance.gate.clone();
        let dir = self.cache_dir.clone();
        let meta = self.meta_map.clone();
        let (tx, rx) = channel();
        let m = &mut self.maintenance;
        m.confirm = false;
        m.dirty = false;
        m.error = None;
        m.running = Some((op, rx));
        let progress = m.progress.clone();
        progress.store(0, Ordering::Relaxed);
        thread::spawn(move || {
            let _guard = (op != Operation::Scan).then(|| gate.write().unwrap());
            let result = maintain(&dir, op, &progress, |id| {
                let info = meta.read().ok().and_then(|map| map.get(id).cloned());
                fetch_or_load_cached_with_meta(&dir, id, info.as_ref());
            });
            drop(_guard);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    pub(super) fn poll_maintenance(&mut self) {
        let m = &mut self.maintenance;
        let Some((op, rx)) = &m.running else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(std::io::Error::other("Cache worker stopped")),
        };
        if *op != Operation::Scan {
            while self.rx.try_recv().is_ok() {}
            self.textures.clear();
            self.descriptions.clear();
            self.retry_after.clear();
            self.requested.clear();
            m.dirty = false;
        }
        match result {
            Ok(report) => m.report = Some((*op, report)),
            Err(e) => m.error = Some(e.to_string()),
        }
        m.running = None;
    }

    pub(crate) fn cache_summary(&self) -> Option<(usize,u64)> {
        self.maintenance.report.as_ref().map(|(_,r)|(r.icons,r.bytes))
    }

    pub(crate) fn scan_size(&mut self,ctx:egui::Context) {
        self.start_maintenance(Operation::Scan,ctx);
    }

    pub(crate) fn settings_ui(&mut self, ui: &mut egui::Ui, lang: Language) {
        let [title, count, scan, repair, clear, confirm, cancel, working, restored, removed, errors, hint] =
            match lang {
                Language::Ru => [
                    "КЕШ ИКОНОК",
                    "Иконок",
                    "Обновить размер",
                    "Проверить и восстановить",
                    "Очистить",
                    "Да, очистить",
                    "Отмена",
                    "Обработка…",
                    "Восстановлено",
                    "Удалено файлов",
                    "Ошибок",
                    "Иконки и описания загрузятся заново при открытии каталога.",
                ],
                Language::Uk => [
                    "КЕШ ІКОНОК",
                    "Іконок",
                    "Оновити розмір",
                    "Перевірити й відновити",
                    "Очистити",
                    "Так, очистити",
                    "Скасувати",
                    "Обробка…",
                    "Відновлено",
                    "Видалено файлів",
                    "Помилок",
                    "Іконки та описи завантажаться знову при відкритті каталогу.",
                ],
                Language::En => [
                    "ICON CACHE",
                    "Icons",
                    "Refresh size",
                    "Check and repair",
                    "Clear",
                    "Yes, clear",
                    "Cancel",
                    "Working…",
                    "Restored",
                    "Files deleted",
                    "Errors",
                    "Icons and descriptions will download again when you open the catalog.",
                ],
            };
        let m = &mut self.maintenance;
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(title)
                    .strong()
                    .size(10.)
                    .color(theme::TEXT_MUTED),
            );
            if let Some((_, report)) = &m.report {
                let size = if report.bytes >= 1048576 {
                    format!("{:.2} MiB", report.bytes as f64 / 1048576.)
                } else if report.bytes >= 1024 {
                    format!("{:.1} KiB", report.bytes as f64 / 1024.)
                } else {
                    format!("{} B", report.bytes)
                };
                ui.label(
                    egui::RichText::new(format!("{size}  ·  {count}: {}", report.icons))
                        .size(12.)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
            }
        });
        ui.add_space(4.);
        if let Some((op, _)) = m.running.as_ref() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(working);
                if *op == Operation::Repair {
                    ui.label(format!(
                        "{} / {}",
                        m.progress.load(Ordering::Relaxed),
                        m.report.as_ref().map_or(0, |(_, r)| r.icons)
                    ));
                }
            });
        } else if m.confirm {
            ui.label(hint);
            ui.horizontal_wrapped(|ui| {
                if ui.add(theme::primary_button(ui, confirm)).clicked() {
                    action = Some(Operation::Clear);
                }
                if ui
                    .add(theme::outline_button(cancel, theme::TEXT_PRIMARY))
                    .clicked()
                {
                    m.confirm = false;
                }
            });
        } else {
            if (m.report.is_none() || m.dirty) && m.error.is_none() {
                action = Some(Operation::Scan);
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(theme::outline_button(scan, theme::TEXT_SECONDARY))
                    .clicked()
                {
                    action = Some(Operation::Scan);
                }
                if ui
                    .add(theme::outline_button(repair, theme::TEXT_PRIMARY))
                    .clicked()
                {
                    action = Some(Operation::Repair);
                }
                if ui
                    .add(theme::outline_button(clear, theme::TEXT_PRIMARY))
                    .clicked()
                {
                    m.confirm = true;
                    action = None;
                }
            });
            if let Some(err) = &m.error {
                ui.colored_label(egui::Color32::LIGHT_RED, err);
            } else if let Some((op, report)) = &m.report {
                if *op == Operation::Scan && report.failed > 0 {
                    ui.colored_label(
                        egui::Color32::LIGHT_RED,
                        format!("{errors}: {}", report.failed),
                    );
                } else if *op != Operation::Scan {
                    let label = if *op == Operation::Repair {
                        restored
                    } else {
                        removed
                    };
                    ui.label(format!(
                        "{label}: {}  ·  {errors}: {}",
                        report.changed, report.failed
                    ));
                }
            }
        }
        if let Some(op) = action {
            self.start_maintenance(op, ui.ctx().clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maintenance_only_repairs_broken_icons_and_clears_owned_files() {
        let dir = std::env::temp_dir().join(format!(
            "dgf-cache-{}-{}",
            std::process::id(),
            chrono::Local::now().timestamp_micros()
        ));
        std::fs::create_dir(&dir).unwrap();
        let icon = dir.join(format!("{PETIT_PLANET_APP_ID}.png"));
        std::fs::write(&icon, b"bad").unwrap();
        std::fs::write(dir.join("1.png"), PETIT_PLANET_ICON_PNG).unwrap();
        std::fs::write(dir.join("2.png"), b"").unwrap();
        std::fs::write(dir.join("2.none"), b"v2").unwrap();
        std::fs::write(dir.join("2.txt"), b"txt").unwrap();
        std::fs::write(dir.join("4.png.tmp"), b"tmp").unwrap();
        std::fs::write(dir.join("meta.json"), b"{}").unwrap();
        std::fs::write(dir.join("photo.png"), b"other").unwrap();
        std::fs::create_dir(dir.join("99.png")).unwrap();
        let progress = AtomicUsize::new(0);
        let before = maintain(&dir, Operation::Scan, &progress, |_| panic!()).unwrap();
        assert_eq!(before.icons, 3);
        assert_eq!(before.bytes, PETIT_PLANET_ICON_PNG.len() as u64 + 11);
        let repair = maintain(&dir, Operation::Repair, &progress, |id| {
            assert_ne!(id, "1");
            if id == PETIT_PLANET_APP_ID {
                fetch_or_load_cached_with_meta(&dir, id, None);
            }
        })
        .unwrap();
        assert_eq!(progress.load(Ordering::Relaxed), 3);
        assert_eq!((repair.changed, repair.failed), (1, 1));
        assert!(valid_png(&std::fs::read(&icon).unwrap()));
        let clear = maintain(&dir, Operation::Clear, &progress, |_| panic!()).unwrap();
        assert_eq!(
            (clear.icons, clear.bytes, clear.changed, clear.failed),
            (0, 0, 6, 0)
        );
        assert_eq!(std::fs::read(dir.join("meta.json")).unwrap(), b"{}");
        assert_eq!(std::fs::read(dir.join("photo.png")).unwrap(), b"other");
        std::fs::remove_file(dir.join("meta.json")).unwrap();
        std::fs::remove_file(dir.join("photo.png")).unwrap();
        std::fs::remove_dir(dir.join("99.png")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn settings_buttons_repair_cancel_and_confirm_in_background() {
        use egui::{Event, PointerButton, Pos2, RawInput};
        let dir = std::env::temp_dir().join(format!(
            "cache-ui-{}-{}",
            std::process::id(),
            chrono::Local::now().timestamp_micros()
        ));
        let mut cache = IconCache::with_dir(HashMap::new(), dir.clone());
        let icon = cache.png_path(PETIT_PLANET_APP_ID);
        std::fs::write(&icon, b"corrupt").unwrap();
        let ctx = egui::Context::default();
        let render = |cache: &mut IconCache, events: Vec<Event>, lang: Language| {
            let output = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    cache.poll(ctx);
                    egui::CentralPanel::default().show(ctx, |ui| cache.settings_ui(ui, lang));
                },
            );
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_owned(),
                        t.visual_bounding_rect().center(),
                    )),
                    _ => None,
                })
                .collect::<Vec<(String, Pos2)>>()
        };
        let click = |cache: &mut IconCache, label: &str| {
            let start = Instant::now();
            let pos = loop {
                let labels = render(cache, vec![], Language::Ru);
                if cache.maintenance.running.is_none() {
                    if let Some((_, pos)) = labels.iter().find(|(name, _)| name == label) {
                        break *pos;
                    }
                }
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "{label} {labels:?}"
                );
                thread::sleep(Duration::from_millis(10));
            };
            for pressed in [true, false] {
                render(
                    cache,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                    Language::Ru,
                );
            }
        };
        click(&mut cache, "Проверить и восстановить");
        click(&mut cache, "Очистить");
        assert!(valid_png(&std::fs::read(&icon).unwrap()));
        assert!(cache.maintenance.confirm);
        click(&mut cache, "Отмена");
        assert!(icon.exists() && !cache.maintenance.confirm);
        cache.ensure_requested(PETIT_PLANET_APP_ID);
        click(&mut cache, "Очистить");
        click(&mut cache, "Да, очистить");
        let start = Instant::now();
        while cache.maintenance.running.is_some() {
            cache.poll(&ctx);
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!icon.exists());
        assert!(cache.requested.is_empty() && cache.textures.is_empty());
        assert_eq!(cache.maintenance.report.as_ref().unwrap().1.bytes, 0);
        for (lang, label) in [(Language::Uk, "Очистити"), (Language::En, "Clear")] {
            assert!(render(&mut cache, vec![], lang)
                .iter()
                .any(|(s, _)| s == label));
        }
        std::fs::remove_dir(dir).unwrap();
    }
}
