# XYZ liquidation activity around the U.S. cash open

## Result

Across 11,534 active market-days on 264 NYSE sessions, XYZ-venue perpetual liquidations are concentrated at the 9:30 a.m. New York cash open. The first five minutes contain **53,221 fills**, compared with **6,475.16 fills per five-minute window** across the other 77 core-session windows (8.22×). The five-minute open contains **$159.02M** absolute executed notional versus **$26.70M** per other window (5.96×).

The opening minute alone is 12.29× the average fill count of the other 389 core-session minutes and 8.32× their average notional. The signal is stronger on Mondays: the first five minutes have 9.45× the other-window fill count and 5.72× the other-window notional. This supports an opening-time concentration in the XYZ venue data; it does not establish why the concentration occurs or predict a price gap.

## Comparison

The baseline is each active market-day's other 77 five-minute windows from 9:35 a.m. through 4:00 p.m. ET. The activity-incidence ratio compares market-days with any fill in the opening window against the average number of active market-windows in those other 77 bins.

| Session group | Active market-days | Open fills | Other-window mean fills | Fill enrichment (95% date-bootstrap CI) | Open notional | Other-window mean notional | Notional enrichment (95% date-bootstrap CI) | Active-market-window enrichment (95% CI) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| All NYSE sessions | 11,534 | 53,221 | 6,475.16 | 8.22× (7.00–9.59×) | $159.02M | $26.70M | 5.96× (4.69–7.54×) | 5.11× (4.69–5.56×) |
| Mondays | 2,199 | 11,302 | 1,195.61 | 9.45× (6.28–13.97×) | $29.50M | $5.15M | 5.72× (3.30–9.70×) | 5.92× (4.85–7.19×) |
| Tuesday–Friday | 9,335 | 41,919 | 5,279.55 | 7.94× (6.67–9.38×) | $129.51M | $21.55M | 6.01× (4.67–7.73×) | 4.93× (4.48–5.41×) |

### First 30 minutes by five-minute bin

| ET window | All-session fills | All-session notional | Monday fills | Monday notional |
| --- | ---: | ---: | ---: | ---: |
| 09:30–09:35 | 53,221 | $159.02M | 11,302 | $29.50M |
| 09:35–09:40 | 32,527 | $110.89M | 6,101 | $20.10M |
| 09:40–09:45 | 22,882 | $92.13M | 4,151 | $15.90M |
| 09:45–09:50 | 19,284 | $70.44M | 2,805 | $10.80M |
| 09:50–09:55 | 19,232 | $68.56M | 3,271 | $16.68M |
| 09:55–10:00 | 17,655 | $73.55M | 3,006 | $14.83M |

## Data and method

- Source: Hydromancer Reservoir liquidation Parquet, revision `6b40203b4363771c26d4b1ecfda7dca92263e3d4`; `17` local files match the pinned SHA-256 inventory; `1,333,709` XYZ-venue perpetual fills across `122` market identifiers and quote currency `USDC`.
- Local New York date coverage: 2025-10-14 through 2026-11-17; the source has events on 383 distinct local dates. Analysis range: 2025-10-14 through 2026-11-17.
- NYSE schedule: Monday–Friday, excluding full-day closures and early-close dates in the pinned period; the compared core session is 9:30 a.m.–4:00 p.m. ET. Calendar dates follow the [NYSE 2025 calendar](https://www.nyse.com/publicdocs/ICE_NYSE_2025_Yearly_Trading_Calendar.pdf) and [NYSE hours and 2026 holidays](https://www.nyse.com/trade/hours-calendars).
- UTC timestamps are converted with the IANA `America/New_York` timezone, so the 9:30 a.m. window follows daylight-saving transitions. Open window is `[09:30, 09:35)` ET; each comparison bin is five minutes.
- Fill count is the number of source liquidation rows. Notional is `SUM(ABS(price × size))`, retained as USDC; it is not PnL or trader loss. Each fill is counted separately, even when fills share a transaction hash.
- Confidence intervals are percentile bootstrap intervals over session dates (5,000 resamples, seed 317); all markets on a date stay together in each resample.

## Scope limits

The source identifies venue and asset class but does not provide a reliable stock/commodity/index instrument-kind field. The query therefore uses all `dex='xyz' AND asset_class='perp'` rows (not a hand-picked U.S.-equity ticker list). This includes stock-like, ETF, index, commodity, and other XYZ contracts. Results describe fill timing, not liquidation episodes, weekend return/reopen gaps, trader losses, or causal effects. The NYSE open is a reference clock for these 24/7 contracts, not a venue-defined session.

## Reproduce

Download the liquidation partitions named in the checked-in source inventory, then regenerate the report:

```sh
cargo run -p reservoir -- download --profile full --datasets liquidations --yes
python3 -m pip install -r requirements-data.txt
python3 scripts/research_xyz_open.py --input 'data/raw/liquidations/liquidations_*.parquet' --output docs/XYZ_OPEN_ANALYSIS.md
```
