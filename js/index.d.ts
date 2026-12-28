export type Exchange = "binance" | "bybit" | "okx" | "gate" | "mexc" | "bitget" | "hyperliquid" | "xt";

/** One step: up to this position size the exchange allows this leverage. */
export interface Tier {
  /** Largest position of the step, in the `unit` of the market. `null`: no limit is published. */
  up_to: number | null;
  max_leverage: number;
  /** Share of the position value that must stay as margin, 0.02 is 2%. */
  maintenance_rate?: number;
}

export interface Market {
  /** Name in the CCXT form: `BTC/USDT:USDT`, dated `BTC/USDT:USDT-270326`. */
  symbol: string;
  /** Name the exchange itself uses. */
  id: string;
  kind: "perpetual" | "dated";
  /** Largest leverage of the pair, for the smallest positions. */
  max_leverage: number;
  min_leverage: number;
  /** `quote`: limits are a value in the quote currency. `base`: limits are in coins, a price is needed. */
  unit: "quote" | "base";
  /** From the smallest position to the largest. Empty when the answers had no steps for the pair. */
  tiers: Tier[];
}

export interface Rung {
  max_leverage: number;
  /** Largest position at this leverage, in the quote currency. `null`: no limit is published. */
  up_to: number | null;
}

/** An answer of the exchange: parsed JSON, or its text as it came (cheaper for large ones). */
export type Answer = string | object;

export interface LeverageTiers {
  /** Markets that can be traded now. Which answers go into `lists` and `tiers` is in the README. */
  markets(exchange: Exchange, lists: Answer[], tiers?: Answer[]): Market[];
  /** Largest leverage for a position worth `value`. `null`: no position that large is allowed. */
  maxLeverage(market: Market, value: number, price?: number): number | null;
  /** Largest position at `leverage`, in the quote currency. 0: not offered. `Infinity`: no limit published. */
  maxPosition(market: Market, leverage: number, price?: number): number;
  /** The steps with different leverage only, in the quote currency, from the highest leverage down. */
  ladder(market: Market, price?: number): Rung[];
}

/** `source`: the compiled module, or the bytes of `leverage-tiers/leverage_tiers.wasm`. */
export function load(source: WebAssembly.Module | BufferSource): LeverageTiers;
