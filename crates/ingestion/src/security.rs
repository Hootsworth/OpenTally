use crate::model::FileFormat;
use common::{AppError, Result};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Validates path safety, verifies regular file + extension + magic bytes, and computes SHA-256.
pub fn validate_and_identify_file(
    path: impl AsRef<Path>,
) -> Result<(PathBuf, FileFormat, String, u64)> {
    let raw = path.as_ref();
    let raw_str = raw.to_string_lossy();
    if raw_str.contains('\0') {
        return Err(AppError::security(
            "ERR_PATH_NULL_BYTE",
            "File path contains null bytes",
        ));
    }
    if raw.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(AppError::security(
            "ERR_PATH_TRAVERSAL",
            "Relative parent directory traversal ('..') is not allowed in source file paths",
        ));
    }

    let canonical = std::fs::canonicalize(raw).map_err(|e| {
        AppError::not_found(
            "ERR_FILE_NOT_FOUND",
            format!("Cannot resolve source file path: {e}"),
        )
    })?;

    let meta = std::fs::metadata(&canonical).map_err(|e| {
        AppError::ingestion(
            "ERR_FILE_METADATA",
            format!("Cannot read file metadata: {e}"),
        )
    })?;
    if !meta.is_file() {
        return Err(AppError::security(
            "ERR_NOT_A_REGULAR_FILE",
            "Source path must point to a regular file",
        ));
    }

    let ext = canonical
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let mut file = File::open(&canonical).map_err(|e| {
        AppError::ingestion("ERR_FILE_OPEN", format!("Failed to open source file: {e}"))
    })?;

    let mut header = [0u8; 16];
    let n = file.read(&mut header).map_err(|e| {
        AppError::ingestion(
            "ERR_FILE_READ_HDR",
            format!("Failed to read file header: {e}"),
        )
    })?;
    let sig = &header[..n];

    let format = match ext.as_str() {
        "xlsx" | "xlsm" => {
            if !sig.starts_with(b"PK\x03\x04") {
                return Err(AppError::security(
                    "ERR_MAGIC_MISMATCH_XLSX",
                    "File has .xlsx extension but lacks ZIP/OOXML magic signature",
                ));
            }
            FileFormat::Xlsx
        }
        "ods" => {
            if !sig.starts_with(b"PK\x03\x04") {
                return Err(AppError::security(
                    "ERR_MAGIC_MISMATCH_ODS",
                    "File has .ods extension but lacks ZIP/ODF magic signature",
                ));
            }
            FileFormat::Ods
        }
        "xls" => {
            const OLE2: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
            if !sig.starts_with(&OLE2) {
                return Err(AppError::security(
                    "ERR_MAGIC_MISMATCH_XLS",
                    "File has .xls extension but lacks OLE2 compound document signature",
                ));
            }
            FileFormat::Xls
        }
        "csv" | "tsv" | "txt" => {
            if sig.contains(&0x00) {
                return Err(AppError::security(
                    "ERR_BINARY_CSV",
                    "CSV file appears to contain binary NUL bytes",
                ));
            }
            FileFormat::Csv
        }
        other => {
            return Err(AppError::validation(
                "ERR_UNSUPPORTED_EXTENSION",
                format!("Unsupported file extension '.{other}'. Supported: xlsx, xls, csv, ods"),
            ));
        }
    };

    // Recompute full SHA-256 streaming
    let mut hasher = Sha256::new();
    hasher.update(sig);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read_n = file.read(&mut buf).map_err(|e| {
            AppError::ingestion(
                "ERR_FILE_HASH",
                format!("Failed reading file for SHA-256: {e}"),
            )
        })?;
        if read_n == 0 {
            break;
        }
        hasher.update(&buf[..read_n]);
    }
    let sha256 = hex::encode(hasher.finalize());

    Ok((canonical, format, sha256, meta.len()))
}
