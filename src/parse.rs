//! One parser per exchange. Each takes the public answers as they came and knows nothing about HTTP.

use crate::{Error, Exchange, Kind, Market, Tier, Unit};
use serde_json::Value;
use std::collections::HashMap;

/// Reads the markets of one exchange that can be traded now.
///
/// `lists` are the answers with the pairs, `tiers` the answers with the steps; pass every page.
/// Which address goes where is in the README. MEXC, Hyperliquid and XT put both in one answer: pass
/// it in `lists`. With no `tiers` the maximum leverage is still filled where the list has it.
///
/// OKX names perpetuals and dated futures the same way in its steps, so read them in two calls.
pub fn markets(exchange: Exchange, lists: &[Value], tiers: &[Value]) -> Result<Vec<Market>, Error> {
    match exchange {
        Exchange::Binance => binance(lists, tiers),
        Exchange::Bybit => bybit(lists, tiers),
        Exchange::Okx => okx(lists, tiers),
        Exchange::Gate => gate(lists, tiers),
        Exchange::Mexc => mexc(lists),
        Exchange::Bitget => bitget(lists, tiers),
        Exchange::Hyperliquid => hyperliquid(lists),
        Exchange::Xt => xt(lists),
    }
}

/// A number that may come as a string: exchanges use both.
fn num(v: &Value, key: &str) -> Option<f64> {
    match v.get(key)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|n: &f64| n.is_finite())
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The rows of all pages. `path` is a JSON pointer, empty for an answer that is a list itself.
fn rows<'a>(pages: &'a [Value], path: &str, what: &'static str) -> Result<Vec<&'a Value>, Error> {
    let mut out = Vec::new();
    for page in pages {
        let list = page.pointer(path).and_then(Value::as_array);
        out.extend(list.ok_or(Error::Shape(what))?);
    }
    Ok(out)
}

/// `BASE/QUOTE:SETTLE`, with `-YYMMDD` for a dated future.
fn unified(base: &str, quote: &str, settle: &str, expiry: Option<&str>) -> String {
    let core = format!("{base}/{quote}:{settle}").to_uppercase();
    match expiry {
        Some(day) => format!("{core}-{day}"),
        None => core,
    }
}

/// YYMMDD of a time in milliseconds, UTC.
fn yymmdd(ms: f64) -> Option<String> {
    if ms <= 0.0 {
        return None;
    }
    // Days since 1970 to a civil date (Howard Hinnant's algorithm).
    let z = (ms / 86_400_000.0).floor() as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Some(format!("{:02}{month:02}{day:02}", year.rem_euclid(100)))
}

fn tier(up_to: Option<f64>, max_leverage: Option<f64>, rate: Option<f64>) -> Option<Tier> {
    let max_leverage = max_leverage.filter(|l| *l >= 1.0)?;
    let up_to = Some(up_to.filter(|u| *u > 0.0)?);
    let maintenance_rate = rate.filter(|r| *r > 0.0);
    Some(Tier {
        up_to,
        max_leverage,
        maintenance_rate,
    })
}

struct Names<'a> {
    symbol: String,
    id: &'a str,
    kind: Kind,
}

/// Adds a market unless it offers no leverage at all. The steps are put in order of size.
fn push(
    out: &mut Vec<Market>,
    names: Names,
    (min, max): (Option<f64>, Option<f64>),
    unit: Unit,
    mut tiers: Vec<Tier>,
) {
    let Some(max_leverage) = max.filter(|m| *m > 1.0) else {
        return;
    };
    if names.symbol.starts_with('/') {
        return;
    }
    let size = |t: &Tier| t.up_to.unwrap_or(f64::INFINITY);
    tiers.sort_by(|a, b| size(a).total_cmp(&size(b)));
    out.push(Market {
        symbol: names.symbol,
        id: names.id.to_string(),
        kind: names.kind,
        max_leverage,
        min_leverage: min
            .filter(|m| (1.0..=max_leverage).contains(m))
            .unwrap_or(1.0),
        unit,
        tiers,
    });
}

/// Steps by pair, for exchanges whose rows carry the pair name.
fn by_name<'a>(
    rows: Vec<&'a Value>,
    name: &str,
    read: impl Fn(&Value) -> Option<Tier>,
) -> HashMap<&'a str, Vec<Tier>> {
    let mut out: HashMap<&str, Vec<Tier>> = HashMap::new();
    for row in rows {
        if let Some(t) = read(row) {
            out.entry(text(row, name)).or_default().push(t);
        }
    }
    out
}

fn highest(tiers: &[Tier]) -> Option<f64> {
    tiers.iter().map(|t| t.max_leverage).reduce(f64::max)
}

/// The list has no leverage: its `requiredMarginPercent` is the same 5% for every pair. The real
/// maximum is in the steps, so a pair without them is left out.
fn binance(lists: &[Value], tiers: &[Value]) -> Result<Vec<Market>, Error> {
    let mut steps: HashMap<&str, Vec<Tier>> = HashMap::new();
    for pair in rows(tiers, "/data/brackets", "data.brackets")? {
        let list = pair.get("riskBrackets").and_then(Value::as_array);
        let read = |b: &Value| {
            tier(
                num(b, "bracketNotionalCap"),
                num(b, "maxOpenPosLeverage"),
                num(b, "bracketMaintenanceMarginRate"),
            )
        };
        steps.insert(
            text(pair, "symbol"),
            list.into_iter().flatten().filter_map(read).collect(),
        );
    }
    let mut out = Vec::new();
    for m in rows(lists, "/symbols", "symbols")? {
        let id = text(m, "symbol");
        let Some(tiers) = steps.remove(id).filter(|_| text(m, "status") == "TRADING") else {
            continue;
        };
        // TRADIFI_PERPETUAL (gold, shares) has no end date either.
        let perpetual = text(m, "contractType").ends_with("PERPETUAL");
        let day = if perpetual {
            None
        } else {
            num(m, "deliveryDate").and_then(yymmdd)
        };
        let (base, quote) = (text(m, "baseAsset"), text(m, "quoteAsset"));
        let symbol = unified(base, quote, text(m, "marginAsset"), day.as_deref());
        let kind = if perpetual {
            Kind::Perpetual
        } else {
            Kind::Dated
        };
        push(
            &mut out,
            Names { symbol, id, kind },
            (None, highest(&tiers)),
            Unit::Quote,
            tiers,
        );
    }
    Ok(out)
}

/// USDT and USDC contracts (`category=linear`).
fn bybit(lists: &[Value], tiers: &[Value]) -> Result<Vec<Market>, Error> {
    let mut steps = by_name(
        rows(tiers, "/result/list", "result.list of the risk limits")?,
        "symbol",
        |r| {
            tier(
                num(r, "riskLimitValue"),
                num(r, "maxLeverage"),
                num(r, "maintenanceMargin"),
            )
        },
    );
    let mut out = Vec::new();
    for m in rows(lists, "/result/list", "result.list of the instruments")? {
        let id = text(m, "symbol");
        let Some(filter) = m
            .get("leverageFilter")
            .filter(|_| text(m, "status") == "Trading")
        else {
            continue;
        };
        let perpetual = text(m, "contractType").contains("Perpetual");
        let day = if perpetual {
            None
        } else {
            num(m, "deliveryTime").and_then(yymmdd)
        };
        let symbol = unified(
            text(m, "baseCoin"),
            text(m, "quoteCoin"),
            text(m, "settleCoin"),
            day.as_deref(),
        );
        let kind = if perpetual {
            Kind::Perpetual
        } else {
            Kind::Dated
        };
        let limits = (num(filter, "minLeverage"), num(filter, "maxLeverage"));
        push(
            &mut out,
            Names { symbol, id, kind },
            limits,
            Unit::Quote,
            steps.remove(id).unwrap_or_default(),
        );
    }
    Ok(out)
}

/// The steps are per family (`BTC-USDT`) and in contracts. One contract is `ctVal` coins on a
/// linear pair and `ctVal` dollars on an inverse one.
fn okx(lists: &[Value], tiers: &[Value]) -> Result<Vec<Market>, Error> {
    let mut families: HashMap<&str, Vec<&Value>> = HashMap::new();
    for row in rows(tiers, "/data", "data of the position tiers")? {
        families
            .entry(text(row, "instFamily"))
            .or_default()
            .push(row);
    }
    let mut out = Vec::new();
    for m in rows(lists, "/data", "data of the instruments")? {
        let id = text(m, "instId");
        let parts: Vec<&str> = id.split('-').collect();
        if text(m, "state") != "live" || parts.len() < 3 {
            continue;
        }
        let perpetual = text(m, "instType") == "SWAP";
        let symbol = unified(
            parts[0],
            parts[1],
            text(m, "settleCcy"),
            (!perpetual).then_some(parts[2]),
        );
        let unit = if text(m, "ctType") == "inverse" {
            Unit::Quote
        } else {
            Unit::Base
        };
        let contract = num(m, "ctVal").map(|v| v * num(m, "ctMult").unwrap_or(1.0));
        let read = |row: &&Value| {
            tier(
                num(row, "maxSz").zip(contract).map(|(n, c)| n * c),
                num(row, "maxLever"),
                num(row, "mmr"),
            )
        };
        let steps = families
            .get(text(m, "instFamily"))
            .into_iter()
            .flatten()
            .filter_map(read)
            .collect();
        let kind = if perpetual {
            Kind::Perpetual
        } else {
            Kind::Dated
        };
        push(
            &mut out,
            Names { symbol, id, kind },
            (None, num(m, "lever")),
            unit,
            steps,
        );
    }
    Ok(out)
}

/// Contracts settled in USDT.
fn gate(lists: &[Value], tiers: &[Value]) -> Result<Vec<Market>, Error> {
    let mut steps = by_name(
        rows(tiers, "", "list of the risk limit tiers")?,
        "contract",
        |r| {
            tier(
                num(r, "risk_limit"),
                num(r, "leverage_max"),
                num(r, "maintenance_rate"),
            )
        },
    );
    let mut out = Vec::new();
    for m in rows(lists, "", "list of the contracts")? {
        let id = text(m, "name");
        let leaving = m
            .get("in_delisting")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let Some((base, quote)) = id.split_once('_').filter(|_| !leaving) else {
            continue;
        };
        let names = Names {
            symbol: unified(base, quote, quote, None),
            id,
            kind: Kind::Perpetual,
        };
        let limits = (num(m, "leverage_min"), num(m, "leverage_max"));
        push(
            &mut out,
            names,
            limits,
            Unit::Quote,
            steps.remove(id).unwrap_or_default(),
        );
    }
    Ok(out)
}

/// Sizes are in contracts: `contractSize` coins each, or dollars on a pair settled in its own coin.
fn mexc(lists: &[Value]) -> Result<Vec<Market>, Error> {
    let mut out = Vec::new();
    for m in rows(lists, "/data", "data of the contracts")? {
        if m.get("state").and_then(Value::as_i64) != Some(0) {
            continue;
        }
        let (base, quote, settle) = (
            text(m, "baseCoin"),
            text(m, "quoteCoin"),
            text(m, "settleCoin"),
        );
        let unit = if settle == quote {
            Unit::Base
        } else {
            Unit::Quote
        };
        let names = Names {
            symbol: unified(base, quote, settle, None),
            id: text(m, "symbol"),
            kind: Kind::Perpetual,
        };
        push(
            &mut out,
            names,
            (num(m, "minLeverage"), num(m, "maxLeverage")),
            unit,
            mexc_tiers(m),
        );
    }
    Ok(out)
}

/// `CUSTOM` pairs list their steps. The others start with one step and may add equal ones: each
/// adds `riskIncrVol` contracts and raises both margin rates.
fn mexc_tiers(m: &Value) -> Vec<Tier> {
    let Some(contract) = num(m, "contractSize").filter(|_| text(m, "riskLimitType") == "BY_VOLUME")
    else {
        return Vec::new();
    };
    let coins = |contracts: Option<f64>| contracts.map(|n| n * contract);
    if let Some(list) = m
        .get("riskLimitCustom")
        .and_then(Value::as_array)
        .filter(|l| !l.is_empty())
    {
        let read = |t: &Value| {
            tier(
                coins(num(t, "maxVol")),
                num(t, "maxLeverage"),
                num(t, "mmr"),
            )
        };
        return list.iter().filter_map(read).collect();
    }
    let field = |key: &str| num(m, key).unwrap_or(0.0);
    let levels = field("riskLevelLimit").clamp(1.0, 200.0) as u32;
    let step = |level: u32| {
        let n = f64::from(level);
        let max = if level == 0 {
            num(m, "maxLeverage")
        } else {
            let margin = field("initialMarginRate") + n * field("riskIncrImr");
            // 1 / 0.05 must stay 20, not 19.
            Some((1.0 / margin + 1e-6).floor()).filter(|l| l.is_finite())
        };
        let volume = num(m, "riskBaseVol").map(|v| v + n * field("riskIncrVol"));
        let rate = num(m, "maintenanceMarginRate").map(|r| r + n * field("riskIncrMmr"));
        tier(coins(volume), max, rate)
    };
    (0..levels).filter_map(step).collect()
}

/// Contracts settled in USDT; the steps come in one answer per pair.
fn bitget(lists: &[Value], tiers: &[Value]) -> Result<Vec<Market>, Error> {
    let mut steps = by_name(
        rows(tiers, "/data", "data of the position tiers")?,
        "symbol",
        |r| {
            tier(
                num(r, "endUnit"),
                num(r, "leverage"),
                num(r, "keepMarginRate"),
            )
        },
    );
    let mut out = Vec::new();
    for m in rows(lists, "/data", "data of the contracts")? {
        if text(m, "symbolStatus") != "normal" {
            continue;
        }
        let (id, quote) = (text(m, "symbol"), text(m, "quoteCoin"));
        let kind = if text(m, "symbolType") == "delivery" {
            Kind::Dated
        } else {
            Kind::Perpetual
        };
        let names = Names {
            symbol: unified(text(m, "baseCoin"), quote, quote, None),
            id,
            kind,
        };
        let limits = (num(m, "minLever"), num(m, "maxLever"));
        push(
            &mut out,
            names,
            limits,
            Unit::Quote,
            steps.remove(id).unwrap_or_default(),
        );
    }
    Ok(out)
}

/// A step starts at `lowerBound` and ends where the next one starts; the last has no end. Tables
/// numbered by a leverage are not in the answer: they are one step with that leverage. A table that
/// is missing or cannot be read gives no steps, never a step without an end.
fn hyperliquid(lists: &[Value]) -> Result<Vec<Market>, Error> {
    let mut out = Vec::new();
    for page in lists {
        let mut tables: HashMap<i64, Vec<Tier>> = HashMap::new();
        for entry in page
            .get("marginTables")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let (Some(id), Some(list)) = (
                entry.get(0).and_then(Value::as_i64),
                entry.pointer("/1/marginTiers").and_then(Value::as_array),
            ) else {
                continue;
            };
            let step = |(i, t): (usize, &Value)| {
                let max = num(t, "maxLeverage")?;
                let up_to = match list.get(i + 1) {
                    Some(next) => Some(num(next, "lowerBound").filter(|b| *b > 0.0)?),
                    None => None,
                };
                Some(Tier {
                    up_to,
                    max_leverage: max,
                    maintenance_rate: half_margin(max),
                })
            };
            let tiers: Option<Vec<Tier>> = list.iter().enumerate().map(step).collect();
            tables.insert(id, tiers.unwrap_or_default());
        }
        for m in rows(std::slice::from_ref(page), "/universe", "universe")? {
            if m.get("isDelisted")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                continue;
            }
            let max = num(m, "maxLeverage");
            let table = m.get("marginTableId").and_then(Value::as_i64);
            let tiers = match (table, max) {
                (Some(id), _) if tables.contains_key(&id) => tables[&id].clone(),
                (Some(id), Some(max)) if id as f64 == max => vec![Tier {
                    up_to: None,
                    max_leverage: max,
                    maintenance_rate: half_margin(max),
                }],
                _ => Vec::new(),
            };
            let id = text(m, "name");
            let names = Names {
                symbol: unified(id, "USDC", "USDC", None),
                id,
                kind: Kind::Perpetual,
            };
            push(&mut out, names, (None, max), Unit::Quote, tiers);
        }
    }
    Ok(out)
}

/// Hyperliquid keeps half of the margin the maximum leverage asks for.
fn half_margin(max_leverage: f64) -> Option<f64> {
    (max_leverage > 0.0).then_some(0.5 / max_leverage)
}

/// Perpetuals are `btc_usdt`, dated futures `btc_usdt_260925`.
fn xt(lists: &[Value]) -> Result<Vec<Market>, Error> {
    let mut out = Vec::new();
    for m in rows(lists, "/result", "result")? {
        let id = text(m, "symbol");
        let list = m.get("leverageBrackets").and_then(Value::as_array);
        let brackets: Vec<&Value> = list.into_iter().flatten().collect();
        let parts: Vec<&str> = id.split('_').collect();
        let (&[base, quote] | &[base, quote, _]) = parts.as_slice() else {
            continue;
        };
        let day = parts.get(2).copied();
        let read = |b: &&Value| {
            tier(
                num(b, "maxNominalValue"),
                num(b, "maxLeverage"),
                num(b, "maintMarginRate"),
            )
        };
        let tiers: Vec<Tier> = brackets.iter().filter_map(read).collect();
        let min = brackets
            .iter()
            .filter_map(|b| num(b, "minLeverage"))
            .reduce(f64::min);
        let kind = if day.is_some() {
            Kind::Dated
        } else {
            Kind::Perpetual
        };
        let names = Names {
            symbol: unified(base, quote, quote, day),
            id,
            kind,
        };
        push(&mut out, names, (min, highest(&tiers)), Unit::Quote, tiers);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(yymmdd(0.0), None);
        assert_eq!(yymmdd(1_709_164_800_000.0).as_deref(), Some("240229"));
        assert_eq!(yymmdd(1_798_761_599_999.0).as_deref(), Some("261231"));
        assert_eq!(yymmdd(1_798_761_600_000.0).as_deref(), Some("270101"));
    }
}
