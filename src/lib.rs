//! Maximum leverage by position size on crypto futures exchanges.
//!
//! An exchange advertises one maximum leverage for a pair, but it holds only for a small position.
//! Above that the maximum goes down step by step. Every exchange publishes the steps in its own
//! format and unit; this crate turns them into one form and answers two questions:
//!
//! * [`Market::max_leverage_for`]: the largest leverage for a position of a given value;
//! * [`Market::max_position_at`]: the largest position at a given leverage.
//!
//! There is no network code here. Read the public addresses listed in the README yourself and pass
//! the JSON answers to [`markets`].
//!
//! The tiers are the exchange's public limits. An account can have lower ones (region, sub-account,
//! open orders that count towards the limit), and only the exchange itself knows them.

#![forbid(unsafe_code)]

mod parse;

use serde::{Deserialize, Serialize};
use std::fmt;

pub use parse::markets;

/// An exchange this crate can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Exchange {
    Binance,
    Bybit,
    Okx,
    Gate,
    Mexc,
    Bitget,
    Hyperliquid,
    Xt,
}

impl Exchange {
    pub const ALL: [Exchange; 8] = [
        Exchange::Binance,
        Exchange::Bybit,
        Exchange::Okx,
        Exchange::Gate,
        Exchange::Mexc,
        Exchange::Bitget,
        Exchange::Hyperliquid,
        Exchange::Xt,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Exchange::Binance => "binance",
            Exchange::Bybit => "bybit",
            Exchange::Okx => "okx",
            Exchange::Gate => "gate",
            Exchange::Mexc => "mexc",
            Exchange::Bitget => "bitget",
            Exchange::Hyperliquid => "hyperliquid",
            Exchange::Xt => "xt",
        }
    }
}

impl std::str::FromStr for Exchange {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Error> {
        let name = s.to_lowercase();
        Exchange::ALL
            .into_iter()
            .find(|e| e.name() == name || (*e == Exchange::Gate && name == "gateio"))
            .ok_or(Error::UnknownExchange)
    }
}

/// A perpetual has no end date, a dated future has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Perpetual,
    Dated,
}

/// What the position limits of a market are counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    /// Value of the position in the quote currency (USDT, USDC, USD).
    Quote,
    /// Size of the position in coins: a price is needed to compare it with a value.
    Base,
}

/// One step: up to this position size the exchange allows this leverage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tier {
    /// Largest position of the step, in the [`Unit`] of the market. `None`: no limit is published.
    pub up_to: Option<f64>,
    pub max_leverage: f64,
    /// Share of the position value that must stay as margin, 0.02 is 2%. `None`: not published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maintenance_rate: Option<f64>,
}

/// One futures pair with its leverage limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Market {
    /// Name in the CCXT form: `BTC/USDT:USDT`, dated `BTC/USDT:USDT-270326`.
    pub symbol: String,
    /// Name the exchange itself uses.
    pub id: String,
    pub kind: Kind,
    /// Largest leverage of the pair, for the smallest positions.
    pub max_leverage: f64,
    pub min_leverage: f64,
    pub unit: Unit,
    /// From the smallest position to the largest. Empty when the answers had no steps for the pair.
    pub tiers: Vec<Tier>,
}

/// One rung of the leverage ladder, see [`Market::ladder`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rung {
    pub max_leverage: f64,
    /// Largest position at this leverage, in the quote currency. `None`: no limit is published.
    pub up_to: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    UnknownExchange,
    /// The answer does not look like the one the parser knows; the text says what is missing.
    Shape(&'static str),
    /// The market has no steps, only its maximum leverage is known.
    NoTiers,
    /// The limits are in coins: pass the price of one coin in the quote currency.
    PriceNeeded,
    /// A value, leverage or price that is not a positive number.
    BadNumber,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnknownExchange => f.write_str("unknown exchange"),
            Error::Shape(what) => write!(f, "unexpected answer: {what}"),
            Error::NoTiers => f.write_str("no tiers for this market"),
            Error::PriceNeeded => f.write_str("the limits are in coins: a price is needed"),
            Error::BadNumber => f.write_str("a positive number is needed"),
        }
    }
}

impl std::error::Error for Error {}

fn positive(n: f64) -> Result<f64, Error> {
    if n.is_finite() && n > 0.0 {
        Ok(n)
    } else {
        Err(Error::BadNumber)
    }
}

impl Market {
    /// Value of one unit of the limits in the quote currency.
    fn unit_value(&self, price: Option<f64>) -> Result<f64, Error> {
        match self.unit {
            Unit::Quote => Ok(1.0),
            Unit::Base => positive(price.ok_or(Error::PriceNeeded)?),
        }
    }

    /// Largest leverage for a position worth `value` in the quote currency (leverage included:
    /// 100 USDT of margin at 5x is a position of 500). `None`: the exchange allows no position that
    /// large. `price` is read only when the limits are in coins.
    pub fn max_leverage_for(&self, value: f64, price: Option<f64>) -> Result<Option<f64>, Error> {
        if self.tiers.is_empty() {
            return Err(Error::NoTiers);
        }
        // The same product as in `max_position_at`, so its answer fits here to the last digit.
        let (value, unit) = (positive(value)?, self.unit_value(price)?);
        Ok(self
            .tiers
            .iter()
            .filter(|t| t.up_to.map_or(true, |limit| value <= limit * unit))
            .map(|t| t.max_leverage)
            .reduce(f64::max))
    }

    /// Largest position at `leverage`, in the quote currency. 0: the pair does not offer this
    /// leverage. Infinity: the exchange publishes no limit for it.
    pub fn max_position_at(&self, leverage: f64, price: Option<f64>) -> Result<f64, Error> {
        if self.tiers.is_empty() {
            return Err(Error::NoTiers);
        }
        let (leverage, unit) = (positive(leverage)?, self.unit_value(price)?);
        Ok(self
            .tiers
            .iter()
            .filter(|t| t.max_leverage >= leverage)
            .map(|t| t.up_to.map_or(f64::INFINITY, |limit| limit * unit))
            .fold(0.0, f64::max))
    }

    /// The steps with different leverage only, limits in the quote currency, from the highest
    /// leverage down. The rung for a position is the first one it fits in.
    pub fn ladder(&self, price: Option<f64>) -> Result<Vec<Rung>, Error> {
        let mut levels: Vec<f64> = self.tiers.iter().map(|t| t.max_leverage).collect();
        levels.sort_by(|a, b| b.total_cmp(a));
        levels.dedup();
        let mut out: Vec<Rung> = Vec::with_capacity(levels.len());
        for max_leverage in levels {
            let limit = self.max_position_at(max_leverage, price)?;
            let up_to = limit.is_finite().then_some(limit);
            // A lower leverage that allows no larger position adds nothing.
            if out
                .last()
                .is_some_and(|r| r.up_to.is_none() || r.up_to == up_to)
            {
                continue;
            }
            out.push(Rung {
                max_leverage,
                up_to,
            });
        }
        Ok(out)
    }
}
