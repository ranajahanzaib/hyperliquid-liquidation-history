use futures_util::{StreamExt, TryStreamExt, stream};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IngestionError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("no parquet files found under {0}")]
    Empty(PathBuf),
}

#[derive(Debug, Clone)]
pub struct DownloadEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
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
    stream::iter(entries)
        .map(|entry| {
            let client = client.clone();
            let root = root.to_path_buf();
            let revision = revision.clone();
            async move { download_one(&client, &root, &revision, entry).await }
        })
        .buffer_unordered(concurrency)
        .try_collect()
        .await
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
            return Ok(format!("cached {}", entry.path));
        }
    }
    let url = format!(
        "https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir/resolve/{revision}/{}?download=true",
        entry.path
    );
    let mut last_error = None;
    for attempt in 0..5 {
        match client.get(&url).send().await {
            Ok(response) => match response.error_for_status() {
                Ok(response) => match response.bytes().await {
                    Ok(bytes) => {
                        if bytes.len() as u64 != entry.size {
                            return Err(DownloadError::Checksum {
                                path: entry.path,
                                expected: format!("{} bytes", entry.size),
                                actual: format!("{} bytes", bytes.len()),
                            });
                        }
                        let actual = hex::encode(Sha256::digest(&bytes));
                        if actual != entry.sha256 {
                            return Err(DownloadError::Checksum {
                                path: entry.path,
                                expected: entry.sha256,
                                actual,
                            });
                        }
                        let partial = target.with_extension("parquet.partial");
                        tokio::fs::write(&partial, &bytes).await?;
                        tokio::fs::rename(&partial, &target).await?;
                        let result = format!(
                            "downloaded {} ({:.1} MiB)",
                            entry.path,
                            bytes.len() as f64 / 1_048_576.0
                        );
                        println!("{result}");
                        return Ok(result);
                    }
                    Err(e) => last_error = Some(e),
                },
                Err(e) => last_error = Some(e),
            },
            Err(e) => last_error = Some(e),
        };
        if attempt < 4 {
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
