/**
 * The same code as the Rust crate, compiled to WebAssembly.
 *
 * `source` is the compiled module or the bytes of `leverage_tiers.wasm`. The memory of an instance
 * grows with the largest answer it has read and never shrinks: load again to give it back.
 */
export function load(source) {
  const module = source instanceof WebAssembly.Module ? source : new WebAssembly.Module(source);
  const { memory, lt_alloc, lt_free, lt_call } = new WebAssembly.Instance(module, {}).exports;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  const run = (request) => {
    const bytes = encoder.encode(request);
    const input = lt_alloc(bytes.length);
    new Uint8Array(memory.buffer, input, bytes.length).set(bytes);
    const packed = BigInt.asUintN(64, lt_call(input, bytes.length));
    const [at, length] = [Number(packed >> 32n), Number(packed & 0xffffffffn)];
    const answer = JSON.parse(decoder.decode(new Uint8Array(memory.buffer, at, length)));
    lt_free(at, length);
    if (answer.error !== undefined) throw new Error(`leverage-tiers: ${answer.error}`);
    return answer.ok;
  };
  const ask = (op, fields) => run(JSON.stringify({ op, ...fields }));
  // An answer given as text goes in as it is, without parsing it here first.
  const list = (answers) => `[${answers.map((a) => (typeof a === "string" ? a : JSON.stringify(a))).join(",")}]`;

  return {
    markets: (exchange, lists, tiers = []) =>
      run(`{"op":"markets","exchange":${JSON.stringify(exchange)},"lists":${list(lists)},"tiers":${list(tiers)}}`),
    maxLeverage: (market, value, price) => ask("max_leverage", { market, value, price }),
    maxPosition: (market, leverage, price) => ask("max_position", { market, leverage, price }) ?? Infinity,
    ladder: (market, price) => ask("ladder", { market, price }),
  };
}
