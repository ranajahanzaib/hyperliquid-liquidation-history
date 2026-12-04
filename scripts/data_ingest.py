#!/usr/bin/env python3
"""Download selected Hugging Face Reservoir Parquet files with bounded retries and atomic writes."""
import argparse
import concurrent.futures
import datetime as dt
import hashlib
import json
import pathlib
import re
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request

REPO = "Hydromancer/hyperliquid-reservoir"
BASE = "https://huggingface.co/datasets/" + REPO + "/resolve/"

class IngestError(Exception):
    pass

def file_hash(path, item):
    digest = hashlib.sha256() if item.get("lfs", {}).get("oid") else hashlib.sha1()
    if digest.name == "sha1":
        size = path.stat().st_size
        digest.update(f"blob {size}\0".encode())
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()

def parse_date(path):
    match = re.search(r"(20\d{2}-\d{2}(?:-\d{2})?)", path)
    if not match:
        return None
    value = match.group(1)
    return dt.date.fromisoformat(value + "-01" if len(value) == 7 else value)

def choose_files(inventory, args):
    datasets = [args.dataset] if args.dataset else ["liquidations", "candles_1m", "orderbooks_perps"]
    unknown = set(datasets) - {"liquidations", "candles_1m", "orderbooks_perps"}
    if unknown:
        raise IngestError("unsupported dataset: " + ", ".join(sorted(unknown)))
    if args.profile == "sample":
        target = dt.date.fromisoformat(args.sample_day)
        selected = []
        for name in datasets:
            for item in inventory["datasets"][name]["paths"]:
                path = item["path"]
                day = parse_date(path)
                if name == "liquidations":
                    if day and day.year == target.year and day.month == target.month:
                        selected.append((name, item))
                elif day == target:
                    selected.append((name, item))
        if len(selected) != len(datasets):
            raise IngestError(f"source does not have all requested sample partitions for {args.sample_day}")
        return selected
    if args.profile == "research":
        if not args.start or not args.end:
            raise IngestError("research profile requires --start and --end")
        start, end = dt.date.fromisoformat(args.start), dt.date.fromisoformat(args.end)
        if start > end:
            raise IngestError("--start must be on or before --end")
    else:
        start, end = None, None
    selected = []
    for name in datasets:
        for item in inventory["datasets"][name]["paths"]:
            day = parse_date(item["path"])
            if start and end:
                if day is None or day > end or (name == "liquidations" and (day.year, day.month) < (start.year, start.month)) or (name != "liquidations" and day < start):
                    continue
            selected.append((name, item))
    return selected

def fetch(revision, dataset, item, root):
    relative = item["path"]
    dest = root / dataset / pathlib.Path(relative).name
    dest.parent.mkdir(parents=True, exist_ok=True)
    expected_size, expected_oid = item["size"], item.get("oid")
    if dest.exists() and dest.stat().st_size == expected_size and file_hash(dest, item) == item.get("lfs", {}).get("oid", expected_oid):
        return {"path": str(dest), "source_path": relative, "size": expected_size, "oid": expected_oid, "payload_checksum": file_hash(dest, item), "status": "cached"}
    url = BASE + urllib.parse.quote(revision, safe="") + "/" + urllib.parse.quote(relative, safe="/")
    last_error = None
    for attempt in range(5):
        tmp_path = None
        try:
            request = urllib.request.Request(url, headers={"User-Agent": "hyperliquid-liquidation-history/0.1"})
            with urllib.request.urlopen(request, timeout=180) as response:
                with tempfile.NamedTemporaryFile(dir=dest.parent, prefix=dest.name + ".", suffix=".partial", delete=False) as tmp:
                    tmp_path = pathlib.Path(tmp.name)
                    total = 0
                    while True:
                        chunk = response.read(1024 * 1024)
                        if not chunk:
                            break
                        tmp.write(chunk)
                        total += len(chunk)
            if total != expected_size:
                raise IngestError(f"size mismatch for {relative}: expected {expected_size}, got {total}")
            actual_oid = file_hash(tmp_path, item)
            expected_checksum = item.get("lfs", {}).get("oid", expected_oid)
            if expected_checksum and actual_oid != expected_checksum:
                raise IngestError(f"payload checksum mismatch for {relative}")
            tmp_path.replace(dest)
            return {"path": str(dest), "source_path": relative, "size": total, "oid": expected_oid, "payload_checksum": actual_oid, "status": "downloaded"}
        except Exception as exc:
            last_error = exc
            if tmp_path and tmp_path.exists():
                tmp_path.unlink()
            if attempt < 4:
                time.sleep(min(2 ** attempt, 16))
    raise IngestError(f"failed to download {relative}: {last_error}")

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--profile", choices=["sample", "research", "full"], default="sample")
    parser.add_argument("--sample-day", default="2026-10-08", help="Real overlapping date for the sample profile (default: 2026-10-08)")
    parser.add_argument("--start")
    parser.add_argument("--end")
    parser.add_argument("--dataset", action="append", help="Select a dataset; repeatable")
    parser.add_argument("--concurrency", type=int, default=3)
    parser.add_argument("--data-dir", default="data/raw")
    parser.add_argument("--inventory", default="data/manifests/source-inventory.json")
    parser.add_argument("--yes", action="store_true", help="Confirm estimated transfer, required for full profile")
    args = parser.parse_args()
    if not 1 <= args.concurrency <= 8:
        parser.error("--concurrency must be between 1 and 8")
    manifest_path = pathlib.Path(args.inventory)
    if not manifest_path.exists():
        parser.error(f"inventory missing: run make data-discover first")
    inventory = json.loads(manifest_path.read_text())
    selected = choose_files(inventory, args)
    total = sum(item["size"] for _, item in selected)
    print(f"Profile: {args.profile}; files: {len(selected)}; estimated transfer: {total / 1e9:.2f} GB; local space: at least {total / 1e9:.2f} GB")
    if args.profile == "full" and not args.yes:
        parser.error("full profile requires --yes after reviewing the transfer and storage estimate")
    if total > 500_000_000 and not args.yes:
        parser.error("selection exceeds 500 MB; rerun with --yes after reviewing the estimate")
    root = pathlib.Path(args.data_dir)
    results, failures = [], []
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.concurrency) as pool:
        futures = {pool.submit(fetch, inventory["revision"], dataset, item, root): (dataset, item) for dataset, item in selected}
        for future in concurrent.futures.as_completed(futures):
            try:
                result = future.result()
                results.append(result)
                print(f"{result['status']}: {result['source_path']} ({result['size'] / 1e6:.1f} MB)", flush=True)
            except Exception as exc:
                failures.append(str(exc))
                print(f"ERROR: {exc}", file=sys.stderr)
    manifest = {"source_repository": REPO, "source_revision": inventory["revision"], "profile": args.profile, "dataset_license": inventory.get("license"), "fetched_at_utc": dt.datetime.now(dt.timezone.utc).isoformat(), "files": sorted(results, key=lambda item: item["source_path"]), "failures": failures}
    manifest_dir = pathlib.Path("data/manifests")
    manifest_dir.mkdir(parents=True, exist_ok=True)
    manifest_path = manifest_dir / "ingestion-manifest.json"
    temporary = manifest_path.with_suffix(".json.partial")
    temporary.write_text(json.dumps(manifest, indent=2) + "\n")
    temporary.replace(manifest_path)
    if failures:
        raise SystemExit(f"{len(failures)} file(s) failed; see {manifest_path}")
    print(f"Ingestion manifest: {manifest_path}")
    if args.profile == "sample":
        print("Market and venue selection is applied during processing; source files are date-partitioned, not market-partitioned.")

if __name__ == "__main__":
    main()
