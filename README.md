# leverage-tiers

An exchange that offers 50x offers it for small positions only. On Binance BEAMX goes up to 50x while the position is under 5,000 USDT, and only to 5x at 50,000.

This library reads those steps from eight exchanges and answers two questions:

- What is the largest leverage for a position of this size?
- What is the largest position at this leverage?

The code is Rust. The same code compiled to WebAssembly runs in Bun, Node, browsers and Cloudflare Workers. It makes no requests: you fetch the answers, it reads them. All addresses are public and need no key.

## Rust

```toml
[dependencies]
leverage-tiers = { git = "https://github.com/suenot/leverage-tiers", tag = "v0.1.0" }
```

```rust
use leverage_tiers::{markets, Exchange};

// `contracts` and `tiers` are the answers of the exchange as serde_json::Value.
let list = markets(Exchange::Gate, &[contracts], &tier_pages)?;
let beam = list.iter().find(|m| m.symbol == "BEAMX/USDT:USDT").unwrap();

beam.max_leverage;                    // 20.0
beam.max_leverage_for(5_000.0, None)?; // Some(20.0)
beam.max_position_at(20.0, None)?;     // 5000.0
beam.ladder(None)?;                    // every step, from the highest leverage down
```

## TypeScript

```sh
bun add github:suenot/leverage-tiers#v0.1.0
```

```ts
import { load } from "leverage-tiers";

const wasm = await Bun.file(Bun.resolveSync("leverage-tiers/leverage_tiers.wasm", import.meta.dir)).arrayBuffer();
const lib = load(wasm);

const get = (path: string) => fetch(`https://fapi.xt.com${path}`).then((r) => r.text());
const markets = lib.markets("xt", [await get("/future/market/v1/public/leverage/bracket/list")]);

const btc = markets.find((m) => m.symbol === "BTC/USDT:USDT")!;
lib.maxLeverage(btc, 100_000); // for a position of 100,000 USDT
lib.maxPosition(btc, 50);      // at 50x
```

In a Cloudflare Worker import the file itself: `import wasm from "leverage-tiers/leverage_tiers.wasm"` gives a compiled module, and `load(wasm)` takes it.

Pass large answers as text, not as parsed objects: the library parses them once. The memory of a WebAssembly instance never shrinks. Reading the Binance answers (2.8 MB) takes it to about 21 MB, and it stays there on later calls.

## Which answers to pass

`lists` has the pairs, `tiers` has the steps. Pass every page you have, in any order. A pair without steps in `tiers` still comes back, with its largest leverage and an empty list of steps.

| Exchange | `lists` | `tiers` |
|---|---|---|
| `binance` | `GET fapi.binance.com/fapi/v1/exchangeInfo` | `POST www.binance.com/bapi/futures/v1/friendly/future/common/brackets` with the body `{}` |
| `bybit` | `GET api.bybit.com/v5/market/instruments-info?category=linear&limit=1000` | `GET api.bybit.com/v5/market/risk-limit?category=linear`, next pages with `cursor` |
| `okx` | `GET www.okx.com/api/v5/public/instruments?instType=SWAP` | `GET www.okx.com/api/v5/public/position-tiers?instType=SWAP&tdMode=isolated&instFamily=…` |
| `gate` | `GET api.gateio.ws/api/v4/futures/usdt/contracts` | `GET api.gateio.ws/api/v4/futures/usdt/risk_limit_tiers?limit=100&offset=…` |
| `mexc` | `GET contract.mexc.com/api/v1/contract/detail` | none, the list has them |
| `bitget` | `GET api.bitget.com/api/v2/mix/market/contracts?productType=USDT-FUTURES` | `GET api.bitget.com/api/v2/mix/market/query-position-lever?productType=USDT-FUTURES&symbol=…` |
| `hyperliquid` | `POST api.hyperliquid.xyz/info` with the body `{"type":"meta"}` | none |
| `xt` | `GET fapi.xt.com/future/market/v1/public/leverage/bracket/list` | none |

Checked on 2026-12-28:

- **Binance.** The list has no real maximum, so a pair without steps is left out. The address of the steps is the one its website uses. It is not in the API documentation and can change.
- **Bybit** gives 15 pairs a page whatever `limit` says, about 64 pages for all of them.
- **OKX** takes up to 5 families in one request, separated by commas, and allows 10 requests in 2 seconds. The answer does not say whether it is about SWAP or FUTURES: read the two in separate calls, each with its own list.
- **Gate** counts contracts in `limit` and `offset`, 100 at most. Use this form: with `contract=…` the rows come without the name of the contract, and the library cannot tell whose they are.
- **Bitget** answers for one pair at a time.

## What the numbers mean

- **Size** is the whole position together with the leverage, not your margin. 1,000 USDT of margin at 20x is a position of 20,000.
- **Unit.** Most exchanges give limits as a value in the quote currency (`unit` is `quote`). OKX and MEXC count contracts. A contract of a USDT or USDC pair is an amount of coins, so its limits come in coins (`base`): pass the price of the coin, without it you get an error, not a guess. A contract of a pair settled in the coin itself (`BTC/USD:BTC`) is an amount of dollars and stays `quote`.
- **Symbols** follow CCXT: `BTC/USDT:USDT`, dated `BTC/USDT:USDT-270326`.
- **`maintenance_rate`** is the share of the position that must stay as margin, 0.02 is 2%. On Hyperliquid it is computed by its rule: half of the initial margin at the largest leverage of the step.
- **No limit.** The last step of Hyperliquid has no upper end: `up_to` is empty and the largest position is infinity.
- **Mistakes of the exchanges.** Some pairs of XT have a step out of order. The library keeps the steps as published, and the answers use the highest leverage that any step allows for the size.

These are the public limits of a pair. An account can have lower ones: a sub-account, a new account, a region, a pair with its own rule. Before an order, ask the exchange what your account is allowed.

## Development

```sh
rustup target add wasm32-unknown-unknown
bun run build   # rebuilds js/leverage_tiers.wasm
bun run test    # Rust and TypeScript tests
```

The tests read real answers of the exchanges, cut to a few pairs, from `tests/fixtures`. After a change in `src` or `wasm` commit the rebuilt `js/leverage_tiers.wasm` too.

To add an exchange: a variant in `Exchange`, a function in `src/parse.rs`, a fixture with a test, and a row in the table above.

## License

MIT
