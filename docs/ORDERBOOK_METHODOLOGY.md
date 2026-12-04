# Order-book methodology

The source provides one-minute snapshots with up to 20 levels on each side. For the displayed BTC sample, best bid and ask are taken from the first source level. Top-20 notional is the sum of `price × quantity` across the observed levels. Spread is `(ask - bid) / ((ask + bid) / 2) × 10,000` basis points.

The generated payload exposes top-of-book and combined-depth features. It does not retain nested levels in the browser payload, calculate distance bands, mark truncated bands, or estimate sweep slippage. No value is interpolated between snapshots; the series is not a continuous order book.
