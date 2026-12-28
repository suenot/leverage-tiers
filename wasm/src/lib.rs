//! WebAssembly side of `leverage-tiers`: JSON in, JSON out. The typed wrapper is `js/index.ts`.
//!
//! The host asks for memory with `lt_alloc`, writes a request there and calls `lt_call`, which frees the
//! request and returns the address and length of the answer packed into one number. The host reads
//! the answer and gives its memory back with `lt_free`.

use leverage_tiers::{markets, Market};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Markets {
        exchange: String,
        lists: Vec<Value>,
        tiers: Vec<Value>,
    },
    MaxLeverage {
        market: Market,
        value: f64,
        price: Option<f64>,
    },
    MaxPosition {
        market: Market,
        leverage: f64,
        price: Option<f64>,
    },
    Ladder {
        market: Market,
        price: Option<f64>,
    },
}

fn answer(request: &[u8]) -> Result<Value, String> {
    let request = serde_json::from_slice(request).map_err(|e| format!("bad request: {e}"))?;
    let out = match request {
        Request::Markets {
            exchange,
            lists,
            tiers,
        } => exchange
            .parse()
            .and_then(|exchange| markets(exchange, &lists, &tiers))
            .map(|list| json!(list)),
        Request::MaxLeverage {
            market,
            value,
            price,
        } => market.max_leverage_for(value, price).map(|max| json!(max)),
        // JSON has no infinity: null stands for "no limit is published".
        Request::MaxPosition {
            market,
            leverage,
            price,
        } => market
            .max_position_at(leverage, price)
            .map(|max| json!(max.is_finite().then_some(max))),
        Request::Ladder { market, price } => market.ladder(price).map(|rungs| json!(rungs)),
    };
    out.map_err(|e| e.to_string())
}

#[no_mangle]
pub extern "C" fn lt_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// # Safety
/// `ptr` and `len` must come from `lt_alloc` or `lt_call`, and be given back once.
#[no_mangle]
pub unsafe extern "C" fn lt_free(ptr: *mut u8, len: usize) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
}

/// # Safety
/// `ptr` and `len` must be a request written into memory from `lt_alloc`; the call takes it over.
#[no_mangle]
pub unsafe extern "C" fn lt_call(ptr: *mut u8, len: usize) -> u64 {
    let request = Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len));
    let body = match answer(&request) {
        Ok(ok) => json!({ "ok": ok }),
        Err(error) => json!({ "error": error }),
    };
    let bytes = body.to_string().into_bytes().into_boxed_slice();
    let len = bytes.len() as u64;
    (Box::into_raw(bytes).cast::<u8>() as u64) << 32 | len
}
