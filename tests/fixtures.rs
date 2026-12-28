//! Every parser against a real answer of its exchange, trimmed to a few pairs (`tests/fixtures`).

use leverage_tiers::{markets, Error, Exchange, Kind, Market, Rung, Unit};
use serde_json::Value;

fn load(name: &str) -> Vec<Market> {
    let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let exchange: Exchange = fixture["exchange"].as_str().unwrap().parse().unwrap();
    markets(
        exchange,
        fixture["lists"].as_array().unwrap(),
        fixture["tiers"].as_array().unwrap(),
    )
    .unwrap()
}

fn find<'a>(list: &'a [Market], symbol: &str) -> &'a Market {
    list.iter()
        .find(|m| m.symbol == symbol)
        .unwrap_or_else(|| panic!("{symbol} is missing"))
}

fn symbols(list: &[Market]) -> Vec<&str> {
    list.iter().map(|m| m.symbol.as_str()).collect()
}

/// The first steps as (limit, leverage).
fn steps(m: &Market, n: usize) -> Vec<(f64, f64)> {
    m.tiers
        .iter()
        .take(n)
        .map(|t| (t.up_to.unwrap(), t.max_leverage))
        .collect()
}

#[test]
fn binance_takes_the_maximum_from_the_steps() {
    let list = load("binance");
    // OMGUSDT is in the list too, but it is being settled.
    assert_eq!(
        symbols(&list),
        [
            "BTC/USDT:USDT",
            "BEAMX/USDT:USDT",
            "BTC/USDT:USDT-270326",
            "XAU/USDT:USDT"
        ]
    );
    let beam = find(&list, "BEAMX/USDT:USDT");
    assert_eq!(
        (beam.max_leverage, beam.unit, beam.id.as_str()),
        (50.0, Unit::Quote, "BEAMXUSDT")
    );
    assert_eq!(
        steps(beam, 5),
        [
            (5_000.0, 50.0),
            (10_000.0, 20.0),
            (20_000.0, 10.0),
            (50_000.0, 5.0),
            (250_000.0, 4.0)
        ]
    );
    assert_eq!(beam.tiers[0].maintenance_rate, Some(0.015));
    assert_eq!(find(&list, "BTC/USDT:USDT-270326").kind, Kind::Dated);
    // Gold trades without an end date.
    assert_eq!(find(&list, "XAU/USDT:USDT").kind, Kind::Perpetual);
}

#[test]
fn bybit_joins_all_pages() {
    let list = load("bybit");
    let beam = find(&list, "BEAM/USDT:USDT");
    assert_eq!((beam.max_leverage, beam.tiers.len()), (25.0, 30));
    assert_eq!(steps(beam, 2), [(5_000.0, 25.0), (25_000.0, 20.0)]);
    let dated = find(&list, "BTC/USDT:USDT-270101");
    assert_eq!((dated.kind, dated.tiers.len()), (Kind::Dated, 20));
    assert_eq!(find(&list, "1000BONK/USDC:USDC").tiers.len(), 10);
}

#[test]
fn okx_counts_contracts() {
    let list = load("okx");
    let pepe = find(&list, "PEPE/USDT:USDT");
    assert_eq!((pepe.unit, pepe.max_leverage), (Unit::Base, 50.0));
    // 3,000 contracts of 10,000,000 coins.
    assert_eq!(steps(pepe, 1), [(30_000_000_000.0, 50.0)]);
    let inverse = find(&list, "BTC/USD:BTC");
    assert_eq!(
        (inverse.unit, steps(inverse, 1)),
        (Unit::Quote, vec![(200_000.0, 100.0)])
    );

    let dated = load("okx-futures");
    assert_eq!(symbols(&dated), ["BTC/USD:BTC-270129"]);
    assert_eq!(steps(&dated[0], 1), [(1_200_000.0, 20.0)]);
}

#[test]
fn gate_reads_names_in_any_script() {
    let list = load("gate");
    let beam = find(&list, "BEAMX/USDT:USDT");
    assert_eq!((beam.max_leverage, beam.tiers.len()), (20.0, 17));
    assert_eq!(steps(beam, 1), [(5_000.0, 20.0)]);
    assert_eq!(find(&list, "龙虾/USDT:USDT").tiers.len(), 14);
    let no_steps = find(&list, "币安人生/USDT:USDT");
    assert_eq!(
        (
            no_steps.max_leverage,
            no_steps.max_leverage_for(100.0, None)
        ),
        (10.0, Err(Error::NoTiers))
    );
}

#[test]
fn mexc_reads_listed_and_computed_steps() {
    let list = load("mexc");
    let btc = find(&list, "BTC/USDT:USDT");
    assert_eq!(
        (btc.unit, steps(btc, 2)),
        (Unit::Base, vec![(12.0, 500.0), (31.0, 200.0)])
    );
    let zec = find(&list, "ZEC/USDT:USDT");
    assert_eq!(steps(zec, 5), [(3_000.0, 150.0)]);
    assert_eq!(find(&list, "BTC/USD:BTC").unit, Unit::Quote);
    // The exchange gives no size for this one.
    assert!(find(&list, "JEMSTOCK/USDT:USDT").tiers.is_empty());
}

#[test]
fn mexc_adds_equal_steps() {
    // No live pair has more than one such step now; the fields are the documented ones.
    let answer = serde_json::json!({ "data": [{
        "symbol": "A_USDT", "baseCoin": "A", "quoteCoin": "USDT", "settleCoin": "USDT", "state": 0,
        "contractSize": 10, "minLeverage": 1, "maxLeverage": 50, "riskLimitType": "BY_VOLUME",
        "riskLevelLimit": 3, "riskBaseVol": 1000, "riskIncrVol": 500, "riskIncrMmr": 0.01,
        "riskIncrImr": 0.015, "maintenanceMarginRate": 0.01, "initialMarginRate": 0.02
    }] });
    let list = markets(Exchange::Mexc, &[answer], &[]).unwrap();
    assert_eq!(
        steps(&list[0], 9),
        [(10_000.0, 50.0), (15_000.0, 28.0), (20_000.0, 20.0)]
    );
}

#[test]
fn bitget_reads_steps_of_a_pair() {
    let list = load("bitget");
    let beam = find(&list, "BEAM/USDT:USDT");
    assert_eq!(
        steps(beam, 4),
        [
            (5_000.0, 20.0),
            (10_000.0, 15.0),
            (50_000.0, 10.0),
            (100_000.0, 5.0)
        ]
    );
}

#[test]
fn hyperliquid_last_step_has_no_end() {
    let list = load("hyperliquid");
    // MATIC is delisted.
    assert_eq!(
        symbols(&list),
        ["BTC/USDC:USDC", "ATOM/USDC:USDC", "KPEPE/USDC:USDC"]
    );
    let btc = find(&list, "BTC/USDC:USDC");
    assert_eq!(btc.max_leverage_for(150_000_000.0, None), Ok(Some(40.0)));
    assert_eq!(btc.max_leverage_for(1e12, None), Ok(Some(20.0)));
    assert_eq!(btc.max_position_at(20.0, None), Ok(f64::INFINITY));
    assert_eq!(btc.tiers[0].maintenance_rate, Some(0.0125));
    // Table 5 is not in the answer: it is one step of 5x.
    assert_eq!(find(&list, "ATOM/USDC:USDC").tiers.len(), 1);
}

#[test]
fn hyperliquid_unreadable_table_is_not_unlimited() {
    let answer = |bound: Value, table: i64| {
        serde_json::json!({
            "universe": [{ "name": "A", "maxLeverage": 40, "marginTableId": table }],
            "marginTables": [[56, { "marginTiers": [
                { "lowerBound": "0.0", "maxLeverage": 40 },
                { "lowerBound": bound, "maxLeverage": 20 }
            ] }]]
        })
    };
    let read = |a: Value| markets(Exchange::Hyperliquid, &[a], &[]).unwrap().remove(0);
    assert_eq!(read(answer("150.0".into(), 56)).tiers.len(), 2);
    for broken in [answer(Value::Null, 56), answer("150.0".into(), 57)] {
        let m = read(broken);
        assert_eq!((m.max_leverage, m.tiers.len()), (40.0, 0));
    }
}

#[test]
fn xt_survives_a_wrong_step() {
    let list = load("xt");
    // The exchange has a step out of order: 70,000 at 15x, 30,000 at 14x, 90,000 at 13x.
    let hemi = find(&list, "HEMI/USDT:USDT");
    assert_eq!(hemi.max_leverage_for(30_000.0, None), Ok(Some(35.0)));
    assert_eq!(hemi.max_leverage_for(80_000.0, None), Ok(Some(13.0)));
    assert!(hemi
        .ladder(None)
        .unwrap()
        .iter()
        .all(|r| r.max_leverage != 14.0));
    assert_eq!(find(&list, "LTC/USDT:USDT-230331").kind, Kind::Dated);
}

#[test]
fn both_questions_agree_at_the_edge_of_a_step() {
    let list = load("binance");
    let beam = find(&list, "BEAMX/USDT:USDT");
    assert_eq!(beam.max_leverage_for(50_000.0, None), Ok(Some(5.0)));
    assert_eq!(beam.max_leverage_for(50_000.01, None), Ok(Some(4.0)));
    assert_eq!(beam.max_position_at(5.0, None), Ok(50_000.0));
    // Between two steps the higher one counts: 7x needs the 10x step.
    assert_eq!(beam.max_position_at(7.0, None), Ok(20_000.0));
    assert_eq!(beam.max_position_at(51.0, None), Ok(0.0));
    assert_eq!(beam.max_leverage_for(1e12, None), Ok(None));
}

#[test]
fn coins_need_a_price() {
    let list = load("okx");
    let pepe = find(&list, "PEPE/USDT:USDT");
    assert_eq!(
        pepe.max_leverage_for(1_000.0, None),
        Err(Error::PriceNeeded)
    );
    assert_eq!(
        pepe.max_leverage_for(1_000.0, Some(0.0)),
        Err(Error::BadNumber)
    );
    let limit = pepe.max_position_at(50.0, Some(0.00001)).unwrap();
    assert!((limit - 300_000.0).abs() < 1e-6);
    assert_eq!(
        pepe.max_leverage_for(299_000.0, Some(0.00001)),
        Ok(Some(50.0))
    );
    assert_eq!(
        pepe.max_leverage_for(301_000.0, Some(0.00001)),
        Ok(Some(40.0))
    );
}

#[test]
fn the_largest_position_fits_its_own_leverage() {
    for name in ["okx", "mexc", "binance", "gate"] {
        for m in load(name).iter().filter(|m| !m.tiers.is_empty()) {
            for price in [0.000_003_071, 0.1, 0.7, 1.1, 3.3, 187.13, 96_123.7] {
                for rung in m.ladder(Some(price)).unwrap() {
                    let fits = m
                        .max_leverage_for(rung.up_to.unwrap(), Some(price))
                        .unwrap();
                    assert_eq!(
                        fits,
                        Some(rung.max_leverage),
                        "{name} {} at {price}",
                        m.symbol
                    );
                }
            }
        }
    }
}

#[test]
fn bad_numbers_are_refused() {
    let list = load("binance");
    for value in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(list[0].max_leverage_for(value, None), Err(Error::BadNumber));
    }
}

#[test]
fn ladder_keeps_one_rung_per_leverage() {
    // Whatever the steps, the rungs fall in leverage and grow in size.
    for name in ["binance", "bybit", "gate", "bitget", "xt", "hyperliquid"] {
        for m in load(name).iter().filter(|m| !m.tiers.is_empty()) {
            let ladder = m.ladder(None).unwrap();
            assert_eq!(
                ladder[0].max_leverage, m.max_leverage,
                "{name} {}",
                m.symbol
            );
            for pair in ladder.windows(2) {
                let [a, b]: &[Rung; 2] = pair.try_into().unwrap();
                assert!(a.max_leverage > b.max_leverage, "{name} {}", m.symbol);
                assert!(
                    a.up_to.unwrap() < b.up_to.unwrap_or(f64::INFINITY),
                    "{name} {}",
                    m.symbol
                );
            }
        }
    }
}

#[test]
fn a_wrong_answer_is_an_error() {
    let refused = serde_json::json!({ "retCode": 10001, "result": {} });
    assert!(matches!(
        markets(Exchange::Bybit, std::slice::from_ref(&refused), &[]),
        Err(Error::Shape(_))
    ));
    assert!(matches!(
        markets(Exchange::Gate, &[refused], &[]),
        Err(Error::Shape(_))
    ));
    assert_eq!("kraken".parse::<Exchange>(), Err(Error::UnknownExchange));
}
