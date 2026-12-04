#!/usr/bin/env python3
"""Read-only Hugging Face dataset inventory. Does not touch the requester-pays S3 archive."""
import argparse
import datetime as dt
import json
import pathlib
import urllib.error
import urllib.request

REPO = "Hydromancer/hyperliquid-reservoir"
API = f"https://huggingface.co/api/datasets/{REPO}"

def get(url):
    request = urllib.request.Request(url, headers={"User-Agent": "hyperliquid-liquidation-history/0.1"})
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", default="data/manifests/source-inventory.json")
    args = parser.parse_args()
    info = get(API)
    import re
    files = []
    url = API + "/tree/main?recursive=true&expand=true&limit=100"
    while url:
        request = urllib.request.Request(url, headers={"User-Agent": "hyperliquid-liquidation-history/0.1"})
        with urllib.request.urlopen(request, timeout=45) as response:
            page = json.load(response)
            link_header = response.headers.get("Link", "")
        files.extend(x for x in page if x.get("type") == "file")
        match = re.search(r'<([^>]+)>;\s*rel="next"', link_header)
        url = match.group(1) if match else None
    datasets = {}
    for f in files:
        p = f["path"]
        key = p.split("/", 1)[0]
        if key in {"liquidations", "candles_1m", "orderbooks_perps"}:
            item = datasets.setdefault(key, {"files": 0, "bytes": 0, "paths": []})
            item["files"] += 1
            item["bytes"] += f.get("size", 0)
            item["paths"].append({"path": p, "size": f.get("size", 0), "oid": f.get("oid"), "lfs": f.get("lfs"), "xet_hash": f.get("xetHash")})
    result = {"repository": REPO, "revision": info.get("sha"), "last_modified": info.get("lastModified"), "license": info.get("cardData", {}).get("license"), "discovered_at_utc": dt.datetime.now(dt.timezone.utc).isoformat(), "source": "Hugging Face dataset repository; discovery only; no Parquet payload downloaded", "datasets": datasets}
    path = pathlib.Path(args.output)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(result, indent=2) + "\n")
    print(f"Repository: {REPO}@{result['revision']}")
    print("Read-only inventory written:", path)
    for name, data in datasets.items():
        print(f"{name}: {data['files']} Parquet files, {data['bytes'] / 1e9:.2f} GB")
    print("No archive data downloaded; requester-pays S3 was not accessed.")

if __name__ == "__main__":
    import urllib.parse
    main()
