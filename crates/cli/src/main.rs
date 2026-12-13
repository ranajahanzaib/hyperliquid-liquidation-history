use std::{
    env,
    io::{self, Write},
    path::{Path, PathBuf},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "help".into());
    match command.as_str() {
        "normalize" => {
            let args = args.collect::<Vec<_>>();
            let get = |key: &str| {
                args.iter()
                    .position(|arg| arg == key)
                    .and_then(|index| args.get(index + 1))
                    .cloned()
            };
            let value_flags = ["--dataset", "--revision", "--output"];
            let mut inputs = Vec::new();
            let mut cursor = 0;
            while cursor < args.len() {
                if value_flags.contains(&args[cursor].as_str()) {
                    if cursor + 1 >= args.len() || args[cursor + 1].starts_with("--") {
                        return Err(format!("{} requires a value", args[cursor]).into());
                    }
                    cursor += 2;
                } else if args[cursor].starts_with("--") {
                    return Err(format!("unknown normalize option: {}", args[cursor]).into());
                } else {
                    inputs.push(PathBuf::from(&args[cursor]));
                    cursor += 1;
                }
            }
            if inputs.len() != 1 {
                return Err("usage: reservoir normalize <file-or-directory> --dataset liquidations|candles_1m|orderbooks_perps --revision SOURCE_SHA [--output data/processed]".into());
            }
            let dataset = get("--dataset").ok_or("normalize requires --dataset")?;
            if !["liquidations", "candles_1m", "orderbooks_perps"].contains(&dataset.as_str()) {
                return Err(format!("unknown source dataset: {dataset}").into());
            }
            let revision = get("--revision").ok_or("normalize requires --revision")?;
            let output = PathBuf::from(get("--output").unwrap_or_else(|| "data/processed".into()));
            let files = input_parquet_files(&inputs[0])?;
            if files.is_empty() {
                return Err(format!(
                    "no Parquet source files found under {}",
                    inputs[0].display()
                )
                .into());
            }
            let input_count = files.len();
            let mut outputs = 0usize;
            for file in files {
                let written = liquidation_processing::normalize_source_file(
                    &file, &dataset, &output, &revision,
                )?;
                outputs += written.len();
                println!("{} -> {} canonical file(s)", file.display(), written.len());
            }
            println!(
                "Processed {input_count} source file(s) into {outputs} canonical Parquet file(s)."
            );
        }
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
        "ingest" => {
            let args = args.collect::<Vec<_>>();
            let get = |key: &str, default: &str| {
                args.iter()
                    .position(|arg| arg == key)
                    .and_then(|index| args.get(index + 1))
                    .cloned()
                    .unwrap_or_else(|| default.to_owned())
            };
            let value_flags = [
                "--output",
                "--manifest",
                "--quarantine",
                "--dataset",
                "--datasets",
                "--start",
                "--end",
                "--market",
                "--venue",
            ];
            let mut input_paths = Vec::new();
            let mut cursor = 0;
            while cursor < args.len() {
                if value_flags.contains(&args[cursor].as_str()) {
                    if cursor + 1 >= args.len() || args[cursor + 1].starts_with("--") {
                        return Err(format!("{} requires a value", args[cursor]).into());
                    }
                    cursor += 2;
                } else if args[cursor].starts_with("--") {
                    return Err(format!("unknown ingest option: {}", args[cursor]).into());
                } else {
                    input_paths.push(PathBuf::from(&args[cursor]));
                    cursor += 1;
                }
            }
            if input_paths.is_empty() {
                return Err("usage: reservoir ingest <file-or-directory> [more inputs] [--output DIR] [--dataset NAME,...] [--start DATE --end DATE]".into());
            }
            for (flag, label) in [("--market", "market"), ("--venue", "venue")] {
                if args.iter().any(|arg| arg == flag) {
                    return Err(format!(
                        "{label} is not a source partition key; apply that row filter during processing after importing the date partition"
                    ).into());
                }
            }
            let output = PathBuf::from(get("--output", "data/raw"));
            let manifest =
                PathBuf::from(get("--manifest", "data/manifests/ingestion-manifest.json"));
            let quarantine = PathBuf::from(get("--quarantine", "data/quarantine"));
            let datasets = parse_datasets(&get("--datasets", &get("--dataset", "")))?;
            let start = if args.iter().any(|arg| arg == "--start") {
                Some(get("--start", ""))
            } else {
                None
            };
            let end = if args.iter().any(|arg| arg == "--end") {
                Some(get("--end", ""))
            } else {
                None
            };
            validate_date_range(start.as_deref(), end.as_deref())?;
            let outcomes = liquidation_ingestion::ingest_local_files(
                &input_paths,
                &output,
                &manifest,
                &quarantine,
                (!datasets.is_empty()).then_some(datasets.as_slice()),
                start.as_deref(),
                end.as_deref(),
            )?;
            println!(
                "{} local file(s) processed; manifest: {}",
                outcomes.len(),
                manifest.display()
            );
        }
        "inspect" => {
            let path = args
                .next()
                .ok_or("usage: reservoir inspect <parquet-path> <comma-separated-columns>")?;
            let columns = args.next().ok_or("provide projected columns")?;
            let names: Vec<&str> = columns.split(',').collect();
            let options = args.collect::<Vec<_>>();
            let get = |key: &str| {
                options
                    .iter()
                    .position(|arg| arg == key)
                    .and_then(|index| options.get(index + 1))
                    .map(String::as_str)
            };
            let frame = liquidation_processing::inspect_parquet_filtered(
                Path::new(&path),
                &names,
                get("--market"),
                get("--venue"),
            )?;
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
            validate_date_range(start.as_deref(), end.as_deref())?;
            if !valid_date(&date) {
                return Err(format!("invalid date {date}; expected YYYY-MM-DD").into());
            }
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
            for (flag, label) in [("--market", "market"), ("--venue", "venue")] {
                if args.iter().any(|arg| arg == flag) {
                    return Err(format!(
                        "{label} is not a source partition key; apply that row filter during processing after downloading the date partition"
                    ).into());
                }
            }
            let datasets = parse_datasets(&get("--datasets", &get("--dataset", "")))?;
            let manifest_json: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&manifest)?)?;
            let entries = liquidation_ingestion::select_profile_filtered(
                &manifest_json,
                profile,
                &date,
                start.as_deref(),
                end.as_deref(),
                (!datasets.is_empty()).then_some(datasets.as_slice()),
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
            liquidation_ingestion::log_event(
                "download_plan",
                serde_json::Map::from_iter([
                    (
                        "profile".into(),
                        serde_json::Value::String(profile_name.clone()),
                    ),
                    ("files".into(), serde_json::Value::from(entries.len())),
                    ("bytes".into(), serde_json::Value::from(bytes)),
                    ("concurrency".into(), serde_json::Value::from(concurrency)),
                ]),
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
                &profile_name,
            ))?;
            for result in results {
                println!("{result}")
            }
        }
        _ => {
            println!(
                "Reservoir data toolkit\n\nCommands:\n  inventory [data/raw]\n  inspect <parquet-path> <column,column> [--market COIN] [--venue DEX]\n  ingest <file-or-directory> [more inputs] [--output DIR] [--dataset NAME,...] [--start DATE --end DATE]\n  normalize <file-or-directory> --dataset liquidations|candles_1m|orderbooks_perps --revision SOURCE_SHA [--output data/processed]\n  download --profile sample|research|full [--date YYYY-MM-DD] [--start DATE --end DATE] [--datasets NAME,...] [--concurrency N]"
            );
        }
    }
    Ok(())
}

fn input_parquet_files(path: &Path) -> io::Result<Vec<PathBuf>> {
    if path.is_file() {
        return Ok(path
            .extension()
            .is_some_and(|extension| extension == "parquet")
            .then(|| vec![path.to_owned()])
            .unwrap_or_default());
    }
    let mut pending = vec![path.to_owned()];
    let mut files = Vec::new();
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "parquet")
            {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn parse_datasets(value: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let datasets = value
        .split(',')
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if let Some(unknown) = datasets
        .iter()
        .find(|name| !["liquidations", "candles_1m", "orderbooks_perps"].contains(&name.as_str()))
    {
        return Err(format!("unknown dataset: {unknown}").into());
    }
    Ok(datasets)
}

fn validate_date_range(
    start: Option<&str>,
    end: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    for date in [start, end].into_iter().flatten() {
        if !valid_date(date) {
            return Err(format!("invalid date {date}; expected YYYY-MM-DD").into());
        }
    }
    if start.zip(end).is_some_and(|(start, end)| start > end) {
        return Err("--start must be on or before --end".into());
    }
    Ok(())
}

fn valid_date(value: &str) -> bool {
    let Some((year, month_day)) = value.split_once('-') else {
        return false;
    };
    let Some((month, day)) = month_day.split_once('-') else {
        return false;
    };
    if year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (
        year.parse::<u32>(),
        month.parse::<u32>(),
        day.parse::<u32>(),
    ) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day > 0 && day <= max_day
}
