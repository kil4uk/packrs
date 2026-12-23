use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use bzip2::read::BzDecoder;
use bzip2::write::BzEncoder;
use chrono::{DateTime, Local};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use walkdir::WalkDir;
use xz2::read::XzDecoder;
use xz2::write::XzEncoder;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const STREAM_BUF: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ArchiveFormat {
    #[default]
    SevenZ,
    Zip,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    Gz,
    Bz2,
    Xz,
    Zst,
}

impl ArchiveFormat {
    pub const ALL: &'static [ArchiveFormat] = &[
        Self::SevenZ,
        Self::Zip,
        Self::Tar,
        Self::TarGz,
        Self::TarBz2,
        Self::TarXz,
        Self::TarZst,
        Self::Gz,
        Self::Bz2,
        Self::Xz,
        Self::Zst,
    ];

    pub fn ext(self) -> &'static str {
        match self {
            Self::SevenZ => "7z",
            Self::Zip => "zip",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::TarBz2 => "tar.bz2",
            Self::TarXz => "tar.xz",
            Self::TarZst => "tar.zst",
            Self::Gz => "gz",
            Self::Bz2 => "bz2",
            Self::Xz => "xz",
            Self::Zst => "zst",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SevenZ => "7z (LZMA2)",
            Self::Zip => "zip (Deflate / AES)",
            Self::Tar => "tar (без сжатия)",
            Self::TarGz => "tar.gz (GZip)",
            Self::TarBz2 => "tar.bz2 (BZip2)",
            Self::TarXz => "tar.xz (XZ / LZMA2)",
            Self::TarZst => "tar.zst (Zstandard)",
            Self::Gz => "gz (1 файл)",
            Self::Bz2 => "bz2 (1 файл)",
            Self::Xz => "xz (1 файл)",
            Self::Zst => "zst (1 файл)",
        }
    }

    pub fn supports_password(self) -> bool {
        matches!(self, Self::Zip | Self::SevenZ)
    }

    pub fn single_file_only(self) -> bool {
        matches!(self, Self::Gz | Self::Bz2 | Self::Xz | Self::Zst)
    }
}

#[derive(Clone, Debug)]
pub struct ArchiveEntry {
    pub name: String,
    pub size: u64,
    pub packed_size: Option<u64>,
    pub is_dir: bool,
    pub modified: String,
    pub method: String,
    pub crc: String,
    pub encrypted: bool,
}

#[derive(Clone, Debug)]
pub struct ProgressUpdate {
    pub current_file: String,
    pub done: u64,
    pub total: u64,
}

pub fn is_supported_archive(path: &Path) -> bool {
    let s = path.to_string_lossy().to_lowercase();
    s.ends_with(".7z")
        || s.ends_with(".zip")
        || s.ends_with(".tar")
        || s.ends_with(".tar.gz")
        || s.ends_with(".tgz")
        || s.ends_with(".tar.bz2")
        || s.ends_with(".tbz2")
        || s.ends_with(".tar.xz")
        || s.ends_with(".txz")
        || s.ends_with(".tar.zst")
        || s.ends_with(".tzst")
        || s.ends_with(".gz")
        || s.ends_with(".bz2")
        || s.ends_with(".xz")
        || s.ends_with(".zst")
}

pub fn detect_format(path: &Path) -> Option<ArchiveFormat> {
    let s = path.to_string_lossy().to_lowercase();
    if s.ends_with(".7z") {
        Some(ArchiveFormat::SevenZ)
    } else if s.ends_with(".zip") {
        Some(ArchiveFormat::Zip)
    } else if s.ends_with(".tar.gz") || s.ends_with(".tgz") {
        Some(ArchiveFormat::TarGz)
    } else if s.ends_with(".tar.bz2") || s.ends_with(".tbz2") {
        Some(ArchiveFormat::TarBz2)
    } else if s.ends_with(".tar.xz") || s.ends_with(".txz") {
        Some(ArchiveFormat::TarXz)
    } else if s.ends_with(".tar.zst") || s.ends_with(".tzst") {
        Some(ArchiveFormat::TarZst)
    } else if s.ends_with(".tar") {
        Some(ArchiveFormat::Tar)
    } else if s.ends_with(".gz") {
        Some(ArchiveFormat::Gz)
    } else if s.ends_with(".bz2") {
        Some(ArchiveFormat::Bz2)
    } else if s.ends_with(".xz") {
        Some(ArchiveFormat::Xz)
    } else if s.ends_with(".zst") {
        Some(ArchiveFormat::Zst)
    } else {
        None
    }
}

fn single_file_inner_name(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "extracted".to_string())
}

fn format_zip_time(dt: Option<zip::DateTime>) -> String {
    match dt {
        Some(t) => format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            t.year(),
            t.month(),
            t.day(),
            t.hour(),
            t.minute()
        ),
        None => "-".to_string(),
    }
}

fn format_unix_time(ts: u64) -> String {
    if ts == 0 {
        return "-".to_string();
    }
    let dt = DateTime::from_timestamp(ts as i64, 0)
        .map(|u| u.with_timezone(&Local))
        .map(|l| l.format("%Y-%m-%d %H:%M").to_string());
    dt.unwrap_or_else(|| "-".to_string())
}

fn check_cancel(cancel: &Arc<AtomicBool>) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Операция отменена пользователем".to_string())
    } else {
        Ok(())
    }
}

pub fn list_archive(path: &Path, password: &str) -> Result<Vec<ArchiveEntry>, String> {
    let fmt = detect_format(path).ok_or_else(|| "Неподдерживаемый формат архива".to_string())?;
    let mut out = Vec::new();

    match fmt {
        ArchiveFormat::Zip => {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
            for i in 0..archive.len() {
                let name;
                let size;
                let packed;
                let is_dir;
                let modified;
                let method;
                let crc;
                let encrypted;
                if password.is_empty() {
                    let f = archive.by_index_raw(i).map_err(|e| e.to_string())?;
                    name = f.name().to_string();
                    size = f.size();
                    packed = f.compressed_size();
                    is_dir = f.is_dir();
                    modified = format_zip_time(f.last_modified());
                    method = format!("{:?}", f.compression());
                    crc = format!("{:08X}", f.crc32());
                    encrypted = f.encrypted();
                } else {
                    let f = archive
                        .by_index_decrypt(i, password.as_bytes())
                        .map_err(|e| e.to_string())?;
                    name = f.name().to_string();
                    size = f.size();
                    packed = f.compressed_size();
                    is_dir = f.is_dir();
                    modified = format_zip_time(f.last_modified());
                    method = format!("{:?}", f.compression());
                    crc = format!("{:08X}", f.crc32());
                    encrypted = f.encrypted();
                }
                out.push(ArchiveEntry {
                    name,
                    size,
                    packed_size: Some(packed),
                    is_dir,
                    modified,
                    method,
                    crc,
                    encrypted,
                });
            }
        }
        ArchiveFormat::SevenZ => {
            let pw = if password.is_empty() {
                sevenz_rust::Password::empty()
            } else {
                sevenz_rust::Password::from(password)
            };
            let reader = sevenz_rust::SevenZReader::open(path, pw).map_err(|e| e.to_string())?;
            for f in &reader.archive().files {
                out.push(ArchiveEntry {
                    name: f.name.clone(),
                    size: f.size,
                    packed_size: None,
                    is_dir: f.is_directory,
                    modified: if f.has_last_modified_date {
                        let nt = f.last_modified_date;
                        let st: std::time::SystemTime = nt.into();
                        let dt: DateTime<Local> = st.into();
                        dt.format("%Y-%m-%d %H:%M").to_string()
                    } else {
                        "-".to_string()
                    },
                    method: "LZMA2".to_string(),
                    crc: if f.has_crc {
                        format!("{:08X}", f.crc)
                    } else {
                        "-".to_string()
                    },
                    encrypted: false,
                });
            }
        }
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarZst => {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let reader: Box<dyn Read> = match fmt {
                ArchiveFormat::Tar => Box::new(file),
                ArchiveFormat::TarGz => Box::new(GzDecoder::new(file)),
                ArchiveFormat::TarBz2 => Box::new(BzDecoder::new(file)),
                ArchiveFormat::TarXz => Box::new(XzDecoder::new(file)),
                ArchiveFormat::TarZst => {
                    Box::new(zstd::Decoder::new(file).map_err(|e| e.to_string())?)
                }
                _ => unreachable!(),
            };
            let mut archive = tar::Archive::new(reader);
            for entry in archive.entries().map_err(|e| e.to_string())? {
                let e = entry.map_err(|e| e.to_string())?;
                let mtime = e.header().mtime().unwrap_or(0);
                out.push(ArchiveEntry {
                    name: e.path().map_err(|e| e.to_string())?.to_string_lossy().to_string(),
                    size: e.size(),
                    packed_size: None,
                    is_dir: e.header().entry_type().is_dir(),
                    modified: format_unix_time(mtime),
                    method: fmt.ext().to_uppercase(),
                    crc: "-".to_string(),
                    encrypted: false,
                });
            }
        }
        ArchiveFormat::Gz | ArchiveFormat::Bz2 | ArchiveFormat::Xz | ArchiveFormat::Zst => {
            let packed = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            out.push(ArchiveEntry {
                name: single_file_inner_name(path),
                size: packed,
                packed_size: Some(packed),
                is_dir: false,
                modified: "-".to_string(),
                method: fmt.ext().to_uppercase(),
                crc: "-".to_string(),
                encrypted: false,
            });
        }
    }

    Ok(out)
}

pub fn extract_archive(
    path: &Path,
    dest: &Path,
    password: &str,
    cancel: &Arc<AtomicBool>,
    on_progress: impl Fn(ProgressUpdate),
) -> Result<(), String> {
    let fmt = detect_format(path).ok_or_else(|| "Неподдерживаемый формат архива".to_string())?;
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;

    match fmt {
        ArchiveFormat::Zip => {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
            let total = archive.len() as u64;
            let mut buf = vec![0u8; STREAM_BUF];

            for i in 0..archive.len() {
                check_cancel(cancel)?;
                let mut entry = if password.is_empty() {
                    archive.by_index(i).map_err(|e| e.to_string())?
                } else {
                    archive
                        .by_index_decrypt(i, password.as_bytes())
                        .map_err(|e| e.to_string())?
                };
                let entry_name = entry.name().to_string();
                on_progress(ProgressUpdate {
                    current_file: entry_name.clone(),
                    done: i as u64,
                    total,
                });

                let Some(rel) = entry.enclosed_name() else {
                    continue;
                };
                let out_path = dest.join(rel);
                if entry.is_dir() {
                    fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
                } else {
                    if let Some(parent) = out_path.parent() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
                    stream_copy(&mut entry, &mut out_file, &mut buf, cancel)?;
                }
            }
            on_progress(ProgressUpdate {
                current_file: "Готово".to_string(),
                done: total,
                total,
            });
        }
        ArchiveFormat::SevenZ => {
            let pw = if password.is_empty() {
                sevenz_rust::Password::empty()
            } else {
                sevenz_rust::Password::from(password)
            };
            let mut reader = sevenz_rust::SevenZReader::open(path, pw).map_err(|e| e.to_string())?;
            let total = reader.archive().files.len() as u64;
            let mut done = 0u64;
            reader
                .for_each_entries(|entry, r| {
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(false);
                    }
                    on_progress(ProgressUpdate {
                        current_file: entry.name.clone(),
                        done,
                        total,
                    });
                    let out_path = dest.join(&entry.name);
                    if entry.is_directory {
                        fs::create_dir_all(&out_path)?;
                    } else {
                        if let Some(parent) = out_path.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        let mut out_file = File::create(&out_path)?;
                        io::copy(r, &mut out_file)?;
                    }
                    done += 1;
                    Ok(true)
                })
                .map_err(|e| e.to_string())?;
            check_cancel(cancel)?;
            on_progress(ProgressUpdate {
                current_file: "Готово".to_string(),
                done: total,
                total,
            });
        }
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarZst => {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let reader: Box<dyn Read> = match fmt {
                ArchiveFormat::Tar => Box::new(file),
                ArchiveFormat::TarGz => Box::new(GzDecoder::new(file)),
                ArchiveFormat::TarBz2 => Box::new(BzDecoder::new(file)),
                ArchiveFormat::TarXz => Box::new(XzDecoder::new(file)),
                ArchiveFormat::TarZst => {
                    Box::new(zstd::Decoder::new(file).map_err(|e| e.to_string())?)
                }
                _ => unreachable!(),
            };
            let mut archive = tar::Archive::new(reader);
            let mut count = 0u64;
            for entry in archive.entries().map_err(|e| e.to_string())? {
                check_cancel(cancel)?;
                let mut e = entry.map_err(|e| e.to_string())?;
                let name = e
                    .path()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                on_progress(ProgressUpdate {
                    current_file: name,
                    done: count,
                    total: 0,
                });
                e.unpack_in(dest).map_err(|e| e.to_string())?;
                count += 1;
            }
        }
        ArchiveFormat::Gz | ArchiveFormat::Bz2 | ArchiveFormat::Xz | ArchiveFormat::Zst => {
            let inner = single_file_inner_name(path);
            let out_path = dest.join(&inner);
            on_progress(ProgressUpdate {
                current_file: inner,
                done: 0,
                total: 1,
            });
            let file = File::open(path).map_err(|e| e.to_string())?;
            let mut reader: Box<dyn Read> = match fmt {
                ArchiveFormat::Gz => Box::new(GzDecoder::new(file)),
                ArchiveFormat::Bz2 => Box::new(BzDecoder::new(file)),
                ArchiveFormat::Xz => Box::new(XzDecoder::new(file)),
                ArchiveFormat::Zst => {
                    Box::new(zstd::Decoder::new(file).map_err(|e| e.to_string())?)
                }
                _ => unreachable!(),
            };
            let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; STREAM_BUF];
            stream_copy(&mut reader, &mut out_file, &mut buf, cancel)?;
            on_progress(ProgressUpdate {
                current_file: "Готово".to_string(),
                done: 1,
                total: 1,
            });
        }
    }

    Ok(())
}

pub fn test_archive(
    path: &Path,
    password: &str,
    cancel: &Arc<AtomicBool>,
    on_progress: impl Fn(ProgressUpdate),
) -> Result<String, String> {
    let fmt = detect_format(path).ok_or_else(|| "Неподдерживаемый формат архива".to_string())?;
    let mut buf = vec![0u8; STREAM_BUF];
    let mut tested = 0u64;

    match fmt {
        ArchiveFormat::Zip => {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
            let total = archive.len() as u64;
            for i in 0..archive.len() {
                check_cancel(cancel)?;
                let mut entry = if password.is_empty() {
                    archive.by_index(i).map_err(|e| e.to_string())?
                } else {
                    archive
                        .by_index_decrypt(i, password.as_bytes())
                        .map_err(|e| e.to_string())?
                };
                on_progress(ProgressUpdate {
                    current_file: entry.name().to_string(),
                    done: i as u64,
                    total,
                });
                let mut sink = io::sink();
                stream_copy(&mut entry, &mut sink, &mut buf, cancel)?;
                tested += 1;
            }
        }
        ArchiveFormat::SevenZ => {
            let pw = if password.is_empty() {
                sevenz_rust::Password::empty()
            } else {
                sevenz_rust::Password::from(password)
            };
            let mut reader = sevenz_rust::SevenZReader::open(path, pw).map_err(|e| e.to_string())?;
            let total = reader.archive().files.len() as u64;
            reader
                .for_each_entries(|entry, r| {
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(false);
                    }
                    on_progress(ProgressUpdate {
                        current_file: entry.name.clone(),
                        done: tested,
                        total,
                    });
                    if !entry.is_directory {
                        let _ = io::copy(r, &mut io::sink())?;
                    }
                    tested += 1;
                    Ok(true)
                })
                .map_err(|e| e.to_string())?;
            check_cancel(cancel)?;
        }
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarZst => {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let reader: Box<dyn Read> = match fmt {
                ArchiveFormat::Tar => Box::new(file),
                ArchiveFormat::TarGz => Box::new(GzDecoder::new(file)),
                ArchiveFormat::TarBz2 => Box::new(BzDecoder::new(file)),
                ArchiveFormat::TarXz => Box::new(XzDecoder::new(file)),
                ArchiveFormat::TarZst => {
                    Box::new(zstd::Decoder::new(file).map_err(|e| e.to_string())?)
                }
                _ => unreachable!(),
            };
            let mut archive = tar::Archive::new(reader);
            for entry in archive.entries().map_err(|e| e.to_string())? {
                check_cancel(cancel)?;
                let mut e = entry.map_err(|e| e.to_string())?;
                let name = e
                    .path()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                on_progress(ProgressUpdate {
                    current_file: name,
                    done: tested,
                    total: 0,
                });
                let mut sink = io::sink();
                stream_copy(&mut e, &mut sink, &mut buf, cancel)?;
                tested += 1;
            }
        }
        ArchiveFormat::Gz | ArchiveFormat::Bz2 | ArchiveFormat::Xz | ArchiveFormat::Zst => {
            let file = File::open(path).map_err(|e| e.to_string())?;
            let mut reader: Box<dyn Read> = match fmt {
                ArchiveFormat::Gz => Box::new(GzDecoder::new(file)),
                ArchiveFormat::Bz2 => Box::new(BzDecoder::new(file)),
                ArchiveFormat::Xz => Box::new(XzDecoder::new(file)),
                ArchiveFormat::Zst => {
                    Box::new(zstd::Decoder::new(file).map_err(|e| e.to_string())?)
                }
                _ => unreachable!(),
            };
            let mut sink = io::sink();
            stream_copy(&mut reader, &mut sink, &mut buf, cancel)?;
            tested = 1;
        }
    }

    Ok(format!("Проверка пройдена: ошибок не обнаружено ({tested} элементов)"))
}

pub fn create_archive(
    sources: &[PathBuf],
    out_path: &Path,
    fmt: ArchiveFormat,
    level: u32,
    password: &str,
    cancel: &Arc<AtomicBool>,
    on_progress: impl Fn(ProgressUpdate),
) -> Result<(), String> {
    if sources.is_empty() {
        return Err("Не выбраны файлы или папки для упаковки".to_string());
    }
    let level = level.min(9);

    match fmt {
        ArchiveFormat::Zip => {
            let file = File::create(out_path).map_err(|e| e.to_string())?;
            let mut zip = ZipWriter::new(file);
            let method = if level == 0 {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            };
            let mut options = SimpleFileOptions::default().compression_method(method);
            if level > 0 {
                options = options.compression_level(Some(level as i64));
            }
            if !password.is_empty() {
                options = options.with_aes_encryption(zip::AesMode::Aes256, password);
            }

            let items = collect_files(sources);
            let total = items.len() as u64;
            let mut buf = vec![0u8; STREAM_BUF];

            for (idx, (full_path, rel_name)) in items.into_iter().enumerate() {
                check_cancel(cancel)?;
                on_progress(ProgressUpdate {
                    current_file: rel_name.clone(),
                    done: idx as u64,
                    total,
                });
                if full_path.is_dir() {
                    zip.add_directory(rel_name, options)
                        .map_err(|e| e.to_string())?;
                } else {
                    zip.start_file(rel_name, options)
                        .map_err(|e| e.to_string())?;
                    let mut f = File::open(&full_path).map_err(|e| e.to_string())?;
                    stream_copy(&mut f, &mut zip, &mut buf, cancel)?;
                }
            }
            zip.finish().map_err(|e| e.to_string())?;
            on_progress(ProgressUpdate {
                current_file: "Готово".to_string(),
                done: total,
                total,
            });
        }
        ArchiveFormat::SevenZ => {
            if sources.len() == 1 && sources[0].is_dir() && password.is_empty() {
                on_progress(ProgressUpdate {
                    current_file: sources[0].display().to_string(),
                    done: 0,
                    total: 1,
                });
                check_cancel(cancel)?;
                sevenz_rust::compress_to_path(&sources[0], out_path)
                    .map_err(|e| e.to_string())?;
            } else {
                let mut sz = sevenz_rust::SevenZWriter::create(out_path)
                    .map_err(|e| e.to_string())?;
                let items = collect_files(sources);
                let total = items.len() as u64;
                for (idx, (full_path, rel_name)) in items.into_iter().enumerate() {
                    check_cancel(cancel)?;
                    on_progress(ProgressUpdate {
                        current_file: rel_name.clone(),
                        done: idx as u64,
                        total,
                    });
                    if full_path.is_file() {
                        let entry = sevenz_rust::SevenZArchiveEntry::from_path(&full_path, rel_name);
                        let mut f = File::open(&full_path).map_err(|e| e.to_string())?;
                        sz.push_archive_entry(entry, Some(&mut f))
                            .map_err(|e| e.to_string())?;
                    }
                }
                sz.finish().map_err(|e| e.to_string())?;
            }
            on_progress(ProgressUpdate {
                current_file: "Готово".to_string(),
                done: 1,
                total: 1,
            });
        }
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarZst => {
            let file = File::create(out_path).map_err(|e| e.to_string())?;
            let writer: Box<dyn Write> = match fmt {
                ArchiveFormat::Tar => Box::new(file),
                ArchiveFormat::TarGz => {
                    Box::new(GzEncoder::new(file, flate2::Compression::new(level)))
                }
                ArchiveFormat::TarBz2 => {
                    Box::new(BzEncoder::new(file, bzip2::Compression::new(level.max(1))))
                }
                ArchiveFormat::TarXz => Box::new(XzEncoder::new(file, level)),
                ArchiveFormat::TarZst => {
                    let zstd_lvl = match level {
                        0 => 1,
                        1..=3 => level as i32,
                        4..=6 => (level * 2) as i32,
                        _ => (level * 2 + 1).min(21) as i32,
                    };
                    Box::new(
                        zstd::Encoder::new(file, zstd_lvl)
                            .map_err(|e| e.to_string())?
                            .auto_finish(),
                    )
                }
                _ => unreachable!(),
            };
            let mut builder = tar::Builder::new(writer);
            let items = collect_files(sources);
            let total = items.len() as u64;
            for (idx, (full_path, rel_name)) in items.into_iter().enumerate() {
                check_cancel(cancel)?;
                on_progress(ProgressUpdate {
                    current_file: rel_name.clone(),
                    done: idx as u64,
                    total,
                });
                if full_path.is_file() {
                    builder
                        .append_path_with_name(&full_path, &rel_name)
                        .map_err(|e| e.to_string())?;
                } else if full_path.is_dir() {
                    builder
                        .append_dir(&rel_name, &full_path)
                        .map_err(|e| e.to_string())?;
                }
            }
            builder.finish().map_err(|e| e.to_string())?;
            on_progress(ProgressUpdate {
                current_file: "Готово".to_string(),
                done: total,
                total,
            });
        }
        ArchiveFormat::Gz | ArchiveFormat::Bz2 | ArchiveFormat::Xz | ArchiveFormat::Zst => {
            if sources.len() != 1 || !sources[0].is_file() {
                return Err("Форматы .gz/.bz2/.xz/.zst поддерживают сжатие только одного файла (для папок выберите .tar.*)".to_string());
            }
            let src = &sources[0];
            let out_file = File::create(out_path).map_err(|e| e.to_string())?;
            let mut writer: Box<dyn Write> = match fmt {
                ArchiveFormat::Gz => {
                    Box::new(GzEncoder::new(out_file, flate2::Compression::new(level)))
                }
                ArchiveFormat::Bz2 => {
                    Box::new(BzEncoder::new(out_file, bzip2::Compression::new(level.max(1))))
                }
                ArchiveFormat::Xz => Box::new(XzEncoder::new(out_file, level)),
                ArchiveFormat::Zst => {
                    let zstd_lvl = match level {
                        0 => 1,
                        1..=3 => level as i32,
                        4..=6 => (level * 2) as i32,
                        _ => (level * 2 + 1).min(21) as i32,
                    };
                    Box::new(
                        zstd::Encoder::new(out_file, zstd_lvl)
                            .map_err(|e| e.to_string())?
                            .auto_finish(),
                    )
                }
                _ => unreachable!(),
            };
            let mut in_file = File::open(src).map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; STREAM_BUF];
            stream_copy(&mut in_file, &mut writer, &mut buf, cancel)?;
            writer.flush().map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

fn collect_files(sources: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for src in sources {
        let base = src.parent().unwrap_or_else(|| Path::new(""));
        if src.is_dir() {
            for entry in WalkDir::new(src).into_iter().filter_map(Result::ok) {
                let p = entry.path();
                if let Ok(rel) = p.strip_prefix(base) {
                    if !rel.as_os_str().is_empty() {
                        out.push((p.to_path_buf(), rel.to_string_lossy().replace('\\', "/")));
                    }
                }
            }
        } else if src.is_file() {
            let name = src
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".to_string());
            out.push((src.clone(), name));
        }
    }
    out
}

fn stream_copy(
    reader: &mut impl Read,
    writer: &mut impl Write,
    buf: &mut [u8],
    cancel: &Arc<AtomicBool>,
) -> Result<u64, String> {
    let mut total = 0u64;
    loop {
        if total % (1024 * 1024) == 0 {
            check_cancel(cancel)?;
        }
        let n = reader.read(buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        total += n as u64;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("packrs_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn roundtrip_all_multi_file_formats() {
        let base = temp_dir("formats");
        let src_dir = base.join("src");
        fs::create_dir_all(src_dir.join("sub")).unwrap();
        fs::write(src_dir.join("hello.txt"), b"Hello Packrs!").unwrap();
        fs::write(src_dir.join("sub/data.bin"), vec![42u8; 4096]).unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let cases = [
            (ArchiveFormat::SevenZ, ""),
            (ArchiveFormat::Zip, ""),
            (ArchiveFormat::Zip, "s3cr3t!"),
            (ArchiveFormat::Tar, ""),
            (ArchiveFormat::TarGz, ""),
            (ArchiveFormat::TarBz2, ""),
            (ArchiveFormat::TarXz, ""),
            (ArchiveFormat::TarZst, ""),
        ];

        for (idx, (fmt, pw)) in cases.iter().enumerate() {
            let arch = base.join(format!("test_{idx}.{}", fmt.ext()));
            create_archive(&[src_dir.clone()], &arch, *fmt, 5, pw, &cancel, |_| {})
                .unwrap_or_else(|e| panic!("create {fmt:?} pw={pw}: {e}"));

            let entries = list_archive(&arch, pw)
                .unwrap_or_else(|e| panic!("list {fmt:?} pw={pw}: {e}"));
            assert!(entries.len() >= 2, "expected entries for {fmt:?}, got {}", entries.len());

            test_archive(&arch, pw, &cancel, |_| {})
                .unwrap_or_else(|e| panic!("test {fmt:?} pw={pw}: {e}"));

            let out_dir = base.join(format!("out_{idx}"));
            extract_archive(&arch, &out_dir, pw, &cancel, |_| {})
                .unwrap_or_else(|e| panic!("extract {fmt:?} pw={pw}: {e}"));

            let extracted_txt = fs::read(out_dir.join("src/hello.txt"))
                .or_else(|_| fs::read(out_dir.join("hello.txt")))
                .unwrap_or_else(|e| panic!("missing hello.txt for {fmt:?}: {e}"));
            assert_eq!(extracted_txt, b"Hello Packrs!");
        }

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn roundtrip_single_file_formats() {
        let base = temp_dir("single");
        let src_file = base.join("sample.txt");
        let payload = b"Single file compression check 1234567890";
        fs::write(&src_file, payload).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));

        for fmt in [
            ArchiveFormat::Gz,
            ArchiveFormat::Bz2,
            ArchiveFormat::Xz,
            ArchiveFormat::Zst,
        ] {
            let arch = base.join(format!("sample.txt.{}", fmt.ext()));
            create_archive(&[src_file.clone()], &arch, fmt, 5, "", &cancel, |_| {})
                .unwrap_or_else(|e| panic!("create {fmt:?}: {e}"));
            test_archive(&arch, "", &cancel, |_| {})
                .unwrap_or_else(|e| panic!("test {fmt:?}: {e}"));
            let out_dir = base.join(format!("out_{}", fmt.ext()));
            extract_archive(&arch, &out_dir, "", &cancel, |_| {})
                .unwrap_or_else(|e| panic!("extract {fmt:?}: {e}"));
            assert_eq!(fs::read(out_dir.join("sample.txt")).unwrap(), payload);
        }

        let _ = fs::remove_dir_all(&base);
    }
}
