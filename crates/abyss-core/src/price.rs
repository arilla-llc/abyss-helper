//! Источники цен. Общий интерфейс [`PriceSource`] — чтобы позже подключить, например, Janice.
//! Кэш по дням лежит в SQLite (`Store::cached_prices`).
//!
//! Основной источник — [`JitaPrices`]: пачками через Fuzzwork aggregates (Jita 4-4, до 200 типов за
//! запрос), недостающее — одним запросом ESI `/markets/prices/`, и только если осталось ≤ 3 типов —
//! поштучно ордера ESI.

use crate::esi::{Esi, EsiError, JITA_44, THE_FORGE};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    /// ISK за единицу.
    pub unit: f64,
    /// Откуда цена: `jita_buy`, `jita_sell`, `esi_avg`, `esi_adjusted`, `sale`, `purchase`.
    pub source: &'static str,
}

pub trait PriceSource {
    /// Цены за единицу. Типы, для которых цены нет, в ответ не попадают.
    fn prices(&self, type_ids: &[i32]) -> Result<HashMap<i32, Price>, EsiError>;
}

/// ESI `/markets/prices/`: средняя цена по вселенной (или adjusted, если средней нет).
pub struct EsiAveragePrices<'a> {
    esi: &'a Esi<'a>,
    all: RefCell<Option<HashMap<i32, Price>>>,
}

impl<'a> EsiAveragePrices<'a> {
    pub fn new(esi: &'a Esi<'a>) -> Self {
        Self { esi, all: RefCell::new(None) }
    }
}

impl PriceSource for EsiAveragePrices<'_> {
    fn prices(&self, type_ids: &[i32]) -> Result<HashMap<i32, Price>, EsiError> {
        if self.all.borrow().is_none() {
            let mut m = HashMap::new();
            for p in self.esi.market_prices()? {
                let price = match (p.average_price, p.adjusted_price) {
                    (Some(a), _) if a > 0.0 => Price { unit: a, source: "esi_avg" },
                    (_, Some(a)) if a > 0.0 => Price { unit: a, source: "esi_adjusted" },
                    _ => continue,
                };
                m.insert(p.type_id, price);
            }
            *self.all.borrow_mut() = Some(m);
        }
        let all = self.all.borrow();
        let all = all.as_ref().expect("заполнено выше");
        Ok(type_ids.iter().filter_map(|t| all.get(t).map(|p| (*t, *p))).collect())
    }
}

/// Лучший buy-ордер на станции Jita 4-4 (The Forge). Если покупателей нет — средняя цена ESI.
pub struct JitaBuyPrices<'a> {
    esi: &'a Esi<'a>,
    fallback: EsiAveragePrices<'a>,
}

impl<'a> JitaBuyPrices<'a> {
    pub fn new(esi: &'a Esi<'a>) -> Self {
        Self { esi, fallback: EsiAveragePrices::new(esi) }
    }
}

/// Лучшая цена покупки в Jita 4-4 среди ордеров.
pub fn best_jita_buy(orders: &[crate::esi::MarketOrder]) -> Option<f64> {
    orders
        .iter()
        .filter(|o| o.is_buy_order && o.location_id == JITA_44)
        .map(|o| o.price)
        .fold(None, |m: Option<f64>, p| Some(m.map_or(p, |m| m.max(p))))
}

impl PriceSource for JitaBuyPrices<'_> {
    fn prices(&self, type_ids: &[i32]) -> Result<HashMap<i32, Price>, EsiError> {
        let mut out = HashMap::new();
        let mut missing = Vec::new();
        for &t in type_ids {
            match self.esi.buy_orders(THE_FORGE, t) {
                Ok(orders) => match best_jita_buy(&orders) {
                    Some(p) => {
                        out.insert(t, Price { unit: p, source: "jita_buy" });
                    }
                    None => missing.push(t),
                },
                Err(EsiError::NotFound) => missing.push(t),
                Err(e) => return Err(e),
            }
        }
        if !missing.is_empty() {
            out.extend(self.fallback.prices(&missing)?);
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------- Fuzzwork (пачками)

pub const FUZZWORK_URL: &str = "https://market.fuzzwork.co.uk/aggregates/";
/// Типов в одном запросе к Fuzzwork.
pub const FUZZWORK_CHUNK: usize = 200;
/// Поштучные ордера ESI — только если без цены осталось не больше стольких типов.
const ORDERS_FALLBACK_MAX: usize = 3;

/// Число из ответа Fuzzwork: там строки ("123.45"), но на всякий случай и числа.
fn num(v: Option<&serde_json::Value>) -> Option<f64> {
    match v? {
        serde_json::Value::String(s) => s.parse().ok(),
        serde_json::Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

/// Разобрать ответ Fuzzwork aggregates: buy.max, иначе sell.min.
pub fn parse_fuzzwork(body: &str) -> Result<HashMap<i32, Price>, EsiError> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| EsiError::Parse(format!("fuzzwork: {e}")))?;
    let obj = v.as_object().ok_or_else(|| EsiError::Parse("fuzzwork: не объект".into()))?;
    let mut out = HashMap::new();
    for (k, x) in obj {
        let Ok(t) = k.parse::<i32>() else { continue };
        let buy = num(x.get("buy").and_then(|b| b.get("max"))).filter(|p| *p > 0.0);
        let sell = num(x.get("sell").and_then(|b| b.get("min"))).filter(|p| *p > 0.0);
        if let Some(p) = buy {
            out.insert(t, Price { unit: p, source: "jita_buy" });
        } else if let Some(p) = sell {
            out.insert(t, Price { unit: p, source: "jita_sell" });
        }
    }
    Ok(out)
}

/// Цены Jita 4-4 пачками через Fuzzwork.
pub struct FuzzworkPrices<'a> {
    esi: &'a Esi<'a>,
}

impl<'a> FuzzworkPrices<'a> {
    pub fn new(esi: &'a Esi<'a>) -> Self {
        Self { esi }
    }
}

impl PriceSource for FuzzworkPrices<'_> {
    fn prices(&self, type_ids: &[i32]) -> Result<HashMap<i32, Price>, EsiError> {
        let mut out = HashMap::new();
        for chunk in type_ids.chunks(FUZZWORK_CHUNK) {
            let ids: Vec<String> = chunk.iter().map(|t| t.to_string()).collect();
            let url = format!("{FUZZWORK_URL}?station={JITA_44}&types={}", ids.join(","));
            let r = self.esi.get_external(&url)?;
            if !(200..300).contains(&r.status) {
                return Err(if r.status >= 500 { EsiError::Server(r.status) } else { EsiError::Network(format!("fuzzwork HTTP {}", r.status)) });
            }
            out.extend(parse_fuzzwork(&r.body)?);
        }
        Ok(out)
    }
}

/// Основной источник: Fuzzwork → ESI `/markets/prices/` → (≤ 3 типа) ордера ESI поштучно.
/// Fuzzwork недоступен — не ошибка: берём средние ESI.
pub struct JitaPrices<'a> {
    fuzz: FuzzworkPrices<'a>,
    avg: EsiAveragePrices<'a>,
    esi: &'a Esi<'a>,
}

impl<'a> JitaPrices<'a> {
    pub fn new(esi: &'a Esi<'a>) -> Self {
        Self { fuzz: FuzzworkPrices::new(esi), avg: EsiAveragePrices::new(esi), esi }
    }
}

impl PriceSource for JitaPrices<'_> {
    fn prices(&self, type_ids: &[i32]) -> Result<HashMap<i32, Price>, EsiError> {
        if type_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let mut out = match self.fuzz.prices(type_ids) {
            Ok(m) => m,
            Err(e @ EsiError::Parse(_)) | Err(e @ EsiError::Network(_)) | Err(e @ EsiError::Server(_)) => {
                eprintln!("цены: {e} — беру средние ESI");
                HashMap::new()
            }
            Err(e) => return Err(e),
        };
        let missing: Vec<i32> = type_ids.iter().copied().filter(|t| !out.contains_key(t)).collect();
        if missing.is_empty() {
            return Ok(out);
        }
        out.extend(self.avg.prices(&missing)?);
        let missing: Vec<i32> = missing.into_iter().filter(|t| !out.contains_key(t)).collect();
        if !missing.is_empty() && missing.len() <= ORDERS_FALLBACK_MAX {
            for t in missing {
                match self.esi.buy_orders(THE_FORGE, t) {
                    Ok(o) => {
                        if let Some(p) = best_jita_buy(&o) {
                            out.insert(t, Price { unit: p, source: "jita_buy" });
                        }
                    }
                    Err(EsiError::NotFound) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzwork_buy_then_sell() {
        let body = r#"{"48121":{"buy":{"max":"100000.5"},"sell":{"min":"120000"}},
                       "47408":{"buy":{"max":"0"},"sell":{"min":"3000000"}},
                       "1":{"buy":{"max":"0"},"sell":{"min":"0"}}}"#;
        let m = parse_fuzzwork(body).unwrap();
        assert_eq!(m[&48121], Price { unit: 100000.5, source: "jita_buy" });
        assert_eq!(m[&47408], Price { unit: 3_000_000.0, source: "jita_sell" });
        assert!(!m.contains_key(&1));
    }
}
