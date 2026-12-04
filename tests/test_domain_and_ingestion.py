import hashlib
import tempfile
import unittest
from argparse import Namespace
from pathlib import Path

from scripts.data_ingest import choose_files, file_hash, parse_date
from scripts.semantics import classify_position_side, market_identity, quote_notional


class DomainSemanticsTests(unittest.TestCase):
    def test_position_side_uses_documented_direction_suffix(self):
        self.assertEqual(classify_position_side("Close Long"), "long")
        self.assertEqual(classify_position_side("Liquidated Isolated Short"), "short")
        self.assertEqual(classify_position_side("Auto-Deleveraging"), "unknown")
        self.assertEqual(classify_position_side(None), "unknown")

    def test_market_identity_keeps_venue_and_asset_class(self):
        hl = market_identity("hyperliquid", "perp", "BTC")
        xyz = market_identity("xyz", "perp", "BTC")
        spot = market_identity("hyperliquid", "spot", "BTC")
        self.assertEqual(len({hl, xyz, spot}), 3)

    def test_quote_notional_uses_decimal_arithmetic(self):
        self.assertEqual(quote_notional("0.1", "0.2"), quote_notional("0.02", "1"))

    def test_empty_market_identity_is_rejected(self):
        with self.assertRaises(ValueError):
            market_identity("", "perp", "BTC")


class IngestionTests(unittest.TestCase):
    def test_date_partition_parsing(self):
        self.assertEqual(parse_date("candles_1m_2026-10-08.parquet").isoformat(), "2026-10-08")
        self.assertEqual(parse_date("liquidations_2026-10.parquet").isoformat(), "2026-10-01")
        self.assertIsNone(parse_date("not-a-date.parquet"))

    def test_lfs_payload_checksum(self):
        content = b"local parquet-like payload"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "sample.bin"
            path.write_bytes(content)
            item = {"lfs": {"oid": hashlib.sha256(content).hexdigest()}}
            self.assertEqual(file_hash(path, item), item["lfs"]["oid"])

    def test_sample_selection_uses_monthly_liquidations_and_daily_overlap(self):
        inventory = {"datasets": {
            "liquidations": {"paths": [{"path": "liquidations/liquidations_2026-10.parquet", "size": 1}]},
            "candles_1m": {"paths": [{"path": "candles_1m/candles_1m_2026-10-08.parquet", "size": 2}]},
            "orderbooks_perps": {"paths": [{"path": "orderbooks_perps/orderbooks_perps_2026-10-08.parquet", "size": 3}]},
        }}
        args = Namespace(profile="sample", sample_day="2026-10-08", dataset=None, start=None, end=None)
        self.assertEqual([name for name, _ in choose_files(inventory, args)], ["liquidations", "candles_1m", "orderbooks_perps"])


if __name__ == "__main__":
    unittest.main()
