#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod archive;
mod hash;
mod icons;
mod theme;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;

use archive::{ArchiveEntry, ArchiveFormat, ProgressUpdate};
use chrono::{DateTime, Local};
use eframe::egui::{self, Color32, Key, RichText, Vec2};
use hash::FileChecksums;
use icons::{
    draw_file_icon, draw_lock_badge, draw_sort_arrow, file_icon_for_name, nav_icon_button,
    toolbar_button, FileIcon, NavIcon, ToolbarIcon,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortColumn {
    Name,
    Size,
    Packed,
    Modified,
    Kind,
}

#[derive(Clone)]
struct FileRow {
    name: String,
    full_path: PathBuf,
    size: u64,
    packed_size: Option<u64>,
    is_dir: bool,
    modified: String,
    modified_ts: i64,
    kind: String,
    extra: String,
    encrypted: bool,
}

struct PanelState {
    current_dir: PathBuf,
    path_input: String,
    archive_path: Option<PathBuf>,
    archive_password: String,
    rows: Vec<FileRow>,
    selected: BTreeSet<usize>,
    last_clicked: Option<usize>,
    sort_col: SortColumn,
    sort_asc: bool,
    filter: String,
}

impl PanelState {
    fn new(dir: PathBuf) -> Self {
        let path_input = dir.display().to_string();
        let mut p = Self {
            current_dir: dir,
            path_input,
            archive_path: None,
            archive_password: String::new(),
            rows: Vec::new(),
            selected: BTreeSet::new(),
            last_clicked: None,
            sort_col: SortColumn::Name,
            sort_asc: true,
            filter: String::new(),
        };
        p.refresh_fs();
        p
    }

    fn refresh_fs(&mut self) {
        self.archive_path = None;
        self.archive_password.clear();
        self.path_input = self.current_dir.display().to_string();
        self.selected.clear();
        self.last_clicked = None;
        self.rows.clear();

        let Ok(rd) = fs::read_dir(&self.current_dir) else {
            return;
        };
        for entry in rd.filter_map(Result::ok) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let meta = entry.metadata().ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = if is_dir {
                0
            } else {
                meta.as_ref().map(|m| m.len()).unwrap_or(0)
            };
            let (modified, modified_ts) = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .map(|st| {
                    let dt: DateTime<Local> = st.into();
                    (dt.format("%Y-%m-%d %H:%M").to_string(), dt.timestamp())
                })
                .unwrap_or_else(|| ("-".to_string(), 0));
            let kind = if is_dir {
                "Папка".to_string()
            } else {
                path.extension()
                    .map(|e| format!("{} файл", e.to_string_lossy().to_uppercase()))
                    .unwrap_or_else(|| "Файл".to_string())
            };
            self.rows.push(FileRow {
                name,
                full_path: path,
                size,
                packed_size: None,
                is_dir,
                modified,
                modified_ts,
                kind,
                extra: String::new(),
                encrypted: false,
            });
        }
        self.sort_rows();
    }

    fn load_archive_entries(&mut self, path: PathBuf, entries: Vec<ArchiveEntry>, password: String) {
        self.archive_path = Some(path.clone());
        self.archive_password = password;
        self.path_input = path.display().to_string();
        self.selected.clear();
        self.last_clicked = None;
        self.rows = entries
            .into_iter()
            .map(|e| {
                let kind = if e.is_dir {
                    "Папка".to_string()
                } else {
                    Path::new(&e.name)
                        .extension()
                        .map(|ext| format!("{} файл", ext.to_string_lossy().to_uppercase()))
                        .unwrap_or_else(|| "Файл".to_string())
                };
                let extra = if e.crc != "-" {
                    format!("{} / {}", e.method, e.crc)
                } else {
                    e.method
                };
                FileRow {
                    name: e.name,
                    full_path: path.clone(),
                    size: e.size,
                    packed_size: e.packed_size,
                    is_dir: e.is_dir,
                    modified: e.modified,
                    modified_ts: 0,
                    kind,
                    extra,
                    encrypted: e.encrypted,
                }
            })
            .collect();
        self.sort_rows();
    }

    fn sort_rows(&mut self) {
        let asc = self.sort_asc;
        let col = self.sort_col;
        self.rows.sort_by(|a, b| {
            // Folders always on top like classic file managers
            let dir_cmp = b.is_dir.cmp(&a.is_dir);
            if dir_cmp != std::cmp::Ordering::Equal {
                return dir_cmp;
            }
            let ord = match col {
                SortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortColumn::Size => a.size.cmp(&b.size),
                SortColumn::Packed => a.packed_size.unwrap_or(0).cmp(&b.packed_size.unwrap_or(0)),
                SortColumn::Modified => a.modified_ts.cmp(&b.modified_ts).then_with(|| a.modified.cmp(&b.modified)),
                SortColumn::Kind => a.kind.cmp(&b.kind),
            };
            if asc { ord } else { ord.reverse() }
        });
    }

    fn go_up(&mut self) {
        if self.archive_path.is_some() {
            self.refresh_fs();
        } else if let Some(parent) = self.current_dir.parent() {
            self.current_dir = parent.to_path_buf();
            self.refresh_fs();
        }
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        if self.archive_path.is_some() {
            return Vec::new();
        }
        self.selected
            .iter()
            .filter_map(|&idx| self.rows.get(idx).map(|r| r.full_path.clone()))
            .collect()
    }

    fn selected_summary(&self) -> (usize, u64) {
        let mut count = 0usize;
        let mut total = 0u64;
        for &idx in &self.selected {
            if let Some(r) = self.rows.get(idx) {
                count += 1;
                total += r.size;
            }
        }
        (count, total)
    }

    fn total_summary(&self) -> (usize, u64) {
        let mut total = 0u64;
        for r in &self.rows {
            total += r.size;
        }
        (self.rows.len(), total)
    }
}

enum WorkerEvent {
    Progress(ProgressUpdate),
    Done(String),
    Error(String),
    ArchiveLoaded {
        panel: usize,
        path: PathBuf,
        entries: Vec<ArchiveEntry>,
        password: String,
    },
    ChecksumsReady {
        path: PathBuf,
        sums: FileChecksums,
    },
}

struct AddDialog {
    sources: Vec<PathBuf>,
    archive_path: String,
    format: ArchiveFormat,
    level: u32,
    password: String,
    show_password: bool,
}

struct ExtractDialog {
    archive_path: PathBuf,
    dest_dir: String,
    to_subfolder: bool,
    password: String,
    show_password: bool,
}

struct TextPromptDialog {
    title: String,
    label: String,
    value: String,
    action: TextPromptAction,
}

enum TextPromptAction {
    NewFolder,
    Rename(PathBuf),
    CopyTo(Vec<PathBuf>),
    MoveTo(Vec<PathBuf>),
    OpenPassword(usize, PathBuf),
}

struct InfoDialog {
    path: PathBuf,
    is_dir: bool,
    size: u64,
    modified: String,
    checksums: Option<FileChecksums>,
    error: Option<String>,
}

struct PackrsApp {
    panels: [PanelState; 2],
    active_panel: usize,
    two_panels: bool,
    dark_mode: bool,
    favorites: Vec<PathBuf>,
    drives: Vec<PathBuf>,
    status: String,

    // Async job state
    job_rx: Option<Receiver<WorkerEvent>>,
    job_cancel: Option<Arc<AtomicBool>>,
    job_title: String,
    job_progress: Option<ProgressUpdate>,

    // Internal drag & drop state
    drag_sources: Option<Vec<PathBuf>>,
    external_drop_choice: Option<Vec<PathBuf>>,

    // Dialogs
    add_dialog: Option<AddDialog>,
    extract_dialog: Option<ExtractDialog>,
    prompt_dialog: Option<TextPromptDialog>,
    delete_confirm: Option<Vec<PathBuf>>,
    info_dialog: Option<InfoDialog>,
    about_open: bool,
}

impl PackrsApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_classic_light(&cc.egui_ctx);
        let start_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let drives = detect_drives();
        let mut favorites = load_favorites();
        if favorites.is_empty() {
            favorites.push(start_dir.clone());
            if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
                let hp = PathBuf::from(home);
                let desktop = hp.join("Desktop");
                let downloads = hp.join("Downloads");
                if desktop.is_dir() && !favorites.contains(&desktop) {
                    favorites.push(desktop);
                }
                if downloads.is_dir() && !favorites.contains(&downloads) {
                    favorites.push(downloads);
                }
            }
        }

        Self {
            panels: [PanelState::new(start_dir.clone()), PanelState::new(start_dir)],
            active_panel: 0,
            two_panels: false,
            dark_mode: false,
            favorites,
            drives,
            status: "Готов".to_string(),
            job_rx: None,
            job_cancel: None,
            job_title: String::new(),
            job_progress: None,
            drag_sources: None,
            external_drop_choice: None,
            add_dialog: None,
            extract_dialog: None,
            prompt_dialog: None,
            delete_confirm: None,
            info_dialog: None,
            about_open: false,
        }
    }

    fn is_busy(&self) -> bool {
        self.job_rx.is_some()
    }

    fn start_worker(
        &mut self,
        title: impl Into<String>,
        f: impl FnOnce(Arc<AtomicBool>, mpsc::Sender<WorkerEvent>) + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_clone = cancel.clone();
        self.job_title = title.into();
        self.job_rx = Some(rx);
        self.job_cancel = Some(cancel);
        self.job_progress = None;
        self.status = format!("Выполняется: {}...", self.job_title);

        thread::spawn(move || {
            f(cancel_clone, tx);
        });
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        let mut finished = false;
        let mut events = Vec::new();
        if let Some(rx) = &self.job_rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        for ev in events {
            match ev {
                WorkerEvent::Progress(p) => {
                    self.job_progress = Some(p);
                }
                WorkerEvent::Done(msg) => {
                    self.status = msg;
                    finished = true;
                    for p in &mut self.panels {
                        if p.archive_path.is_none() {
                            p.refresh_fs();
                        }
                    }
                }
                WorkerEvent::Error(err) => {
                    self.status = format!("Ошибка: {err}");
                    finished = true;
                    if let Some(dlg) = &mut self.info_dialog {
                        if dlg.checksums.is_none() {
                            dlg.error = Some(err);
                        }
                    }
                }
                WorkerEvent::ArchiveLoaded {
                    panel,
                    path,
                    entries,
                    password,
                } => {
                    finished = true;
                    let count = entries.len();
                    if let Some(p) = self.panels.get_mut(panel) {
                        p.load_archive_entries(path.clone(), entries, password);
                    }
                    self.status = format!("Открыт архив: {} ({count} эл.)", path.display());
                }
                WorkerEvent::ChecksumsReady { path, sums } => {
                    finished = true;
                    if let Some(dlg) = &mut self.info_dialog {
                        if dlg.path == path {
                            dlg.checksums = Some(sums);
                        }
                    }
                    self.status = "Контрольные суммы вычислены".to_string();
                }
            }
        }

        if finished {
            self.job_rx = None;
            self.job_cancel = None;
            self.job_progress = None;
        }
    }

    fn open_archive_async(&mut self, panel_idx: usize, path: PathBuf, password: String) {
        if self.is_busy() {
            return;
        }
        let path_c = path.clone();
        let pw_c = password.clone();
        self.start_worker("Открытие архива", move |_cancel, tx| {
            match archive::list_archive(&path_c, &pw_c) {
                Ok(entries) => {
                    let _ = tx.send(WorkerEvent::ArchiveLoaded {
                        panel: panel_idx,
                        path: path_c,
                        entries,
                        password: pw_c,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::Error(e));
                }
            }
        });
    }

    fn trigger_add_dialog(&mut self) {
        let p = &self.panels[self.active_panel];
        let sources = if p.archive_path.is_none() {
            let sel = p.selected_paths();
            if sel.is_empty() {
                rfd::FileDialog::new()
                    .set_title("Выберите папку для добавления в архив")
                    .pick_folder()
                    .into_iter()
                    .collect()
            } else {
                sel
            }
        } else {
            return;
        };
        if sources.is_empty() {
            return;
        }
        let base_name = if sources.len() == 1 {
            sources[0]
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "archive".to_string())
        } else {
            p.current_dir
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "archive".to_string())
        };
        let fmt = ArchiveFormat::SevenZ;
        let out_path = p.current_dir.join(format!("{base_name}.{}", fmt.ext()));
        self.add_dialog = Some(AddDialog {
            sources,
            archive_path: out_path.display().to_string(),
            format: fmt,
            level: 5,
            password: String::new(),
            show_password: false,
        });
    }

    fn trigger_extract_dialog(&mut self) {
        let p = &self.panels[self.active_panel];
        let archive_path = if let Some(a) = &p.archive_path {
            a.clone()
        } else if let Some(&idx) = p.selected.iter().next() {
            let row = &p.rows[idx];
            if !row.is_dir && archive::is_supported_archive(&row.full_path) {
                row.full_path.clone()
            } else {
                self.status = "Выберите архив для извлечения".to_string();
                return;
            }
        } else if let Some(file) = rfd::FileDialog::new()
            .add_filter(
                "Архивы",
                &["7z", "zip", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst"],
            )
            .pick_file()
        {
            file
        } else {
            return;
        };

        let stem = archive_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "extracted".to_string());
        let parent = archive_path
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_else(|| p.current_dir.clone());
        let default_dest = parent.join(stem);

        self.extract_dialog = Some(ExtractDialog {
            archive_path,
            dest_dir: default_dest.display().to_string(),
            to_subfolder: false,
            password: p.archive_password.clone(),
            show_password: false,
        });
    }

    fn trigger_test_archive(&mut self) {
        if self.is_busy() {
            return;
        }
        let p = &self.panels[self.active_panel];
        let target = if let Some(a) = &p.archive_path {
            Some((a.clone(), p.archive_password.clone()))
        } else if let Some(&idx) = p.selected.iter().next() {
            let row = &p.rows[idx];
            if !row.is_dir && archive::is_supported_archive(&row.full_path) {
                Some((row.full_path.clone(), String::new()))
            } else {
                None
            }
        } else {
            None
        };
        let Some((path, pw)) = target else {
            self.status = "Откройте или выберите архив для проверки".to_string();
            return;
        };
        self.start_worker("Проверка архива", move |cancel, tx| {
            match archive::test_archive(&path, &pw, &cancel, |u| {
                let _ = tx.send(WorkerEvent::Progress(u));
            }) {
                Ok(msg) => {
                    let _ = tx.send(WorkerEvent::Done(msg));
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::Error(e));
                }
            }
        });
    }

    fn trigger_copy_or_move(&mut self, is_move: bool) {
        let p = &self.panels[self.active_panel];
        let sel = p.selected_paths();
        if sel.is_empty() {
            self.status = "Выберите файлы или папки".to_string();
            return;
        }
        let default_dest = if self.two_panels {
            let other = 1 - self.active_panel;
            self.panels[other].current_dir.display().to_string()
        } else {
            p.current_dir.display().to_string()
        };
        self.prompt_dialog = Some(TextPromptDialog {
            title: if is_move {
                "Переместить".to_string()
            } else {
                "Копировать".to_string()
            },
            label: format!("Путь назначения ({} эл.):", sel.len()),
            value: default_dest,
            action: if is_move {
                TextPromptAction::MoveTo(sel)
            } else {
                TextPromptAction::CopyTo(sel)
            },
        });
    }

    fn trigger_delete(&mut self) {
        let p = &self.panels[self.active_panel];
        let sel = p.selected_paths();
        if sel.is_empty() {
            self.status = "Выберите файлы или папки для удаления".to_string();
            return;
        }
        self.delete_confirm = Some(sel);
    }

    fn trigger_info(&mut self) {
        let p = &self.panels[self.active_panel];
        if p.archive_path.is_some() {
            if let Some(a) = &p.archive_path {
                let meta = fs::metadata(a).ok();
                let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                let modified = meta
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .map(|st| {
                        let dt: DateTime<Local> = st.into();
                        dt.format("%Y-%m-%d %H:%M:%S").to_string()
                    })
                    .unwrap_or_else(|| "-".to_string());
                self.open_info_for_path(a.clone(), false, size, modified);
            }
            return;
        }
        let Some(&idx) = p.selected.iter().next() else {
            self.status = "Выберите файл для просмотра свойств".to_string();
            return;
        };
        let row = &p.rows[idx];
        self.open_info_for_path(row.full_path.clone(), row.is_dir, row.size, row.modified.clone());
    }

    fn open_info_for_path(&mut self, path: PathBuf, is_dir: bool, size: u64, modified: String) {
        self.info_dialog = Some(InfoDialog {
            path: path.clone(),
            is_dir,
            size,
            modified,
            checksums: None,
            error: None,
        });
        if !is_dir && !self.is_busy() {
            self.start_worker("Вычисление контрольных сумм", move |_cancel, tx| {
                match hash::compute_checksums(&path) {
                    Ok(sums) => {
                        let _ = tx.send(WorkerEvent::ChecksumsReady { path, sums });
                    }
                    Err(e) => {
                        let _ = tx.send(WorkerEvent::Error(e.to_string()));
                    }
                }
            });
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.add_dialog.is_some()
            || self.extract_dialog.is_some()
            || self.prompt_dialog.is_some()
            || self.delete_confirm.is_some()
        {
            return;
        }

        ctx.input(|i| {
            if i.key_pressed(Key::F9) {
                self.two_panels = !self.two_panels;
            }
            if i.key_pressed(Key::F5) || (i.modifiers.ctrl && i.key_pressed(Key::R)) {
                let idx = self.active_panel;
                if let Some(a) = self.panels[idx].archive_path.clone() {
                    let pw = self.panels[idx].archive_password.clone();
                    self.open_archive_async(idx, a, pw);
                } else {
                    self.panels[idx].refresh_fs();
                }
            }
            if i.key_pressed(Key::Delete) || i.key_pressed(Key::F8) {
                self.trigger_delete();
            }
            if i.key_pressed(Key::F7) && self.panels[self.active_panel].archive_path.is_none() {
                self.prompt_dialog = Some(TextPromptDialog {
                    title: "Новая папка".to_string(),
                    label: "Имя папки:".to_string(),
                    value: "Новая папка".to_string(),
                    action: TextPromptAction::NewFolder,
                });
            }
            if i.key_pressed(Key::F2) && self.panels[self.active_panel].archive_path.is_none() {
                let p = &self.panels[self.active_panel];
                if let Some(&idx) = p.selected.iter().next() {
                    let r = &p.rows[idx];
                    self.prompt_dialog = Some(TextPromptDialog {
                        title: "Переименовать".to_string(),
                        label: "Новое имя:".to_string(),
                        value: r.name.clone(),
                        action: TextPromptAction::Rename(r.full_path.clone()),
                    });
                }
            }
            if i.modifiers.ctrl && i.key_pressed(Key::A) {
                let p = &mut self.panels[self.active_panel];
                p.selected = (0..p.rows.len()).collect();
            }
            if i.key_pressed(Key::Backspace) {
                self.panels[self.active_panel].go_up();
            }
            if i.key_pressed(Key::Enter) && self.panels[self.active_panel].archive_path.is_none() {
                let p = &self.panels[self.active_panel];
                if let Some(&idx) = p.selected.iter().next() {
                    let row = p.rows[idx].clone();
                    if row.is_dir {
                        self.panels[self.active_panel].current_dir = row.full_path;
                        self.panels[self.active_panel].refresh_fs();
                    } else if archive::is_supported_archive(&row.full_path) {
                        self.open_archive_async(self.active_panel, row.full_path, String::new());
                    } else {
                        open_with_default_app(&row.full_path);
                    }
                }
            }
        });
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering {
            let screen = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            painter.rect_filled(
                screen,
                egui::Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0, 120, 215, 55),
            );
            painter.rect_stroke(
                screen.shrink(6.0),
                egui::Rounding::same(6.0),
                egui::Stroke::new(2.5_f32, Color32::from_rgb(0, 120, 215)),
            );
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                "Отпустите файлы: архив откроется, остальные — добавить в архив или скопировать",
                egui::FontId::proportional(17.0),
                Color32::from_rgb(10, 40, 80),
            );
        }

        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        if dropped.len() == 1 && dropped[0].is_file() && archive::is_supported_archive(&dropped[0]) {
            self.open_archive_async(self.active_panel, dropped[0].clone(), String::new());
        } else {
            self.external_drop_choice = Some(dropped);
        }
    }

    fn draw_menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("Файл", |ui| {
                if ui.button("Открыть архив...").clicked() {
                    if let Some(file) = rfd::FileDialog::new()
                        .add_filter(
                            "Архивы",
                            &["7z", "zip", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst"],
                        )
                        .pick_file()
                    {
                        self.open_archive_async(self.active_panel, file, String::new());
                    }
                    ui.close_menu();
                }
                if ui.button("Открыть архив с паролем...").clicked() {
                    if let Some(file) = rfd::FileDialog::new()
                        .add_filter("Архивы", &["7z", "zip"])
                        .pick_file()
                    {
                        self.prompt_dialog = Some(TextPromptDialog {
                            title: "Пароль архива".to_string(),
                            label: "Введите пароль:".to_string(),
                            value: String::new(),
                            action: TextPromptAction::OpenPassword(self.active_panel, file),
                        });
                    }
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Добавить к архиву...").clicked() {
                    self.trigger_add_dialog();
                    ui.close_menu();
                }
                if ui.button("Извлечь...").clicked() {
                    self.trigger_extract_dialog();
                    ui.close_menu();
                }
                if ui.button("Проверить архив").clicked() {
                    self.trigger_test_archive();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Новая папка (F7)").clicked() {
                    self.prompt_dialog = Some(TextPromptDialog {
                        title: "Новая папка".to_string(),
                        label: "Имя папки:".to_string(),
                        value: "Новая папка".to_string(),
                        action: TextPromptAction::NewFolder,
                    });
                    ui.close_menu();
                }
                if ui.button("Свойства / Хеш (CRC32, MD5, SHA-256)").clicked() {
                    self.trigger_info();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Выход").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button("Правка", |ui| {
                if ui.button("Выделить всё (Ctrl+A)").clicked() {
                    let p = &mut self.panels[self.active_panel];
                    p.selected = (0..p.rows.len()).collect();
                    ui.close_menu();
                }
                if ui.button("Снять выделение").clicked() {
                    self.panels[self.active_panel].selected.clear();
                    ui.close_menu();
                }
                if ui.button("Инвертировать выделение").clicked() {
                    let p = &mut self.panels[self.active_panel];
                    let new_sel: BTreeSet<usize> = (0..p.rows.len())
                        .filter(|i| !p.selected.contains(i))
                        .collect();
                    p.selected = new_sel;
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Переименовать (F2)").clicked() {
                    let p = &self.panels[self.active_panel];
                    if p.archive_path.is_none() {
                        if let Some(&idx) = p.selected.iter().next() {
                            let r = &p.rows[idx];
                            self.prompt_dialog = Some(TextPromptDialog {
                                title: "Переименовать".to_string(),
                                label: "Новое имя:".to_string(),
                                value: r.name.clone(),
                                action: TextPromptAction::Rename(r.full_path.clone()),
                            });
                        }
                    }
                    ui.close_menu();
                }
                if ui.button("Удалить (Del)").clicked() {
                    self.trigger_delete();
                    ui.close_menu();
                }
            });

            ui.menu_button("Вид", |ui| {
                if ui
                    .checkbox(&mut self.two_panels, "Две панели (F9)")
                    .changed()
                {
                    ui.close_menu();
                }
                if ui.checkbox(&mut self.dark_mode, "Тёмная тема").changed() {
                    if self.dark_mode {
                        theme::apply_modern_dark(ctx);
                    } else {
                        theme::apply_classic_light(ctx);
                    }
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Обновить (F5)").clicked() {
                    self.panels[self.active_panel].refresh_fs();
                    ui.close_menu();
                }
            });

            ui.menu_button("Избранное", |ui| {
                let cur = self.panels[self.active_panel].current_dir.clone();
                if ui.button("Добавить текущую папку").clicked() {
                    if !self.favorites.contains(&cur) {
                        self.favorites.push(cur);
                    }
                    ui.close_menu();
                }
                ui.separator();
                let favs = self.favorites.clone();
                for fav in favs {
                    if ui.button(fav.display().to_string()).clicked() {
                        let p = &mut self.panels[self.active_panel];
                        p.current_dir = fav;
                        p.refresh_fs();
                        ui.close_menu();
                    }
                }
            });

            ui.menu_button("Сервис", |ui| {
                if ui.button("Вычислить контрольные суммы...").clicked() {
                    self.trigger_info();
                    ui.close_menu();
                }
            });

            ui.menu_button("Справка", |ui| {
                if ui.button("О программе").clicked() {
                    self.about_open = true;
                    ui.close_menu();
                }
            });
        });
    }

    fn draw_toolbar(&mut self, ui: &mut egui::Ui) {
        let in_archive = self.panels[self.active_panel].archive_path.is_some();
        let has_sel = !self.panels[self.active_panel].selected.is_empty();
        let busy = self.is_busy();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if toolbar_button(ui, ToolbarIcon::Add, "Добавить", !in_archive && !busy).clicked() {
                self.trigger_add_dialog();
            }
            if toolbar_button(ui, ToolbarIcon::Extract, "Извлечь", !busy).clicked() {
                self.trigger_extract_dialog();
            }
            if toolbar_button(ui, ToolbarIcon::Test, "Проверить", !busy).clicked() {
                self.trigger_test_archive();
            }
            ui.separator();
            if toolbar_button(ui, ToolbarIcon::Copy, "Копир.", !in_archive && has_sel && !busy).clicked() {
                self.trigger_copy_or_move(false);
            }
            if toolbar_button(ui, ToolbarIcon::Move, "Переместить", !in_archive && has_sel && !busy).clicked() {
                self.trigger_copy_or_move(true);
            }
            if toolbar_button(ui, ToolbarIcon::Delete, "Удалить", !in_archive && has_sel && !busy).clicked() {
                self.trigger_delete();
            }
            ui.separator();
            if toolbar_button(ui, ToolbarIcon::Info, "Свойства", has_sel || in_archive).clicked() {
                self.trigger_info();
            }
        });
    }

    fn draw_panel(&mut self, ui: &mut egui::Ui, idx: usize) {
        let is_active = self.active_panel == idx;
        let frame_stroke = if self.two_panels && is_active {
            egui::Stroke::new(1.5_f32, theme::ACCENT)
        } else if self.dark_mode {
            egui::Stroke::new(1.0_f32, theme::HAIRLINE_DARK)
        } else {
            egui::Stroke::new(1.0_f32, theme::HAIRLINE_LIGHT)
        };

        let mut open_archive_req: Option<PathBuf> = None;
        let mut ctx_action: Option<&'static str> = None;

        let resp = egui::Frame::none()
            .fill(ui.visuals().extreme_bg_color)
            .stroke(frame_stroke)
            .show(ui, |ui| {
                // Address / navigation bar
                egui::Frame::none()
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(egui::Margin::symmetric(4.0, 3.0))
                    .show(ui, |ui| {
                        let p = &mut self.panels[idx];
                        ui.horizontal(|ui| {
                            if nav_icon_button(ui, NavIcon::Up, "Вверх (Backspace)").clicked() {
                                self.active_panel = idx;
                                p.go_up();
                            }
                            if nav_icon_button(ui, NavIcon::Refresh, "Обновить (F5)").clicked() {
                                self.active_panel = idx;
                                if let Some(a) = p.archive_path.clone() {
                                    open_archive_req = Some(a);
                                } else {
                                    p.refresh_fs();
                                }
                            }
                            let is_fav = self.favorites.contains(&p.current_dir);
                            if nav_icon_button(
                                ui,
                                NavIcon::Star(is_fav),
                                if is_fav {
                                    "Убрать из избранного"
                                } else {
                                    "Добавить в избранное"
                                },
                            )
                            .clicked()
                            {
                                if is_fav {
                                    self.favorites.retain(|f| f != &p.current_dir);
                                } else {
                                    self.favorites.push(p.current_dir.clone());
                                }
                                save_favorites(&self.favorites);
                            }

                            if !self.drives.is_empty() {
                                let cur_drive = p
                                    .current_dir
                                    .to_string_lossy()
                                    .chars()
                                    .take(3)
                                    .collect::<String>();
                                egui::ComboBox::from_id_salt(format!("drive_combo_{idx}"))
                                    .width(50.0)
                                    .selected_text(cur_drive)
                                    .show_ui(ui, |ui| {
                                        for d in &self.drives {
                                            let label = d.display().to_string();
                                            if ui.selectable_label(false, &label).clicked() {
                                                self.active_panel = idx;
                                                p.current_dir = d.clone();
                                                p.refresh_fs();
                                            }
                                        }
                                    });
                            }

                            let edit = ui.add(
                                egui::TextEdit::singleline(&mut p.path_input)
                                    .desired_width((ui.available_width() - 135.0).max(80.0)),
                            );
                            if edit.gained_focus() {
                                self.active_panel = idx;
                            }
                            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                let entered = PathBuf::from(p.path_input.trim());
                                if entered.is_dir() {
                                    p.current_dir = entered;
                                    p.refresh_fs();
                                } else if entered.is_file() && archive::is_supported_archive(&entered) {
                                    open_archive_req = Some(entered);
                                }
                            }

                            ui.add(
                                egui::TextEdit::singleline(&mut p.filter)
                                    .hint_text("Фильтр...")
                                    .desired_width(110.0),
                            );
                        });
                    });

                ui.separator();

                // Column headers + rows (exact shared widths, full viewport width)
                let header_in_archive = self.panels[idx].archive_path.is_some();
                let avail_w = ui.available_width();
                let size_w = 88.0;
                let packed_w = 88.0;
                let kind_w = 96.0;
                let date_w = 136.0;
                let extra_w = if header_in_archive { 120.0 } else { 0.0 };
                let pad_l = 8.0;
                let name_w = (avail_w - pad_l - size_w - if header_in_archive { packed_w } else { kind_w } - date_w - extra_w - 16.0).max(160.0);

                // Header bar (stretches full width)
                let (header_rect, _) = ui.allocate_exact_size(
                    Vec2::new(avail_w, 28.0),
                    egui::Sense::hover(),
                );
                if ui.is_rect_visible(header_rect) {
                    ui.painter().rect_filled(
                        header_rect,
                        egui::Rounding::ZERO,
                        if self.dark_mode {
                            theme::HEADER_DARK
                        } else {
                            theme::HEADER_LIGHT
                        },
                    );
                    let mut hui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(header_rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    hui.spacing_mut().item_spacing.x = 0.0;
                    hui.add_space(pad_l);
                    let p = &mut self.panels[idx];

                    let mut col_btn = |label: &str, col: SortColumn, w: f32, right_align: bool| {
                        let (rect, resp) = hui.allocate_exact_size(
                            Vec2::new(w, 28.0),
                            egui::Sense::click(),
                        );
                        if hui.is_rect_visible(rect) {
                            let layout = if right_align {
                                egui::Layout::right_to_left(egui::Align::Center)
                            } else {
                                egui::Layout::left_to_right(egui::Align::Center)
                            };
                            let mut cui = hui.new_child(
                                egui::UiBuilder::new().max_rect(rect).layout(layout),
                            );
                            if right_align {
                                cui.add_space(8.0);
                            }
                            if p.sort_col == col && right_align {
                                draw_sort_arrow(&mut cui, p.sort_asc);
                            }
                            cui.label(RichText::new(label).strong().size(12.0));
                            if p.sort_col == col && !right_align {
                                cui.add_space(4.0);
                                draw_sort_arrow(&mut cui, p.sort_asc);
                            }
                        }
                        if resp.clicked() {
                            if p.sort_col == col {
                                p.sort_asc = !p.sort_asc;
                            } else {
                                p.sort_col = col;
                                p.sort_asc = true;
                            }
                            p.sort_rows();
                        }
                    };

                    col_btn("Имя", SortColumn::Name, name_w, false);
                    col_btn("Размер", SortColumn::Size, size_w, true);
                    if header_in_archive {
                        col_btn("Сжат", SortColumn::Packed, packed_w, true);
                    } else {
                        col_btn("Тип", SortColumn::Kind, kind_w, false);
                    }
                    col_btn("Изменён", SortColumn::Modified, date_w, false);
                    if header_in_archive {
                        hui.label(RichText::new("Метод / CRC").strong().size(12.0));
                    }
                }

                ui.separator();

                let filter_lower = self.panels[idx].filter.trim().to_lowercase();
                let modifiers = ui.input(|i| i.modifiers);

                let mut visible_count = 0usize;

                egui::ScrollArea::vertical()
                    .id_salt(format!("scroll_panel_{idx}"))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut dbl_dir: Option<PathBuf> = None;
                        let mut dbl_go_up = false;
                        let mut drop_into_folder: Option<PathBuf> = None;

                        // Parent ".." row (left-aligned to match all file rows)
                        let p = &mut self.panels[idx];
                        let (parent_rect, parent_resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 24.0),
                            egui::Sense::click(),
                        );
                        if ui.is_rect_visible(parent_rect) {
                            let mut pui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(parent_rect)
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            );
                            pui.spacing_mut().item_spacing.x = 0.0;
                            pui.add_space(pad_l);
                            draw_file_icon(&mut pui, FileIcon::Parent);
                            pui.add_space(6.0);
                            pui.label(RichText::new("..").size(12.5));
                        }
                        if parent_resp.double_clicked() {
                            self.active_panel = idx;
                            dbl_go_up = true;
                        }

                        let in_archive = p.archive_path.is_some();
                        let pointer_pos = ui.input(|i| i.pointer.interact_pos());
                        let pointer_released = ui.input(|i| i.pointer.any_released());
                        let ctrl_held = modifiers.ctrl;

                        for (row_idx, row) in p.rows.iter().enumerate() {
                            if !filter_lower.is_empty()
                                && !row.name.to_lowercase().contains(&filter_lower)
                            {
                                continue;
                            }
                            visible_count += 1;
                            let is_selected = p.selected.contains(&row_idx);
                            let row_h = 24.0;
                            let (row_rect, row_resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), row_h),
                                if in_archive {
                                    egui::Sense::click()
                                } else {
                                    egui::Sense::click_and_drag()
                                },
                            );

                            let hovered_drop = self.drag_sources.is_some()
                                && !in_archive
                                && row.is_dir
                                && pointer_pos.map(|pt| row_rect.contains(pt)).unwrap_or(false);

                            let row_bg = if hovered_drop {
                                theme::ACCENT_PRESSED
                            } else if is_selected {
                                ui.visuals().selection.bg_fill
                            } else if row_idx % 2 == 1 {
                                ui.visuals().faint_bg_color
                            } else {
                                Color32::TRANSPARENT
                            };
                            let text_color = if is_selected && !hovered_drop {
                                Color32::WHITE
                            } else {
                                ui.visuals().text_color()
                            };

                            if ui.is_rect_visible(row_rect) {
                                ui.painter().rect_filled(row_rect, egui::Rounding::ZERO, row_bg);
                                let mut row_ui = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(row_rect)
                                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                );
                                row_ui.spacing_mut().item_spacing.x = 0.0;
                                row_ui.add_space(pad_l);
                                row_ui.allocate_ui_with_layout(
                                    Vec2::new(name_w, row_h),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let icon = file_icon_for_name(&row.name, row.is_dir);
                                        draw_file_icon(ui, icon);
                                        if row.encrypted {
                                            draw_lock_badge(ui);
                                        }
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&row.name)
                                                    .color(text_color)
                                                    .size(12.5),
                                            )
                                            .truncate()
                                            .selectable(false),
                                        );
                                    },
                                );
                                row_ui.allocate_ui_with_layout(
                                    Vec2::new(size_w, row_h),
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add_space(8.0);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(if row.is_dir {
                                                    String::new()
                                                } else {
                                                    format_size(row.size)
                                                })
                                                .color(text_color)
                                                .monospace()
                                                .size(11.5),
                                            )
                                            .selectable(false),
                                        );
                                    },
                                );
                                if in_archive {
                                    row_ui.allocate_ui_with_layout(
                                        Vec2::new(packed_w, row_h),
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.add_space(8.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(
                                                        row.packed_size
                                                            .map(format_size)
                                                            .unwrap_or_else(|| "-".to_string()),
                                                    )
                                                    .color(text_color)
                                                    .monospace()
                                                    .size(11.5),
                                                )
                                                .selectable(false),
                                            );
                                        },
                                    );
                                } else {
                                    row_ui.allocate_ui_with_layout(
                                        Vec2::new(kind_w, row_h),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&row.kind)
                                                        .color(text_color)
                                                        .size(12.0),
                                                )
                                                .truncate()
                                                .selectable(false),
                                            );
                                        },
                                    );
                                }
                                row_ui.allocate_ui_with_layout(
                                    Vec2::new(date_w, row_h),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&row.modified)
                                                    .color(text_color)
                                                    .monospace()
                                                    .size(11.5),
                                            )
                                            .selectable(false),
                                        );
                                    },
                                );
                                if in_archive {
                                    row_ui.add(
                                        egui::Label::new(
                                            RichText::new(&row.extra)
                                                .color(text_color)
                                                .monospace()
                                                .size(11.0),
                                        )
                                        .selectable(false),
                                    );
                                }
                            }

                            if row_resp.drag_started() && !in_archive {
                                self.active_panel = idx;
                                if !p.selected.contains(&row_idx) {
                                    p.selected.clear();
                                    p.selected.insert(row_idx);
                                    p.last_clicked = Some(row_idx);
                                }
                                let sources = p.selected_paths();
                                if !sources.is_empty() {
                                    self.drag_sources = Some(sources);
                                }
                            }

                            if hovered_drop && pointer_released {
                                drop_into_folder = Some(row.full_path.clone());
                            }

                            if row_resp.clicked() {
                                self.active_panel = idx;
                                if modifiers.ctrl {
                                    if !p.selected.remove(&row_idx) {
                                        p.selected.insert(row_idx);
                                    }
                                    p.last_clicked = Some(row_idx);
                                } else if modifiers.shift {
                                    if let Some(last) = p.last_clicked {
                                        let (lo, hi) = if last < row_idx {
                                            (last, row_idx)
                                        } else {
                                            (row_idx, last)
                                        };
                                        p.selected.clear();
                                        for i in lo..=hi {
                                            p.selected.insert(i);
                                        }
                                    } else {
                                        p.selected.clear();
                                        p.selected.insert(row_idx);
                                    }
                                } else {
                                    p.selected.clear();
                                    p.selected.insert(row_idx);
                                    p.last_clicked = Some(row_idx);
                                }
                            }

                            if row_resp.double_clicked() && !in_archive {
                                self.active_panel = idx;
                                if row.is_dir {
                                    dbl_dir = Some(row.full_path.clone());
                                } else if archive::is_supported_archive(&row.full_path) {
                                    open_archive_req = Some(row.full_path.clone());
                                } else {
                                    open_with_default_app(&row.full_path);
                                }
                            }

                            row_resp.context_menu(|ui| {
                                if !p.selected.contains(&row_idx) {
                                    self.active_panel = idx;
                                    p.selected.clear();
                                    p.selected.insert(row_idx);
                                    p.last_clicked = Some(row_idx);
                                }
                                if !in_archive {
                                    if ui.button("Открыть").clicked() {
                                        if row.is_dir {
                                            dbl_dir = Some(row.full_path.clone());
                                        } else if archive::is_supported_archive(&row.full_path) {
                                            open_archive_req = Some(row.full_path.clone());
                                        } else {
                                            open_with_default_app(&row.full_path);
                                        }
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("Добавить к архиву...").clicked() {
                                        ctx_action = Some("add");
                                        ui.close_menu();
                                    }
                                }
                                if in_archive || archive::is_supported_archive(&row.full_path) {
                                    if ui.button("Извлечь...").clicked() {
                                        ctx_action = Some("extract");
                                        ui.close_menu();
                                    }
                                    if ui.button("Проверить архив").clicked() {
                                        ctx_action = Some("test");
                                        ui.close_menu();
                                    }
                                }
                                if !in_archive {
                                    ui.separator();
                                    if ui.button("Копировать...").clicked() {
                                        ctx_action = Some("copy");
                                        ui.close_menu();
                                    }
                                    if ui.button("Переместить...").clicked() {
                                        ctx_action = Some("move");
                                        ui.close_menu();
                                    }
                                    if ui.button("Переименовать (F2)").clicked() {
                                        ctx_action = Some("rename");
                                        ui.close_menu();
                                    }
                                    if ui.button("Удалить (Del)").clicked() {
                                        ctx_action = Some("delete");
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                if ui.button("Свойства / Контрольные суммы").clicked() {
                                    ctx_action = Some("info");
                                    ui.close_menu();
                                }
                            });
                        }

                        if visible_count == 0 {
                            ui.add_space(24.0);
                            ui.vertical_centered(|ui| {
                                let msg = if !filter_lower.is_empty() {
                                    "Нет совпадений по фильтру"
                                } else if in_archive {
                                    "Архив пуст"
                                } else {
                                    "Папка пуста"
                                };
                                ui.label(
                                    RichText::new(msg)
                                        .color(ui.visuals().weak_text_color())
                                        .size(13.0),
                                );
                            });
                        }

                        if dbl_go_up {
                            p.go_up();
                        } else if let Some(d) = dbl_dir {
                            p.current_dir = d;
                            p.refresh_fs();
                        }

                        if let Some(dest) = drop_into_folder {
                            if let Some(sources) = self.drag_sources.take() {
                                self.execute_internal_drop(sources, dest, ctrl_held);
                            }
                        }
                    });
            });

        if resp.response.clicked() {
            self.active_panel = idx;
        }
        if let Some(a) = open_archive_req {
            self.open_archive_async(idx, a, String::new());
        }
        if let Some(act) = ctx_action {
            match act {
                "add" => self.trigger_add_dialog(),
                "extract" => self.trigger_extract_dialog(),
                "test" => self.trigger_test_archive(),
                "copy" => self.trigger_copy_or_move(false),
                "move" => self.trigger_copy_or_move(true),
                "delete" => self.trigger_delete(),
                "info" => self.trigger_info(),
                "rename" => {
                    let p = &self.panels[self.active_panel];
                    if let Some(&ri) = p.selected.iter().next() {
                        let r = &p.rows[ri];
                        self.prompt_dialog = Some(TextPromptDialog {
                            title: "Переименовать".to_string(),
                            label: "Новое имя:".to_string(),
                            value: r.name.clone(),
                            action: TextPromptAction::Rename(r.full_path.clone()),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    fn draw_dialogs(&mut self, ctx: &egui::Context) {
        // Add to Archive dialog
        let mut close_add = false;
        let mut start_add: Option<(Vec<PathBuf>, PathBuf, ArchiveFormat, u32, String)> = None;
        if let Some(dlg) = &mut self.add_dialog {
            egui::Window::new("Добавить к архиву")
                .collapsible(false)
                .resizable(false)
                .default_width(440.0)
                .show(ctx, |ui| {
                    egui::Grid::new("add_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label("Архив:");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut dlg.archive_path).desired_width(290.0));
                            if ui.button("...").clicked() {
                                if let Some(p) = rfd::FileDialog::new().save_file() {
                                    dlg.archive_path = p.display().to_string();
                                }
                            }
                        });
                        ui.end_row();

                        ui.label("Формат архива:");
                        let prev = dlg.format;
                        egui::ComboBox::from_id_salt("add_fmt_combo")
                            .width(220.0)
                            .selected_text(dlg.format.label())
                            .show_ui(ui, |ui| {
                                for &f in ArchiveFormat::ALL {
                                    ui.selectable_value(&mut dlg.format, f, f.label());
                                }
                            });
                        if dlg.format != prev {
                            let p = Path::new(&dlg.archive_path);
                            if let Some(stem) = p.file_stem() {
                                let base = stem.to_string_lossy();
                                let clean = base.strip_suffix(".tar").unwrap_or(&base);
                                let parent = p.parent().unwrap_or_else(|| Path::new(""));
                                dlg.archive_path = parent
                                    .join(format!("{clean}.{}", dlg.format.ext()))
                                    .display()
                                    .to_string();
                            }
                        }
                        ui.end_row();

                        ui.label("Уровень сжатия:");
                        let level_label = match dlg.level {
                            0 => "0 - Без сжатия (Быстро)",
                            1..=2 => "1 - Скоростной",
                            3..=4 => "3 - Быстрый",
                            5..=6 => "5 - Нормальный",
                            7..=8 => "7 - Максимальный",
                            _ => "9 - Ультра",
                        };
                        ui.add(egui::Slider::new(&mut dlg.level, 0..=9).text(level_label));
                        ui.end_row();

                        if dlg.format.supports_password() {
                            ui.label("Шифрование (пароль):");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut dlg.password)
                                        .password(!dlg.show_password)
                                        .desired_width(200.0),
                                );
                                ui.checkbox(&mut dlg.show_password, "Показать");
                            });
                            ui.end_row();
                        }
                    });

                    if dlg.format.single_file_only() {
                        ui.colored_label(
                            Color32::from_rgb(180, 100, 0),
                            "Внимание: этот формат сжимает только 1 файл.",
                        );
                    }

                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            start_add = Some((
                                dlg.sources.clone(),
                                PathBuf::from(dlg.archive_path.trim()),
                                dlg.format,
                                dlg.level,
                                dlg.password.clone(),
                            ));
                            close_add = true;
                        }
                        if ui.button("Отмена").clicked() {
                            close_add = true;
                        }
                    });
                });
        }
        if close_add {
            self.add_dialog = None;
        }
        if let Some((sources, out, fmt, level, pw)) = start_add {
            self.start_worker("Создание архива", move |cancel, tx| {
                match archive::create_archive(&sources, &out, fmt, level, &pw, &cancel, |u| {
                    let _ = tx.send(WorkerEvent::Progress(u));
                }) {
                    Ok(()) => {
                        let _ = tx.send(WorkerEvent::Done(format!("Создан архив: {}", out.display())));
                    }
                    Err(e) => {
                        let _ = tx.send(WorkerEvent::Error(e));
                    }
                }
            });
        }

        // Extract dialog
        let mut close_ext = false;
        let mut start_ext: Option<(PathBuf, PathBuf, String)> = None;
        if let Some(dlg) = &mut self.extract_dialog {
            egui::Window::new("Извлечь")
                .collapsible(false)
                .resizable(false)
                .default_width(420.0)
                .show(ctx, |ui| {
                    ui.label(format!("Архив: {}", dlg.archive_path.display()));
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Куда:");
                        ui.add(egui::TextEdit::singleline(&mut dlg.dest_dir).desired_width(290.0));
                        if ui.button("...").clicked() {
                            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                                dlg.dest_dir = d.display().to_string();
                            }
                        }
                    });
                    ui.checkbox(&mut dlg.to_subfolder, "Распаковать в подпапку с именем архива");
                    ui.horizontal(|ui| {
                        ui.label("Пароль (если есть):");
                        ui.add(
                            egui::TextEdit::singleline(&mut dlg.password)
                                .password(!dlg.show_password)
                                .desired_width(180.0),
                        );
                        ui.checkbox(&mut dlg.show_password, "Показать");
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            let mut dest = PathBuf::from(dlg.dest_dir.trim());
                            if dlg.to_subfolder {
                                if let Some(stem) = dlg.archive_path.file_stem() {
                                    dest = dest.join(stem);
                                }
                            }
                            start_ext = Some((dlg.archive_path.clone(), dest, dlg.password.clone()));
                            close_ext = true;
                        }
                        if ui.button("Отмена").clicked() {
                            close_ext = true;
                        }
                    });
                });
        }
        if close_ext {
            self.extract_dialog = None;
        }
        if let Some((arch, dest, pw)) = start_ext {
            self.start_worker("Извлечение архива", move |cancel, tx| {
                match archive::extract_archive(&arch, &dest, &pw, &cancel, |u| {
                    let _ = tx.send(WorkerEvent::Progress(u));
                }) {
                    Ok(()) => {
                        let _ = tx.send(WorkerEvent::Done(format!("Извлечено в: {}", dest.display())));
                    }
                    Err(e) => {
                        let _ = tx.send(WorkerEvent::Error(e));
                    }
                }
            });
        }

        // Generic prompt dialog (New Folder, Rename, Copy, Move, OpenPassword)
        let mut close_prompt = false;
        let mut prompt_exec: Option<(String, TextPromptAction)> = None;
        if let Some(dlg) = &mut self.prompt_dialog {
            let is_pw = matches!(dlg.action, TextPromptAction::OpenPassword(_, _));
            egui::Window::new(&dlg.title)
                .collapsible(false)
                .resizable(false)
                .default_width(360.0)
                .show(ctx, |ui| {
                    ui.label(&dlg.label);
                    ui.add(
                        egui::TextEdit::singleline(&mut dlg.value)
                            .password(is_pw)
                            .desired_width(330.0),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            let action = std::mem::replace(&mut dlg.action, TextPromptAction::NewFolder);
                            prompt_exec = Some((dlg.value.clone(), action));
                            close_prompt = true;
                        }
                        if ui.button("Отмена").clicked() {
                            close_prompt = true;
                        }
                    });
                });
        }
        if close_prompt {
            self.prompt_dialog = None;
        }
        if let Some((val, action)) = prompt_exec {
            match action {
                TextPromptAction::NewFolder => {
                    let name = val.trim();
                    if !name.is_empty() {
                        let target = self.panels[self.active_panel].current_dir.join(name);
                        match fs::create_dir_all(&target) {
                            Ok(()) => {
                                self.status = format!("Создана папка: {name}");
                                self.panels[self.active_panel].refresh_fs();
                            }
                            Err(e) => self.status = format!("Ошибка: {e}"),
                        }
                    }
                }
                TextPromptAction::Rename(old) => {
                    let new_name = val.trim();
                    if !new_name.is_empty() {
                        if let Some(parent) = old.parent() {
                            match fs::rename(&old, parent.join(new_name)) {
                                Ok(()) => {
                                    self.status = format!("Переименовано в: {new_name}");
                                    self.panels[self.active_panel].refresh_fs();
                                }
                                Err(e) => self.status = format!("Ошибка: {e}"),
                            }
                        }
                    }
                }
                TextPromptAction::CopyTo(paths) => {
                    let dest = PathBuf::from(val.trim());
                    self.start_worker("Копирование", move |_cancel, tx| {
                        for p in paths {
                            if let Some(name) = p.file_name() {
                                if let Err(e) = copy_recursive(&p, &dest.join(name)) {
                                    let _ = tx.send(WorkerEvent::Error(e.to_string()));
                                    return;
                                }
                            }
                        }
                        let _ = tx.send(WorkerEvent::Done(format!("Скопировано в: {}", dest.display())));
                    });
                }
                TextPromptAction::MoveTo(paths) => {
                    let dest = PathBuf::from(val.trim());
                    self.start_worker("Перемещение", move |_cancel, tx| {
                        for p in paths {
                            if let Some(name) = p.file_name() {
                                let target = dest.join(name);
                                if fs::rename(&p, &target).is_err() {
                                    if let Err(e) = copy_recursive(&p, &target) {
                                        let _ = tx.send(WorkerEvent::Error(e.to_string()));
                                        return;
                                    }
                                    let _ = if p.is_dir() {
                                        fs::remove_dir_all(&p)
                                    } else {
                                        fs::remove_file(&p)
                                    };
                                }
                            }
                        }
                        let _ = tx.send(WorkerEvent::Done(format!("Перемещено в: {}", dest.display())));
                    });
                }
                TextPromptAction::OpenPassword(panel_idx, path) => {
                    self.open_archive_async(panel_idx, path, val);
                }
            }
        }

        // Delete confirmation
        let mut del_exec: Option<Vec<PathBuf>> = None;
        let mut close_del = false;
        if let Some(paths) = &self.delete_confirm {
            egui::Window::new("Подтверждение удаления")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!("Удалить выбранные элементы ({}) безвозвратно?", paths.len()));
                    ui.horizontal(|ui| {
                        if ui.button("Удалить").clicked() {
                            del_exec = Some(paths.clone());
                            close_del = true;
                        }
                        if ui.button("Отмена").clicked() {
                            close_del = true;
                        }
                    });
                });
        }
        if close_del {
            self.delete_confirm = None;
        }
        if let Some(paths) = del_exec {
            let mut errs = 0usize;
            for p in &paths {
                let res = if p.is_dir() {
                    fs::remove_dir_all(p)
                } else {
                    fs::remove_file(p)
                };
                if res.is_err() {
                    errs += 1;
                }
            }
            self.panels[self.active_panel].refresh_fs();
            self.status = if errs == 0 {
                format!("Удалено элементов: {}", paths.len())
            } else {
                format!("Удалено с ошибками ({errs})")
            };
        }

        // Properties / Checksum dialog
        let mut close_info = false;
        if let Some(dlg) = &self.info_dialog {
            egui::Window::new("Свойства / Контрольные суммы")
                .collapsible(false)
                .resizable(false)
                .default_width(480.0)
                .show(ctx, |ui| {
                    egui::Grid::new("info_grid").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                        ui.strong("Путь:");
                        ui.label(dlg.path.display().to_string());
                        ui.end_row();
                        ui.strong("Тип:");
                        ui.label(if dlg.is_dir { "Папка" } else { "Файл" });
                        ui.end_row();
                        ui.strong("Размер:");
                        ui.label(format!("{} ({} Б)", format_size(dlg.size), dlg.size));
                        ui.end_row();
                        ui.strong("Изменён:");
                        ui.label(&dlg.modified);
                        ui.end_row();
                        if let Some(sums) = &dlg.checksums {
                            ui.strong("CRC32:");
                            ui.horizontal(|ui| {
                                ui.monospace(&sums.crc32);
                                if ui.small_button("Копир.").clicked() {
                                    ctx.copy_text(sums.crc32.clone());
                                }
                            });
                            ui.end_row();
                            ui.strong("MD5:");
                            ui.horizontal(|ui| {
                                ui.monospace(&sums.md5);
                                if ui.small_button("Копир.").clicked() {
                                    ctx.copy_text(sums.md5.clone());
                                }
                            });
                            ui.end_row();
                            ui.strong("SHA-256:");
                            ui.horizontal(|ui| {
                                ui.monospace(&sums.sha256);
                                if ui.small_button("Копир.").clicked() {
                                    ctx.copy_text(sums.sha256.clone());
                                }
                            });
                            ui.end_row();
                        } else if let Some(err) = &dlg.error {
                            ui.strong("Ошибка:");
                            ui.colored_label(Color32::RED, err);
                            ui.end_row();
                        } else if !dlg.is_dir {
                            ui.strong("Хеши:");
                            ui.label("Вычисление...");
                            ui.end_row();
                        }
                    });
                    ui.separator();
                    if ui.button("Закрыть").clicked() {
                        close_info = true;
                    }
                });
        }
        if close_info {
            self.info_dialog = None;
        }

        // About dialog
        if self.about_open {
            egui::Window::new("О программе")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.heading("Packrs v0.2.0");
                    ui.label("Быстрый и лёгкий архиватор на Rust.");
                    ui.label("Форматы: 7z, ZIP (AES-256), TAR, TAR.GZ, TAR.BZ2, TAR.XZ, TAR.ZST, GZ, BZ2, XZ, ZST.");
                    ui.label("Контрольные суммы: CRC32, MD5, SHA-256.");
                    ui.separator();
                    if ui.button("OK").clicked() {
                        self.about_open = false;
                    }
                });
        }

        // External Drag & Drop choice dialog
        let mut ext_action: Option<(Vec<PathBuf>, bool)> = None;
        let mut close_ext_drop = false;
        if let Some(files) = &self.external_drop_choice {
            egui::Window::new("Перетаскивание файлов")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!("Перетащено элементов: {}", files.len()));
                    ui.label("Что сделать с файлами?");
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Добавить в архив...").clicked() {
                            ext_action = Some((files.clone(), true));
                            close_ext_drop = true;
                        }
                        if ui.button("Копировать в текущую папку").clicked() {
                            ext_action = Some((files.clone(), false));
                            close_ext_drop = true;
                        }
                        if ui.button("Отмена").clicked() {
                            close_ext_drop = true;
                        }
                    });
                });
        }
        if close_ext_drop {
            self.external_drop_choice = None;
        }
        if let Some((files, add_to_archive)) = ext_action {
            if add_to_archive {
                let p = &self.panels[self.active_panel];
                let fmt = ArchiveFormat::SevenZ;
                let out = p.current_dir.join(format!("archive.{}", fmt.ext()));
                self.add_dialog = Some(AddDialog {
                    sources: files,
                    archive_path: out.display().to_string(),
                    format: fmt,
                    level: 5,
                    password: String::new(),
                    show_password: false,
                });
            } else {
                let dest = self.panels[self.active_panel].current_dir.clone();
                self.execute_internal_drop(files, dest, true);
            }
        }
    }

    fn execute_internal_drop(&mut self, sources: Vec<PathBuf>, dest_dir: PathBuf, is_copy: bool) {
        let filtered: Vec<PathBuf> = sources
            .into_iter()
            .filter(|s| s != &dest_dir && s.parent() != Some(dest_dir.as_path()))
            .collect();
        if filtered.is_empty() {
            return;
        }
        let title = if is_copy { "Копирование" } else { "Перемещение" };
        self.start_worker(title, move |_cancel, tx| {
            for p in filtered {
                if let Some(name) = p.file_name() {
                    let target = dest_dir.join(name);
                    if is_copy {
                        if let Err(e) = copy_recursive(&p, &target) {
                            let _ = tx.send(WorkerEvent::Error(e.to_string()));
                            return;
                        }
                    } else if fs::rename(&p, &target).is_err() {
                        if let Err(e) = copy_recursive(&p, &target) {
                            let _ = tx.send(WorkerEvent::Error(e.to_string()));
                            return;
                        }
                        let _ = if p.is_dir() {
                            fs::remove_dir_all(&p)
                        } else {
                            fs::remove_file(&p)
                        };
                    }
                }
            }
            let verb = if is_copy { "Скопировано" } else { "Перемещено" };
            let _ = tx.send(WorkerEvent::Done(format!("{verb} в: {}", dest_dir.display())));
        });
    }
}

impl eframe::App for PackrsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);
        self.handle_shortcuts(ctx);
        self.handle_dropped_files(ctx);

        // Top menu + classic iconic toolbar (auto height so labels are never clipped)
        egui::TopBottomPanel::top("top_chrome")
            .resizable(false)
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(egui::Margin::symmetric(6.0, 4.0)),
            )
            .show(ctx, |ui| {
                self.draw_menu_bar(ui, ctx);
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(2.0);
                self.draw_toolbar(ui);
                ui.add_space(2.0);
            });

        // Bottom status bar with live progress & cancel
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(cancel) = &self.job_cancel {
                    if let Some(prog) = &self.job_progress {
                        let frac = if prog.total > 0 {
                            (prog.done as f32 / prog.total as f32).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        ui.add(egui::ProgressBar::new(frac).desired_width(180.0).show_percentage());
                        ui.label(&prog.current_file);
                    } else {
                        ui.spinner();
                        ui.label(&self.status);
                    }
                    if ui.small_button("Отмена").clicked() {
                        cancel.store(true, Ordering::Relaxed);
                    }
                } else {
                    let p = &self.panels[self.active_panel];
                    let (sel_c, sel_s) = p.selected_summary();
                    let (tot_c, tot_s) = p.total_summary();
                    ui.label(format!(
                        "Выбрано: {sel_c} / {tot_c} ({} из {})",
                        format_size(sel_s),
                        format_size(tot_s)
                    ));
                    ui.separator();
                    ui.label(&self.status);
                }
            });
        });

        // Central file manager (1 or 2 panels)
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(egui::Margin::same(4.0)))
            .show(ctx, |ui| {
                if self.two_panels {
                    let half = (ui.available_width() - 6.0) / 2.0;
                    ui.horizontal(|ui| {
                        ui.allocate_ui(Vec2::new(half, ui.available_height()), |ui| {
                            self.draw_panel(ui, 0);
                        });
                        ui.allocate_ui(Vec2::new(half, ui.available_height()), |ui| {
                            self.draw_panel(ui, 1);
                        });
                    });
                } else {
                    self.draw_panel(ui, 0);
                }
            });

        self.draw_dialogs(ctx);

        // Floating tooltip preview while dragging files internally
        if let Some(sources) = &self.drag_sources {
            if let Some(pos) = ctx.pointer_interact_pos() {
                let copy = ctx.input(|i| i.modifiers.ctrl);
                let label = if copy {
                    format!("Копировать: {} эл.", sources.len())
                } else {
                    format!("Переместить: {} эл. (Ctrl = копир.)", sources.len())
                };
                egui::Area::new(egui::Id::new("drag_preview"))
                    .fixed_pos(pos + Vec2::new(14.0, 14.0))
                    .order(egui::Order::Tooltip)
                    .interactable(false)
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.label(label);
                        });
                    });
            }
            if ctx.input(|i| i.pointer.any_released()) {
                self.drag_sources = None;
            }
        }
    }
}

fn open_with_default_app(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

fn favorites_file_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("packrs").join("favorites.txt"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/packrs/favorites.txt"))
    }
}

fn load_favorites() -> Vec<PathBuf> {
    let Some(path) = favorites_file_path() else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect()
}

fn save_favorites(favs: &[PathBuf]) {
    let Some(path) = favorites_file_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let body = favs
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let _ = fs::write(path, body);
}

fn copy_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let e = entry?;
            copy_recursive(&e.path(), &dst.join(e.file_name()))?;
        }
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
    }
    Ok(())
}

fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} ГБ", b / GB)
    } else if b >= MB {
        format!("{:.2} МБ", b / MB)
    } else if b >= KB {
        format!("{:.1} КБ", b / KB)
    } else {
        format!("{bytes} Б")
    }
}

fn detect_drives() -> Vec<PathBuf> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        for letter in b'A'..=b'Z' {
            let p = PathBuf::from(format!("{}:\\", letter as char));
            if p.exists() {
                out.push(p);
            }
        }
    }
    #[cfg(not(windows))]
    {
        out.push(PathBuf::from("/"));
    }
    out
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1024.0, 620.0])
            .with_min_inner_size([680.0, 400.0])
            .with_title("Packrs — File Manager"),
        ..Default::default()
    };
    eframe::run_native(
        "Packrs",
        options,
        Box::new(|cc| Ok(Box::new(PackrsApp::new(cc)))),
    )
}
