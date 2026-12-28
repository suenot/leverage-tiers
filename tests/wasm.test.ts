import { expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { type Exchange, load, type Market } from "leverage-tiers";

const lib = load(readFileSync(new URL("../js/leverage_tiers.wasm", import.meta.url)));
const dir = new URL("./fixtures/", import.meta.url);

interface Fixture {
  exchange: Exchange;
  lists: object[];
  tiers: object[];
}
const fixture = (name: string): Fixture => JSON.parse(readFileSync(new URL(`${name}.json`, dir), "utf8"));
const read = (name: string): Market[] => {
  const { exchange, lists, tiers } = fixture(name);
  return lib.markets(exchange, lists, tiers);
};
const find = (name: string, symbol: string) => read(name).find((m) => m.symbol === symbol)!;

test("every fixture is read, as objects and as text", () => {
  for (const file of readdirSync(dir)) {
    const { exchange, lists, tiers } = fixture(file.replace(".json", ""));
    const text = (answers: object[]) => answers.map((a) => JSON.stringify(a));
    const markets = lib.markets(exchange, lists, tiers);
    expect(markets.length).toBeGreaterThan(0);
    expect(lib.markets(exchange, text(lists), text(tiers))).toEqual(markets);
  }
});

test("leverage for a position and position for a leverage", () => {
  const beam = find("binance", "BEAMX/USDT:USDT");
  expect(lib.maxLeverage(beam, 5_000)).toBe(50);
  expect(lib.maxLeverage(beam, 30_000)).toBe(5);
  expect(lib.maxLeverage(beam, 1e12)).toBeNull();
  expect(lib.maxPosition(beam, 5)).toBe(50_000);
  expect(lib.maxPosition(beam, 75)).toBe(0);
  expect(lib.ladder(beam).slice(0, 2)).toEqual([
    { max_leverage: 50, up_to: 5_000 },
    { max_leverage: 20, up_to: 10_000 },
  ]);
});

test("no published limit", () => {
  const btc = find("hyperliquid", "BTC/USDC:USDC");
  expect(lib.maxPosition(btc, 20)).toBe(Infinity);
  expect(lib.ladder(btc).at(-1)).toEqual({ max_leverage: 20, up_to: null });
});

test("limits in coins need a price", () => {
  const pepe = find("okx", "PEPE/USDT:USDT");
  expect(() => lib.maxLeverage(pepe, 1_000)).toThrow("a price is needed");
  expect(lib.maxLeverage(pepe, 1_000, 0.00001)).toBe(50);
});

test("errors are thrown", () => {
  expect(() => lib.markets("kraken" as Exchange, [])).toThrow("unknown exchange");
  expect(() => lib.markets("gate", [{}])).toThrow("unexpected answer");
  expect(() => lib.markets("gate", ["not json"])).toThrow("bad request");
});

test("an instance can be used many times", () => {
  const { exchange, lists, tiers } = fixture("bybit");
  const module = new WebAssembly.Module(readFileSync(new URL("../js/leverage_tiers.wasm", import.meta.url)));
  const again = load(module);
  const first = again.markets(exchange, lists, tiers);
  for (let i = 0; i < 500; i++) again.markets(exchange, lists, tiers);
  expect(again.markets(exchange, lists, tiers)).toEqual(first);
});
