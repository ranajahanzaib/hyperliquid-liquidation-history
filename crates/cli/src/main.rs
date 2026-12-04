use std::{
    env,
    io::{self, Write},
    path::{Path, PathBuf},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "help".into());
    match command.as_str() {
        "inventory" => {
            let root = args.next().unwrap_or_else(|| "data/raw".into());
            let files = liquidation_ingestion::inventory(Path::new(&root))?;
            let bytes: u64 = files.iter().map(|f| f.bytes).sum();
            println!(
                "{} parquet files · {:.2} GiB",
                files.len(),
                bytes as f64 / 1_073_741_824.0
            );
            println!("{}", serde_json::to_string_pretty(&files)?);
        }
        "inspect" => {
            let path = args
                .next()
                .ok_or("usage: reservoir inspect <parquet-path> <comma-separated-columns>")?;
            let columns = args.next().ok_or("provide projected columns")?;
            let names: Vec<&str> = columns.split(',').collect();
            let frame = liquidation_processing::inspect_parquet(Path::new(&path), &names)?;
            println!("{}", frame);
        }
        "download" => {
            let args = args.collect::<Vec<_>>();
            let get = |key: &str, default: &str| {
                args.iter()
                    .position(|a| a == key)
                    .and_then(|i| args.get(i + 1))
                    .cloned()
                    .unwrap_or_else(|| default.to_owned())
            };
            let manifest = PathBuf::from(get("--manifest", "data/manifests/source-inventory.json"));
            let root = PathBuf::from(get("--output", "data/raw"));
            let profile_name = get("--profile", "sample");
            let profile = match profile_name.as_str() {
                "sample" => liquidation_ingestion::Profile::Sample,
                "research" => liquidation_ingestion::Profile::Research,
                "full" => liquidation_ingestion::Profile::Full,
                other => return Err(format!("unknown profile: {other}").into()),
            };
            let date = get("--date", "2026-10-08");
            let start = if args.iter().any(|a| a == "--start") {
                Some(get("--start", &date))
            } else {
                None
            };
            let end = if args.iter().any(|a| a == "--end") {
                Some(get("--end", &date))
            } else {
                None
            };
            if matches!(profile, liquidation_ingestion::Profile::Research)
                && (start.is_none() || end.is_none())
            {
                return Err(
                    "research profile requires both --start YYYY-MM-DD and --end YYYY-MM-DD".into(),
                );
            }
            if start.as_ref().zip(end.as_ref()).is_some_and(|(a, b)| a > b) {
                return Err("--start must be on or before --end".into());
            }
            let concurrency = get("--concurrency", "2").parse::<usize>()?.clamp(1, 8);
            let manifest_json: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&manifest)?)?;
            let entries = liquidation_ingestion::select_profile(
                &manifest_json,
                profile,
                &date,
                start.as_deref(),
                end.as_deref(),
            );
            if entries.is_empty() {
                return Err(
                    "profile selected no files; refresh data-discover or check the date range"
                        .into(),
                );
            }
            let bytes: u64 = entries.iter().map(|e| e.size).sum();
            println!(
                "Profile: {} · files: {} · download: {:.2} GiB · expected disk: {:.2} GiB",
                profile_name,
                entries.len(),
                bytes as f64 / 1_073_741_824.0,
                bytes as f64 / 1_073_741_824.0
            );
            if bytes > 1_073_741_824 && !args.iter().any(|a| a == "--yes") {
                print!("Continue? Type yes: ");
                io::stdout().flush()?;
                let mut answer = String::new();
                io::stdin().read_line(&mut answer)?;
                if answer.trim() != "yes" {
                    println!("Cancelled before downloading.");
                    return Ok(());
                }
            }
            println!(
                "Pinned source revision: {}",
                manifest_json["revision"].as_str().unwrap_or("unknown")
            );
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            let results = runtime.block_on(liquidation_ingestion::download_selected(
                &manifest,
                &root,
                entries,
                concurrency,
            ))?;
            for result in results {
                println!("{result}")
            }
        }
        _ => {
            println!(
                "Reservoir data toolkit\n\nCommands:\n  inventory [data/raw]\n  inspect <parquet-path> <column,column>\n  download --profile sample|research|full [--date YYYY-MM-DD] [--start DATE --end DATE] [--concurrency N]"
            );
        }
    }
    Ok(())
}
