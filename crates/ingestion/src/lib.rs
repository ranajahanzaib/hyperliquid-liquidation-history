use futures_util::{StreamExt, TryStreamExt, stream};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use thiserror::Error;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Error)]
pub enum IngestionError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("no parquet files found under {0}")]
    Empty(PathBuf),
    #[error("invalid local ingestion input: {0}")]
    InvalidInput(String),
}

#[derive(Debug, Clone)]
pub struct DownloadEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// Emit one machine-readable ingestion event to standard error.
pub fn log_event(event: &str, fields: serde_json::Map<String, Value>) {
    let mut record = fields;
    record.insert("event".into(), Value::String(event.to_owned()));
    eprintln!("{}", Value::Object(record));
}

pub fn select_profile_filtered(
    manifest: &Value,
    profile: Profile,
    sample_date: &str,
    start: Option<&str>,
    end: Option<&str>,
    datasets: Option<&[String]>,
) -> Vec<DownloadEntry> {
    let mut files = select_profile(manifest, profile, sample_date, start, end);
    if let Some(selected) = datasets {
        files.retain(|entry| {
            entry
                .path
                .split('/')
                .next()
                .is_some_and(|name| selected.iter().any(|dataset| dataset == name))
        });
    }
    files
}

#[derive(Debug, Clone, Copy)]
pub enum Profile {
    Sample,
    Research,
    Full,
}

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("HTTP error for {path}: {source}")]
    Http {
        path: String,
        #[source]
        source: reqwest::Error,
    },
    #[error("checksum mismatch for {path}: expected {expected}, got {actual}")]
    Checksum {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("manifest contains no files for selected profile")]
    Empty,
    #[error("invalid ingestion manifest: {0}")]
    ManifestShape(String),
}

pub fn select_profile(
    manifest: &Value,
    profile: Profile,
    sample_date: &str,
    start: Option<&str>,
    end: Option<&str>,
) -> Vec<DownloadEntry> {
    let mut files = Vec::new();
    if let Some(datasets) = manifest["datasets"].as_object() {
        for (dataset, metadata) in datasets {
            if let Some(paths) = metadata["paths"].as_array() {
                for item in paths {
                    let path = item["path"].as_str().unwrap_or_default();
                    let selected = match profile {
                        Profile::Sample => {
                            path.ends_with(&format!("_{sample_date}.parquet"))
                                || (dataset == "liquidations"
                                    && sample_date.get(..7).is_some_and(|month| {
                                        path.ends_with(&format!("_{month}.parquet"))
                                    }))
                        }
                        Profile::Research => date_part(path).is_some_and(|date| {
                            let start = start.unwrap_or("0000-00-00");
                            let end = end.unwrap_or("9999-99-99");
                            if date.len() == 7 {
                                date >= &start[..7.min(start.len())]
                                    && date <= &end[..7.min(end.len())]
                            } else {
                                date >= start && date <= end
                            }
                        }),
                        Profile::Full => true,
                    };
                    let size = item["size"].as_u64().unwrap_or(0);
                    if selected && !item["lfs"]["oid"].as_str().unwrap_or_default().is_empty() {
                        files.push(DownloadEntry {
                            path: path.into(),
                            size,
                            sha256: item["lfs"]["oid"].as_str().unwrap().into(),
                        });
                    }
                }
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

fn date_part(path: &str) -> Option<&str> {
    path.rsplit('/')
        .next()?
        .strip_suffix(".parquet")?
        .rsplit_once('_')
        .map(|(_, date)| date)
}

pub async fn download_selected(
    manifest_path: &Path,
    root: &Path,
    entries: Vec<DownloadEntry>,
    concurrency: usize,
    profile: &str,
) -> Result<Vec<String>, DownloadError> {
    if entries.is_empty() {
        return Err(DownloadError::Empty);
    }
    let manifest: Value = serde_json::from_slice(&tokio::fs::read(manifest_path).await?)?;
    let revision = manifest["revision"].as_str().unwrap_or("main").to_owned();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|source| DownloadError::Http {
            path: "client".into(),
            source,
        })?;
    let concurrency = concurrency.clamp(1, 8);
    let manifest_entries = entries.clone();
    let results = stream::iter(entries)
        .map(|entry| {
            let client = client.clone();
            let root = root.to_path_buf();
            let revision = revision.clone();
            async move { download_one(&client, &root, &revision, entry).await }
        })
        .buffer_unordered(concurrency)
        .try_collect::<Vec<_>>()
        .await;
    let results = match results {
        Ok(results) => results,
        Err(error) => {
            log_event(
                "download_failed",
                serde_json::Map::from_iter([("error".into(), Value::String(error.to_string()))]),
            );
            return Err(error);
        }
    };
    update_download_manifest(manifest_path, root, &manifest_entries, &results, profile)?;
    Ok(results)
}

fn update_download_manifest(
    source_manifest_path: &Path,
    root: &Path,
    entries: &[DownloadEntry],
    results: &[String],
    profile: &str,
) -> Result<(), DownloadError> {
    let source: Value = serde_json::from_slice(&fs::read(source_manifest_path)?)?;
    let revision = source["revision"].as_str().unwrap_or("unknown");
    let path = source_manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("ingestion-manifest.json");
    let mut manifest = if path.exists() {
        serde_json::from_slice::<Value>(&fs::read(&path)?)?
    } else {
        serde_json::json!({"source_repository":"Hydromancer/hyperliquid-reservoir","files":[],"failures":[]})
    };
    let previous_revision = manifest["source_revision"].as_str().map(str::to_owned);
    let object = manifest
        .as_object_mut()
        .ok_or_else(|| DownloadError::ManifestShape("root must be an object".into()))?;
    object.insert("source_revision".into(), Value::String(revision.to_owned()));
    object.insert("profile".into(), Value::String(profile.to_owned()));
    let files = object
        .entry("files")
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| DownloadError::ManifestShape("files must be an array".into()))?;
    if previous_revision
        .as_deref()
        .is_some_and(|previous| previous != revision)
    {
        if let Some(previous) = previous_revision {
            for item in files.iter_mut() {
                if let Some(item) = item.as_object_mut()
                    && !item.contains_key("source_revision")
                {
                    item.insert("source_revision".into(), Value::String(previous.clone()));
                }
            }
        }
    }
    for entry in entries {
        let status = if results
            .iter()
            .any(|result| result == &format!("cached {}", entry.path))
        {
            "cached"
        } else {
            "downloaded"
        };
        let relative_path = root.join(&entry.path).display().to_string();
        let value = serde_json::json!({
            "path": relative_path,
            "source_path": entry.path,
            "size": entry.size,
            "oid": entry.sha256,
            "payload_checksum": entry.sha256,
            "source_revision": revision,
            "profile": profile,
            "status": status
        });
        if let Some(previous) = files
            .iter_mut()
            .find(|item| item["source_path"] == entry.path)
        {
            *previous = value;
        } else {
            files.push(value);
        }
    }
    write_json_atomic(&path, &manifest)?;
    log_event(
        "ingestion_manifest_updated",
        serde_json::Map::from_iter([
            ("path".into(), Value::String(path.display().to_string())),
            ("source_revision".into(), Value::String(revision.to_owned())),
            ("profile".into(), Value::String(profile.to_owned())),
            ("files_processed".into(), Value::from(entries.len())),
        ]),
    );
    Ok(())
}

async fn download_one(
    client: &reqwest::Client,
    root: &Path,
    revision: &str,
    entry: DownloadEntry,
) -> Result<String, DownloadError> {
    let target = root.join(&entry.path);
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    if tokio::fs::try_exists(&target).await? {
        let bytes = tokio::fs::read(&target).await?;
        if hex::encode(Sha256::digest(&bytes)) == entry.sha256 {
            log_event(
                "download_cached",
                serde_json::Map::from_iter([
                    ("path".into(), Value::String(entry.path.clone())),
                    ("bytes".into(), Value::from(bytes.len())),
                    ("sha256".into(), Value::String(entry.sha256.clone())),
                ]),
            );
            return Ok(format!("cached {}", entry.path));
        }
    }
    let url = format!(
        "https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir/resolve/{revision}/{}?download=true",
        entry.path
    );
    let mut last_error = None;
    let partial = target.with_extension("parquet.partial");
    for attempt in 0..5 {
        match client.get(&url).send().await {
            Ok(response) => match response.error_for_status() {
                Ok(response) => {
                    let total = response.content_length().unwrap_or(entry.size);
                    let mut body = response.bytes_stream();
                    let mut file = tokio::fs::File::create(&partial).await?;
                    let mut hasher = Sha256::new();
                    let mut received = 0u64;
                    let mut last_report = 0u64;
                    let progress_step = (total / 100).max(16 * 1024 * 1024);
                    let mut failed = None;
                    while let Some(chunk) = body.next().await {
                        match chunk {
                            Ok(chunk) => {
                                file.write_all(&chunk).await?;
                                hasher.update(&chunk);
                                received += chunk.len() as u64;
                                if received.saturating_sub(last_report) >= progress_step {
                                    last_report = received;
                                    log_event(
                                        "download_progress",
                                        serde_json::Map::from_iter([
                                            ("path".into(), Value::String(entry.path.clone())),
                                            ("bytes_received".into(), Value::from(received)),
                                            ("bytes_total".into(), Value::from(total)),
                                        ]),
                                    );
                                }
                            }
                            Err(error) => {
                                failed = Some(error);
                                break;
                            }
                        }
                    }
                    if let Some(error) = failed {
                        let _ = tokio::fs::remove_file(&partial).await;
                        last_error = Some(error);
                    } else {
                        file.flush().await?;
                        drop(file);
                        if received != entry.size {
                            let _ = tokio::fs::remove_file(&partial).await;
                            return Err(DownloadError::Checksum {
                                path: entry.path,
                                expected: format!("{} bytes", entry.size),
                                actual: format!("{received} bytes"),
                            });
                        }
                        let actual = hex::encode(hasher.finalize());
                        if actual != entry.sha256 {
                            let _ = tokio::fs::remove_file(&partial).await;
                            return Err(DownloadError::Checksum {
                                path: entry.path,
                                expected: entry.sha256,
                                actual,
                            });
                        }
                        tokio::fs::rename(&partial, &target).await?;
                        let result = format!(
                            "downloaded {} ({:.1} MiB)",
                            entry.path,
                            received as f64 / 1_048_576.0
                        );
                        log_event(
                            "download_complete",
                            serde_json::Map::from_iter([
                                ("path".into(), Value::String(entry.path)),
                                ("bytes".into(), Value::from(received)),
                                ("sha256".into(), Value::String(actual)),
                            ]),
                        );
                        return Ok(result);
                    }
                }
                Err(error) => last_error = Some(error),
            },
            Err(error) => last_error = Some(error),
        };
        if attempt < 4 {
            log_event(
                "download_retry",
                serde_json::Map::from_iter([
                    ("path".into(), Value::String(entry.path.clone())),
                    ("attempt".into(), Value::from(attempt + 1)),
                    ("delay_seconds".into(), Value::from(1u64 << attempt)),
                ]),
            );
            tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
        }
    }
    Err(DownloadError::Http {
        path: entry.path,
        source: last_error.expect("retry loop captures a network error"),
    })
}

pub fn sha256_file(path: &Path) -> Result<String, std::io::Error> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 131072];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LocalFile {
    pub path: String,
    pub bytes: u64,
}

/// Produce a stable local inventory used by Rust processing and the API.
pub fn inventory(root: &Path) -> Result<Vec<LocalFile>, IngestionError> {
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    if files.is_empty() {
        return Err(IngestionError::Empty(root.to_path_buf()));
    }
    Ok(files)
}

/// Import local source Parquet files, validating their dataset schema and recording
/// checksums and quarantine outcomes in the shared ingestion manifest.
pub fn ingest_local_files(
    inputs: &[PathBuf],
    root: &Path,
    manifest_path: &Path,
    quarantine_root: &Path,
    datasets: Option<&[String]>,
    start: Option<&str>,
    end: Option<&str>,
) -> Result<Vec<Value>, IngestionError> {
    let mut files = Vec::new();
    for input in inputs {
        if input.is_dir() {
            walk_paths(input, &mut files)?;
        } else if input.extension().is_some_and(|ext| ext == "parquet") {
            files.push(input.clone());
        } else {
            return Err(IngestionError::InvalidInput(format!(
                "{} is not a Parquet file or directory",
                input.display()
            )));
        }
    }
    files.sort();
    files.dedup();
    if files.is_empty() {
        return Err(IngestionError::Empty(PathBuf::from("local inputs")));
    }

    let mut manifest: Value = if manifest_path.exists() {
        serde_json::from_slice(&fs::read(manifest_path)?)?
    } else {
        serde_json::json!({"source_repository": null, "source_revision": null, "profile": "local", "files": [], "failures": []})
    };
    let source_revision = manifest["source_revision"]
        .as_str()
        .unwrap_or("local")
        .to_owned();
    let entries = manifest
        .as_object_mut()
        .ok_or_else(|| IngestionError::InvalidInput("manifest root must be an object".into()))?
        .entry("files")
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| IngestionError::InvalidInput("manifest files must be an array".into()))?;

    let mut outcomes = Vec::new();
    for source in files {
        let dataset = dataset_for_path(&source).ok_or_else(|| {
            IngestionError::InvalidInput(format!(
                "cannot infer dataset from {}; expected liquidations, candles_1m, or orderbooks_perps",
                source.display()
            ))
        })?;
        if let Some(selected) = datasets {
            if !selected.iter().any(|name| name == dataset) {
                continue;
            }
        }
        let partition_date = date_part(source.file_name().and_then(|v| v.to_str()).unwrap_or(""));
        if (start.is_some() || end.is_some()) && partition_date.is_none() {
            return Err(IngestionError::InvalidInput(format!(
                "cannot apply date selection to non-partitioned filename {}",
                source.display()
            )));
        }
        if let Some(date) = partition_date {
            if !partition_overlaps(date, start, end) {
                continue;
            }
        }
        let bytes = fs::metadata(&source)?.len();
        let checksum = sha256_file(&source)?;
        if manifest_has_content(entries, dataset, &checksum, root, quarantine_root) {
            let outcome = serde_json::json!({"path": source.display().to_string(), "dataset": dataset, "source_revision": source_revision, "profile": "local", "bytes": bytes, "payload_checksum": checksum, "status": "duplicate_skipped"});
            let skip_recorded = entries.iter().any(|entry| {
                same_dataset_entry(entry, dataset)
                    && entry["payload_checksum"].as_str() == Some(&checksum)
                    && entry["status"] == "duplicate_skipped"
            });
            log_event(
                "local_duplicate_skipped",
                serde_json::Map::from_iter([
                    ("path".into(), Value::String(source.display().to_string())),
                    ("dataset".into(), Value::String(dataset.to_owned())),
                    ("sha256".into(), Value::String(checksum)),
                ]),
            );
            if !skip_recorded {
                entries.push(outcome.clone());
            }
            outcomes.push(outcome);
            continue;
        }

        let missing = liquidation_processing::validate_source_schema(&source, dataset);
        let reason = match missing {
            Ok(missing) if missing.is_empty() => {
                match liquidation_processing::invalid_source_record_count(&source, dataset) {
                    Ok(0) => None,
                    Ok(count) => Some(format!(
                        "{count} records failed required-value or OHLC validation; complete source file quarantined"
                    )),
                    Err(error) => Some(format!("Parquet records could not be validated: {error}")),
                }
            }
            Ok(missing) => Some(format!("missing required columns: {}", missing.join(", "))),
            Err(error) => Some(format!("Parquet schema could not be read: {error}")),
        };
        let file_name = source.file_name().ok_or_else(|| {
            IngestionError::InvalidInput(format!("{} has no file name", source.display()))
        })?;
        let (destination, status) = if let Some(reason) = reason {
            let quarantine = quarantine_root.join(dataset).join(format!(
                "{}-{}",
                &checksum[..12],
                file_name.to_string_lossy()
            ));
            if let Some(parent) = quarantine.parent() {
                fs::create_dir_all(parent)?;
            }
            copy_atomic(&source, &quarantine)?;
            let details = serde_json::json!({"source_path": source.display().to_string(), "dataset": dataset, "payload_checksum": checksum, "reason": reason});
            write_json_atomic(&quarantine.with_extension("quarantine.json"), &details)?;
            (quarantine, "quarantined")
        } else {
            let destination = root.join(dataset).join(file_name);
            if destination.exists() && sha256_file(&destination)? == checksum {
                (destination, "cached")
            } else if destination.exists() {
                let quarantine = quarantine_root.join(dataset).join(format!(
                    "{}-{}",
                    &checksum[..12],
                    file_name.to_string_lossy()
                ));
                if let Some(parent) = quarantine.parent() {
                    fs::create_dir_all(parent)?;
                }
                copy_atomic(&source, &quarantine)?;
                let details = serde_json::json!({"source_path": source.display().to_string(), "dataset": dataset, "payload_checksum": checksum, "reason": "destination filename already exists with different content"});
                write_json_atomic(&quarantine.with_extension("quarantine.json"), &details)?;
                (quarantine, "quarantined")
            } else {
                copy_atomic(&source, &destination)?;
                (destination, "imported")
            }
        };
        let outcome = serde_json::json!({
            "path": destination.display().to_string(),
            "source_path": source.display().to_string(),
            "dataset": dataset,
            "source_revision": source_revision,
            "profile": "local",
            "size": bytes,
            "payload_checksum": checksum,
            "status": status,
        });
        log_event(
            if status == "quarantined" {
                "local_file_quarantined"
            } else {
                "local_file_ingested"
            },
            serde_json::Map::from_iter([
                (
                    "path".into(),
                    Value::String(destination.display().to_string()),
                ),
                (
                    "source_path".into(),
                    Value::String(source.display().to_string()),
                ),
                ("dataset".into(), Value::String(dataset.to_owned())),
                ("bytes".into(), Value::from(bytes)),
                ("sha256".into(), Value::String(checksum.clone())),
                ("status".into(), Value::String(status.to_owned())),
            ]),
        );
        entries.push(outcome.clone());
        outcomes.push(outcome);
    }

    write_json_atomic(manifest_path, &manifest)?;
    Ok(outcomes)
}

fn walk_paths(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), IngestionError> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        if path.is_dir() {
            walk_paths(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "parquet") {
            out.push(path);
        }
    }
    Ok(())
}

fn dataset_for_path(path: &Path) -> Option<&'static str> {
    let parent = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|v| v.to_str());
    let name = path.file_name()?.to_str()?;
    ["liquidations", "candles_1m", "orderbooks_perps"]
        .into_iter()
        .find(|dataset| parent == Some(*dataset) || name.starts_with(&format!("{dataset}_")))
}

fn same_dataset_entry(entry: &Value, dataset: &str) -> bool {
    entry["dataset"].as_str() == Some(dataset)
        || entry["source_path"]
            .as_str()
            .is_some_and(|path| path.starts_with(&format!("{dataset}/")))
}

fn manifest_has_content(
    entries: &[Value],
    dataset: &str,
    checksum: &str,
    root: &Path,
    quarantine_root: &Path,
) -> bool {
    entries.iter().any(|entry| {
        if !same_dataset_entry(entry, dataset)
            || entry["payload_checksum"].as_str() != Some(checksum)
            || !matches!(
                entry["status"].as_str(),
                Some("downloaded" | "cached" | "imported" | "quarantined")
            )
        {
            return false;
        }
        let Some(path) = entry["path"].as_str().map(Path::new) else {
            return false;
        };
        (path.starts_with(root) || path.starts_with(quarantine_root))
            && path.is_file()
            && sha256_file(path).is_ok_and(|actual| actual == checksum)
    })
}

fn partition_overlaps(partition: &str, start: Option<&str>, end: Option<&str>) -> bool {
    match partition.len() {
        7 => {
            let start_month = start
                .unwrap_or("0000-00")
                .get(..7)
                .unwrap_or(start.unwrap_or("0000-00"));
            let end_month = end
                .unwrap_or("9999-99")
                .get(..7)
                .unwrap_or(end.unwrap_or("9999-99"));
            partition >= start_month && partition <= end_month
        }
        10 => {
            partition >= start.unwrap_or("0000-00-00") && partition <= end.unwrap_or("9999-99-99")
        }
        _ => true,
    }
}

fn copy_atomic(source: &Path, destination: &Path) -> Result<(), std::io::Error> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = destination.with_extension("parquet.partial");
    fs::copy(source, &partial)?;
    fs::rename(partial, destination)
}

fn write_json_atomic(path: &Path, value: &Value) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("json.partial");
    let mut file = fs::File::create(&partial)?;
    serde_json::to_writer_pretty(&mut file, value).map_err(std::io::Error::other)?;
    file.write_all(b"\n")?;
    file.flush()?;
    fs::rename(partial, path)
}
fn walk(root: &Path, dir: &Path, out: &mut Vec<LocalFile>) -> Result<(), IngestionError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk(root, &path, out)?
        } else if path.extension().is_some_and(|e| e == "parquet") {
            out.push(LocalFile {
                path: path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .display()
                    .to_string(),
                bytes: entry.metadata()?.len(),
            })
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignores_non_parquet_files() {
        let p = std::env::temp_dir().join(format!("liq-ingest-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("a.parquet"), b"x").unwrap();
        fs::write(p.join("b.txt"), b"x").unwrap();
        let v = inventory(&p).unwrap();
        assert_eq!(v.len(), 1);
        let _ = fs::remove_dir_all(p);
    }

    #[test]
    fn sample_profile_selects_one_matching_file_per_subset() {
        let m: Value = serde_json::json!({"datasets":{
            "liquidations":{"paths":[{"path":"liquidations/liquidations_2026-10.parquet","size":1,"lfs":{"oid":"a"}}]},
            "candles_1m":{"paths":[{"path":"candles_1m/candles_1m_2026-10-08.parquet","size":2,"lfs":{"oid":"b"}}]},
            "orderbooks_perps":{"paths":[{"path":"orderbooks_perps/orderbooks_perps_2026-10-08.parquet","size":3,"lfs":{"oid":"c"}}]}
        }});
        let entries = select_profile(&m, Profile::Sample, "2026-10-08", None, None);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries.iter().map(|f| f.size).sum::<u64>(), 6);
    }

    #[test]
    fn research_profile_includes_monthly_and_daily_partitions_in_range() {
        let m: Value = serde_json::json!({"datasets":{"liquidations":{"paths":[
            {"path":"liquidations/liquidations_2026-09.parquet","size":1,"lfs":{"oid":"a"}},
            {"path":"liquidations/liquidations_2026-10.parquet","size":2,"lfs":{"oid":"b"}}]},
            "candles_1m":{"paths":[
            {"path":"candles_1m/candles_1m_2026-10-01.parquet","size":3,"lfs":{"oid":"c"}},
            {"path":"candles_1m/candles_1m_2026-11-01.parquet","size":4,"lfs":{"oid":"d"}}]}}});
        let entries = select_profile(
            &m,
            Profile::Research,
            "2026-10-08",
            Some("2026-10-01"),
            Some("2026-10-31"),
        );
        assert_eq!(entries.len(), 2);
    }
}
