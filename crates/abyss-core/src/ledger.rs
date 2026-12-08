//! Таблицы учёта лута (ESI) в той же базе SQLite: справочник типов, снимки ассетов, сделки,
//! события лута, кэш цен, killmail-ы — и отчёт о профите по дням.

use crate::esi::{EsiError, WalletTx};
use crate::model::*;
use crate::price::{Price, PriceSource};
use crate::profit::{AssetSnapshot, HistEvent, Pending, TypeRow};
use crate::store::Store;
use chrono::{Duration, NaiveDateTime};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeMap, HashMap};

fn e(x: rusqlite::Error) -> String {
    x.to_string()
}

pub(crate) fn init(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS esi_groups (
           group_id INTEGER PRIMARY KEY, name TEXT NOT NULL, category_id INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS esi_types (
           type_id INTEGER PRIMARY KEY, name TEXT NOT NULL, group_id INTEGER NOT NULL,
           group_name TEXT NOT NULL, category_id INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS esi_snapshots (
           char_id INTEGER PRIMARY KEY, taken_at TEXT NOT NULL, json TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS wallet_tx (
           transaction_id INTEGER PRIMARY KEY, char_id INTEGER NOT NULL, date TEXT NOT NULL,
           type_id INTEGER NOT NULL, quantity INTEGER NOT NULL, unit_price REAL NOT NULL,
           is_buy INTEGER NOT NULL, consumed INTEGER NOT NULL DEFAULT 0);
         CREATE INDEX IF NOT EXISTS wallet_tx_char ON wallet_tx(char_id, consumed, date);
         -- run_id: привязка к забегу (по Ctrl+C трюма) — позже; пока NULL
         CREATE TABLE IF NOT EXISTS loot_events (
           id INTEGER PRIMARY KEY AUTOINCREMENT, char_id INTEGER NOT NULL, at TEXT NOT NULL,
           kind TEXT NOT NULL, type_id INTEGER NOT NULL, qty INTEGER NOT NULL,
           unit_price REAL, isk REAL, price_source TEXT, run_id TEXT);
         CREATE INDEX IF NOT EXISTS loot_events_at ON loot_events(at);
         CREATE TABLE IF NOT EXISTS prices (
           type_id INTEGER NOT NULL, day TEXT NOT NULL, price REAL NOT NULL, source TEXT NOT NULL,
           PRIMARY KEY(type_id, day));
         CREATE TABLE IF NOT EXISTS killmails (
           killmail_id INTEGER PRIMARY KEY, char_id INTEGER NOT NULL, time TEXT NOT NULL, victim INTEGER NOT NULL);
         -- первое подключение персонажа: точка отсчёта, загруженная история, склад на тот момент
         CREATE TABLE IF NOT EXISTS esi_history (
           char_id INTEGER PRIMARY KEY, json TEXT NOT NULL);
         -- лут на складе по последнему снимку
         CREATE TABLE IF NOT EXISTS esi_stock (
           char_id INTEGER PRIMARY KEY, at TEXT NOT NULL, json TEXT NOT NULL);",
    )
    .map_err(e)?;
    // события «по истории продаж»: source = 'history', tx_id — сделка (дедуп)
    let cols: Vec<String> = db
        .prepare("PRAGMA table_info(loot_events)")
        .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(1)).map(|it| it.flatten().collect()))
        .map_err(e)?;
    if !cols.iter().any(|c| c == "source") {
        db.execute_batch("ALTER TABLE loot_events ADD COLUMN source TEXT NOT NULL DEFAULT 'exact';").map_err(e)?;
    }
    if !cols.iter().any(|c| c == "tx_id") {
        db.execute_batch("ALTER TABLE loot_events ADD COLUMN tx_id INTEGER;").map_err(e)?;
    }
    db.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS loot_events_tx ON loot_events(tx_id) WHERE tx_id IS NOT NULL;")
        .map_err(e)
}

/// ESI-время сделки → наш формат UTC `YYYY-MM-DDTHH:MM:SS`.
fn norm_time(s: &str) -> String {
    crate::esi::parse_esi_time(s)
        .map(|t| t.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_else(|| s.trim_end_matches('Z').chars().take(19).collect())
}

fn static_source(s: &str) -> &'static str {
    match s {
        "jita_buy" => "jita_buy",
        "jita_sell" => "jita_sell",
        "esi_avg" => "esi_avg",
        "esi_adjusted" => "esi_adjusted",
        "sale" => "sale",
        "purchase" => "purchase",
        _ => "cache",
    }
}

/// Доход/расход за день (внутренний итог).
#[derive(Debug, Default, Clone)]
pub(crate) struct DayIsk {
    pub isk_in: f64,
    pub isk_out: f64,
    /// Оценка «до подключения» в итоге дня (не входит в ISK/ч).
    pub estimate: f64,
}

impl DayIsk {
    pub fn net(&self) -> f64 {
        self.isk_in - self.isk_out
    }
    /// Итог дня только по точному учёту — для ISK/ч.
    pub fn exact(&self) -> f64 {
        self.net() - self.estimate
    }
}

pub(crate) struct EventRow {
    pub char_id: u64,
    pub source: String,
    pub at: String,
    pub kind: String,
    pub type_id: i32,
    pub name: Option<String>,
    pub qty: i64,
    pub isk: Option<f64>,
}

impl Store {
    // ---------------------------------------------------------------- справочник

    pub fn type_row(&self, id: i32) -> Option<TypeRow> {
        self.db
            .query_row(
                "SELECT type_id, name, group_id, group_name, category_id FROM esi_types WHERE type_id=?1",
                [id],
                |r| Ok(TypeRow { type_id: r.get(0)?, name: r.get(1)?, group_id: r.get(2)?, group_name: r.get(3)?, category_id: r.get(4)? }),
            )
            .ok()
    }

    pub fn save_type(&self, t: &TypeRow) -> Result<(), String> {
        self.db
            .execute(
                "INSERT OR REPLACE INTO esi_types(type_id,name,group_id,group_name,category_id) VALUES(?1,?2,?3,?4,?5)",
                params![t.type_id, t.name, t.group_id, t.group_name, t.category_id],
            )
            .map(|_| ())
            .map_err(e)
    }

    pub fn group(&self, id: i32) -> Option<(String, i32)> {
        self.db
            .query_row("SELECT name, category_id FROM esi_groups WHERE group_id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .ok()
    }

    pub fn save_group(&self, id: i32, name: &str, category_id: i32) -> Result<(), String> {
        self.db
            .execute("INSERT OR REPLACE INTO esi_groups(group_id,name,category_id) VALUES(?1,?2,?3)", params![id, name, category_id])
            .map(|_| ())
            .map_err(e)
    }

    // ---------------------------------------------------------------- снимки и сделки

    pub fn load_snapshot(&self, char_id: u64) -> Option<AssetSnapshot> {
        let j: String = self
            .db
            .query_row("SELECT json FROM esi_snapshots WHERE char_id=?1", [char_id as i64], |r| r.get(0))
            .ok()?;
        serde_json::from_str(&j).ok()
    }

    pub fn save_snapshot(&self, char_id: u64, s: &AssetSnapshot) -> Result<(), String> {
        let j = serde_json::to_string(s).map_err(|x| x.to_string())?;
        self.db
            .execute(
                "INSERT OR REPLACE INTO esi_snapshots(char_id,taken_at,json) VALUES(?1,?2,?3)",
                params![char_id as i64, s.taken_at, j],
            )
            .map(|_| ())
            .map_err(e)
    }

    /// Новые сделки (повторы по `transaction_id` игнорируются).
    pub fn insert_wallet_tx(&self, char_id: u64, txs: &[WalletTx]) -> Result<(), String> {
        let mut st = self
            .db
            .prepare(
                "INSERT OR IGNORE INTO wallet_tx(transaction_id,char_id,date,type_id,quantity,unit_price,is_buy)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)",
            )
            .map_err(e)?;
        for t in txs {
            st.execute(params![
                t.transaction_id as i64,
                char_id as i64,
                norm_time(&t.date),
                t.type_id,
                t.quantity,
                t.unit_price,
                t.is_buy as i64
            ])
            .map_err(e)?;
        }
        Ok(())
    }

    /// Ещё не учтённые сделки не позже `until`.
    pub fn unconsumed_tx(&self, char_id: u64, until: &str) -> Vec<WalletTx> {
        let Ok(mut st) = self.db.prepare(
            "SELECT transaction_id,date,type_id,quantity,unit_price,is_buy FROM wallet_tx
             WHERE char_id=?1 AND consumed=0 AND date<=?2 ORDER BY date",
        ) else {
            return vec![];
        };
        st.query_map(params![char_id as i64, until], |r| {
            Ok(WalletTx {
                transaction_id: r.get::<_, i64>(0)? as u64,
                date: r.get(1)?,
                type_id: r.get(2)?,
                quantity: r.get(3)?,
                unit_price: r.get(4)?,
                is_buy: r.get::<_, i64>(5)? != 0,
            })
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    }

    pub fn consume_tx(&self, char_id: u64, until: &str) -> Result<(), String> {
        self.db
            .execute("UPDATE wallet_tx SET consumed=1 WHERE char_id=?1 AND consumed=0 AND date<=?2", params![char_id as i64, until])
            .map(|_| ())
            .map_err(e)
    }

    /// Последняя цена покупки каждого типа с `since`.
    pub fn last_buy_prices(&self, char_id: u64, since: &str) -> HashMap<i32, f64> {
        let Ok(mut st) = self.db.prepare(
            "SELECT type_id, unit_price FROM wallet_tx WHERE char_id=?1 AND is_buy=1 AND date>=?2 ORDER BY date",
        ) else {
            return HashMap::new();
        };
        st.query_map(params![char_id as i64, since], |r| Ok((r.get::<_, i32>(0)?, r.get::<_, f64>(1)?)))
            .map(|it| it.flatten().collect())
            .unwrap_or_default()
    }

    // ---------------------------------------------------------------- цены

    /// Цены на день `day` (UTC `YYYY-MM-DD`): из кэша, недостающие — из источника (и в кэш).
    pub fn cached_prices(&self, src: &dyn PriceSource, day: &str, ids: &[i32]) -> Result<HashMap<i32, Price>, EsiError> {
        let mut out = HashMap::new();
        let mut missing = Vec::new();
        for &id in ids {
            let row: Option<(f64, String)> = self
                .db
                .query_row("SELECT price, source FROM prices WHERE type_id=?1 AND day=?2", params![id, day], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
                .map_err(|x| EsiError::Parse(x.to_string()))?;
            match row {
                Some((p, s)) => {
                    out.insert(id, Price { unit: p, source: static_source(&s) });
                }
                None => missing.push(id),
            }
        }
        if !missing.is_empty() {
            for (id, p) in src.prices(&missing)? {
                self.db
                    .execute("INSERT OR REPLACE INTO prices(type_id,day,price,source) VALUES(?1,?2,?3,?4)", params![id, day, p.unit, p.source])
                    .map_err(|x| EsiError::Parse(x.to_string()))?;
                out.insert(id, p);
            }
        }
        Ok(out)
    }

    // ---------------------------------------------------------------- события лута

    pub fn insert_loot_events(&self, char_id: u64, events: &[(Pending, Option<Price>)]) -> Result<(), String> {
        let mut st = self
            .db
            .prepare(
                "INSERT INTO loot_events(char_id,at,kind,type_id,qty,unit_price,isk,price_source,run_id)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,NULL)",
            )
            .map_err(e)?;
        for (p, price) in events {
            st.execute(params![
                char_id as i64,
                p.at,
                p.kind.as_str(),
                p.type_id,
                p.qty,
                price.map(|x| x.unit),
                price.map(|x| x.unit * p.qty as f64),
                price.map(|x| x.source),
            ])
            .map_err(e)?;
        }
        Ok(())
    }

    /// События «по истории продаж» (до точки отсчёта). Повтор сделки (`tx_id`) игнорируется.
    /// Возвращает, сколько событий добавлено.
    pub fn insert_history_events(&self, char_id: u64, events: &[HistEvent]) -> Result<usize, String> {
        let mut st = self
            .db
            .prepare(
                "INSERT OR IGNORE INTO loot_events(char_id,at,kind,type_id,qty,unit_price,isk,price_source,run_id,source,tx_id)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,NULL,'history',?9)",
            )
            .map_err(e)?;
        let mut n = 0;
        for h in events {
            n += st
                .execute(params![
                    char_id as i64,
                    h.at,
                    h.kind.as_str(),
                    h.type_id,
                    h.qty,
                    h.unit_price,
                    h.unit_price * h.qty as f64,
                    if h.kind == crate::profit::EventKind::Burn { "purchase" } else { "sale" },
                    h.tx_id as i64,
                ])
                .map_err(e)?;
        }
        Ok(n)
    }

    /// Сделки персонажа не позже `until` (вся загруженная история, учтённые тоже).
    pub fn wallet_tx_until(&self, char_id: u64, until: &str) -> Vec<WalletTx> {
        let Ok(mut st) = self.db.prepare(
            "SELECT transaction_id,date,type_id,quantity,unit_price,is_buy FROM wallet_tx
             WHERE char_id=?1 AND date<=?2 ORDER BY date, transaction_id",
        ) else {
            return vec![];
        };
        st.query_map(params![char_id as i64, until], |r| {
            Ok(WalletTx {
                transaction_id: r.get::<_, i64>(0)? as u64,
                date: r.get(1)?,
                type_id: r.get(2)?,
                quantity: r.get(3)?,
                unit_price: r.get(4)?,
                is_buy: r.get::<_, i64>(5)? != 0,
            })
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    }

    /// Сделки персонажа после `after` (по возрастанию).
    pub(crate) fn wallet_tx_after(&self, char_id: u64, after: &str) -> Vec<WalletTx> {
        let Ok(mut st) = self.db.prepare(
            "SELECT transaction_id,date,type_id,quantity,unit_price,is_buy FROM wallet_tx
             WHERE char_id=?1 AND date>?2 ORDER BY date, transaction_id",
        ) else {
            return vec![];
        };
        st.query_map(params![char_id as i64, after], |r| {
            Ok(WalletTx {
                transaction_id: r.get::<_, i64>(0)? as u64,
                date: r.get(1)?,
                type_id: r.get(2)?,
                quantity: r.get(3)?,
                unit_price: r.get(4)?,
                is_buy: r.get::<_, i64>(5)? != 0,
            })
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    }

    /// Покупки персонажа(ей): (char_id, дата UTC, type_id, кол-во, цена).
    pub(crate) fn wallet_buys(&self, char_id: Option<u64>) -> Vec<(u64, String, i32, i64, f64)> {
        let Ok(mut st) = self.db.prepare("SELECT char_id,date,type_id,quantity,unit_price FROM wallet_tx WHERE is_buy=1 ORDER BY date") else {
            return vec![];
        };
        st.query_map([], |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .map(|it| it.flatten().filter(|x: &(u64, String, i32, i64, f64)| char_id.is_none_or(|c| c == x.0)).collect())
            .unwrap_or_default()
    }

    // ---------------------------------------------------------------- история и склад

    /// Забыть снимок ассетов персонажа: следующая синхронизация станет новой точкой отсчёта.
    /// История продаж при этом не задваивается (см. `profit::sync_character`).
    pub fn reset_snapshot(&self, char_id: u64) -> Result<(), String> {
        self.db.execute("DELETE FROM esi_snapshots WHERE char_id=?1", [char_id as i64]).map(|_| ()).map_err(e)
    }

    pub fn history_info(&self, char_id: u64) -> Option<HistoryInfo> {
        let j: String = self
            .db
            .query_row("SELECT json FROM esi_history WHERE char_id=?1", [char_id as i64], |r| r.get(0))
            .ok()?;
        serde_json::from_str(&j).ok()
    }

    pub fn save_history_info(&self, char_id: u64, h: &HistoryInfo) -> Result<(), String> {
        let j = serde_json::to_string(h).map_err(|x| x.to_string())?;
        self.db
            .execute("INSERT OR REPLACE INTO esi_history(char_id,json) VALUES(?1,?2)", params![char_id as i64, j])
            .map(|_| ())
            .map_err(e)
    }

    pub fn stock(&self, char_id: u64) -> Option<Stock> {
        let j: String = self
            .db
            .query_row("SELECT json FROM esi_stock WHERE char_id=?1", [char_id as i64], |r| r.get(0))
            .ok()?;
        serde_json::from_str(&j).ok()
    }

    pub fn save_stock(&self, char_id: u64, s: &Stock) -> Result<(), String> {
        let j = serde_json::to_string(s).map_err(|x| x.to_string())?;
        self.db
            .execute("INSERT OR REPLACE INTO esi_stock(char_id,at,json) VALUES(?1,?2,?3)", params![char_id as i64, s.at, j])
            .map(|_| ())
            .map_err(e)
    }

    pub(crate) fn all_ids(&self, table: &str) -> Vec<u64> {
        let Ok(mut st) = self.db.prepare(&format!("SELECT char_id FROM {table}")) else { return vec![] };
        st.query_map([], |r| r.get::<_, i64>(0)).map(|it| it.flatten().map(|x| x as u64).collect()).unwrap_or_default()
    }

    /// Склад одного персонажа или сумма по всем.
    pub(crate) fn stock_of(&self, char_id: Option<u64>) -> Option<Stock> {
        let ids = match char_id {
            Some(c) => vec![c],
            None => self.all_ids("esi_stock"),
        };
        let all: Vec<Stock> = ids.into_iter().filter_map(|c| self.stock(c)).collect();
        if all.len() <= 1 {
            return all.into_iter().next();
        }
        let mut out = Stock::default();
        let mut items: BTreeMap<i32, StockItem> = BTreeMap::new();
        let mut fils: BTreeMap<i32, StockFilament> = BTreeMap::new();
        for s in all {
            out.at = out.at.max(s.at);
            out.isk += s.isk;
            out.mutated += s.mutated;
            out.unpriced += s.unpriced;
            for i in s.items {
                let x = items.entry(i.type_id).or_insert_with(|| StockItem { qty: 0, isk: None, ..i.clone() });
                x.qty += i.qty;
                if let Some(v) = i.isk {
                    x.isk = Some(x.isk.unwrap_or(0.0) + v);
                }
            }
            for f in s.filaments {
                fils.entry(f.type_id).or_insert_with(|| StockFilament { qty: 0, ..f.clone() }).qty += f.qty;
            }
        }
        out.items = items.into_values().collect();
        out.filaments = fils.into_values().collect();
        crate::profit::sort_stock(&mut out);
        Some(out)
    }

    pub(crate) fn events_since(&self, char_id: Option<u64>, since_utc: &str) -> Vec<EventRow> {
        let Ok(mut st) = self.db.prepare(
            "SELECT e.char_id, e.at, e.kind, e.type_id, t.name, e.qty, e.isk, e.source
             FROM loot_events e LEFT JOIN esi_types t ON t.type_id = e.type_id
             WHERE e.at >= ?1 ORDER BY e.at",
        ) else {
            return vec![];
        };
        let rows = st.query_map([since_utc], |r| {
            Ok(EventRow {
                char_id: r.get::<_, i64>(0)? as u64,
                source: r.get(7)?,
                at: r.get(1)?,
                kind: r.get(2)?,
                type_id: r.get(3)?,
                name: r.get(4)?,
                qty: r.get(5)?,
                isk: r.get(6)?,
            })
        });
        rows.map(|it| it.flatten().filter(|x| char_id.is_none_or(|c| c == x.char_id)).collect()).unwrap_or_default()
    }

    // ---------------------------------------------------------------- killmail-ы и забеги

    pub fn killmail_known(&self, id: u64) -> bool {
        self.db
            .query_row("SELECT 1 FROM killmails WHERE killmail_id=?1", [id as i64], |_| Ok(()))
            .is_ok()
    }

    pub fn save_killmail(&self, id: u64, char_id: u64, time: &str, victim: bool) -> Result<(), String> {
        self.db
            .execute(
                "INSERT OR IGNORE INTO killmails(killmail_id,char_id,time,victim) VALUES(?1,?2,?3,?4)",
                params![id as i64, char_id as i64, time, victim as i64],
            )
            .map(|_| ())
            .map_err(e)
    }

    pub(crate) fn update_run(&self, r: &RunSummary) -> Result<(), String> {
        let j = serde_json::to_string(r).map_err(|x| x.to_string())?;
        self.db
            .execute("UPDATE runs SET status=?2, json=?3 WHERE id=?1", params![r.id, r.status, j])
            .map(|_| ())
            .map_err(e)
    }

    /// Забег персонажа, во время которого случилась гибель `t`, — пометить `lost`.
    pub fn mark_run_lost(&self, char_id: u64, t: NaiveDateTime) -> bool {
        let ts = t.format("%Y-%m-%dT%H:%M:%S").to_string();
        let from = (t - Duration::minutes(25)).format("%Y-%m-%dT%H:%M:%S").to_string();
        let runs = self.all_runs(Some(char_id));
        let hit = runs.into_iter().rev().find(|r| {
            let end = r.ended_at.clone().unwrap_or_else(|| {
                let start = NaiveDateTime::parse_from_str(&r.started_at, "%Y-%m-%dT%H:%M:%S").unwrap_or(t);
                (start + Duration::seconds(crate::tracker::RUN_LIMIT_S + 60)).format("%Y-%m-%dT%H:%M:%S").to_string()
            });
            r.started_at >= from && r.started_at <= ts && ts <= end
        });
        match hit {
            Some(mut r) if r.status != "lost" => {
                r.status = "lost".into();
                self.update_run(&r).is_ok()
            }
            _ => false,
        }
    }

    /// Корабль для уже сохранённого забега.
    pub fn set_run_ship(&self, run_id: &str, ship: (i32, String)) -> Result<bool, String> {
        let j: Option<String> = self
            .db
            .query_row("SELECT json FROM runs WHERE id=?1", [run_id], |r| r.get(0))
            .optional()
            .map_err(e)?;
        let Some(mut r) = j.and_then(|j| serde_json::from_str::<RunSummary>(&j).ok()) else { return Ok(false) };
        r.ship_type_id = Some(ship.0);
        r.ship_name = Some(ship.1);
        self.update_run(&r)?;
        Ok(true)
    }
}
