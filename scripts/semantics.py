"""Pure domain calculations shared by validation and analytical processing."""
from decimal import Decimal


def classify_position_side(direction: str | None) -> str:
    """Classify the liquidated position side from Reservoir's direction suffix."""
    if not direction:
        return "unknown"
    normalized = direction.strip().lower()
    if normalized.endswith("long"):
        return "long"
    if normalized.endswith("short"):
        return "short"
    return "unknown"


def market_identity(venue: str, asset_class: str, source_market_identifier: str) -> str:
    """Keep venue and asset class in the join key; never join on display ticker alone."""
    parts = (venue.strip(), asset_class.strip(), source_market_identifier.strip())
    if any(not part for part in parts):
        raise ValueError("venue, asset_class, and source market identifier are required")
    return "|".join(parts)


def quote_notional(price: str, size: str) -> Decimal:
    """Absolute executed notional in source quote units; not PnL or trader losses."""
    return abs(Decimal(price) * Decimal(size))
