//! Состояние персонажей: вход/выход из абисса, комнаты, спавны, прогноз.

use crate::model::*;
use crate::parse::{self, Combat, Event, EventKind};
use crate::tiers;
use chrono::{NaiveDateTime, Utc};
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

/// Лимит абисса.
pub const RUN_LIMIT_S: i64 = 20 * 60;
/// Пауза в бою, после которой новые враги могут означать новую комнату.
const ROOM_GAP_S: i64 = 12;
/// Без лута кэша — нужна пауза подлиннее.
const ROOM_GAP_NO_LOOT_S: i64 = 25;
/// Комната не бывает короче (варп между комнатами + бой): раньше новую не начинаем —
/// иначе вторая волна/подкрепление в той же комнате выглядит как «следующая комната».
const MIN_ROOM_S: i64 = 75;
/// Средняя комната, если истории нет.
const DEFAULT_ROOM_S: f64 = 220.0;
/// Сколько комнат тира нужно, чтобы прогноз брал средние этого тира, а не общие.
const MIN_TIER_ROOMS: u32 = 3;
/// Живой забег без тира наследует тир последнего забега персонажа, если тот был не раньше.
const RECENT_TIER_S: i64 = 2 * 3600;
/// Свои окна, вошедшие в абисс в пределах стольких секунд (из одной системы), — групповой забег.
pub const GROUP_START_S: i64 = 90;
/// Чат флота открыт/активен не раньше стольких секунд до входа — забег во флоте.
const FLEET_BEFORE_S: i64 = 30 * 60;

pub fn now_utc() -> NaiveDateTime {
    Utc::now().naive_utc()
}

fn iso(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

pub fn run_id(char_id: u64, start: NaiveDateTime) -> String {
    Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("eve-abyss:{char_id}:{}", iso(start)).as_bytes()).to_string()
}

#[derive(Default, Clone)]
struct EnemyAcc {
    family: String,
    hits_out: u32,
    hits_in: u32,
    dmg_out: u64,
    dmg_in: u64,
    neut_gj: u64,
    scrams: u32,
}

impl EnemyAcc {
    fn live(&self, name: &str) -> EnemyLive {
        EnemyLive {
            name: name.to_string(),
            family: self.family.clone(),
            hits_out: self.hits_out,
            hits_in: self.hits_in,
            dmg_out: self.dmg_out,
            dmg_in: self.dmg_in,
            neut_gj: self.neut_gj,
            scrams: self.scrams,
            abilities: Vec::new(),
        }
    }
}

/// Что произошло в бою с кораблём (для комнат и пересборки).
#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Out(u64),
    In(u64),
    Miss,
    Neut(u64),
    Scram,
}

/// Сколько секунд комнаты показывать «возможно».
const MAYBE_ROOM_S: i64 = 150;

#[derive(Clone)]
struct RoomAcc {
    start: NaiveDateTime,
    enemies: BTreeMap<String, EnemyAcc>,
    dmg_out: u64,
    dmg_in: u64,
    looted: bool,
    fight_started: bool,
}

impl RoomAcc {
    fn new(start: NaiveDateTime) -> Self {
        Self { start, enemies: BTreeMap::new(), dmg_out: 0, dmg_in: 0, looted: false, fight_started: false }
    }

    fn apply(&mut self, who: &str, hit: Hit) {
        self.fight_started = true;
        let e = self.enemies.entry(who.to_string()).or_insert_with(|| EnemyAcc { family: parse::family_of(who), ..Default::default() });
        match hit {
            Hit::Out(d) => {
                e.hits_out += 1;
                e.dmg_out += d;
                self.dmg_out += d;
            }
            Hit::In(d) => {
                e.hits_in += 1;
                e.dmg_in += d;
                self.dmg_in += d;
            }
            Hit::Miss => e.hits_in += 1,
            Hit::Neut(gj) => {
                e.hits_in += 1;
                e.neut_gj += gj;
            }
            Hit::Scram => {
                e.hits_in += 1;
                e.scrams += 1;
            }
        }
    }

    /// Угрозы комнаты: из журнала (нейт, скрам, урон по нам) и, если `with_ref`, по справочнику.
    fn threats(&self, with_ref: bool) -> Vec<RoomThreat> {
        use crate::npc_ref as nr;
        let mut out: Vec<RoomThreat> = Vec::new();
        let mob = |n: &str, count: Option<u32>, amount: Option<f64>| ThreatMob { name: n.to_string(), count, amount };
        // нейт (журнал)
        let mut neut: Vec<(&String, &EnemyAcc)> = self.enemies.iter().filter(|(_, e)| e.neut_gj > 0).collect();
        neut.sort_by(|a, b| b.1.neut_gj.cmp(&a.1.neut_gj).then(a.0.cmp(b.0)));
        if !neut.is_empty() {
            let mobs = neut.iter().map(|(n, e)| mob(n, None, Some(e.neut_gj as f64))).collect();
            out.push(RoomThreat { kind: nr::NEUT.into(), source: "log".into(), mobs });
        }
        // скрам (журнал)
        let mut scr: Vec<(&String, &EnemyAcc)> = self.enemies.iter().filter(|(_, e)| e.scrams > 0).collect();
        scr.sort_by(|a, b| b.1.scrams.cmp(&a.1.scrams).then(a.0.cmp(b.0)));
        if !scr.is_empty() {
            let mobs = scr.iter().map(|(n, e)| mob(n, None, Some(e.scrams as f64))).collect();
            out.push(RoomThreat { kind: nr::SCRAM.into(), source: "log".into(), mobs });
        }
        // по справочнику — то, чего журнал не показал
        if with_ref {
            for kind in nr::PRIORITY {
                let logged: Vec<&str> =
                    out.iter().filter(|t| t.kind == *kind).flat_map(|t| t.mobs.iter().map(|m| m.name.as_str())).collect();
                let mobs: Vec<ThreatMob> = self
                    .enemies
                    .keys()
                    .filter(|n| nr::abilities(n).contains(kind) && !logged.contains(&n.as_str()))
                    .map(|n| mob(n, None, None))
                    .collect();
                if !mobs.is_empty() {
                    out.push(RoomThreat { kind: kind.to_string(), source: "ref".into(), mobs });
                }
            }
        }
        // урон по нам (журнал): двое самых больных
        let mut dps: Vec<(&String, &EnemyAcc)> = self.enemies.iter().filter(|(_, e)| e.dmg_in > 0).collect();
        dps.sort_by(|a, b| b.1.dmg_in.cmp(&a.1.dmg_in).then(a.0.cmp(b.0)));
        if !dps.is_empty() {
            let mobs = dps.iter().take(2).map(|(n, e)| mob(n, None, Some(e.dmg_in as f64))).collect();
            out.push(RoomThreat { kind: nr::DPS.into(), source: "log".into(), mobs });
        }
        out.sort_by_key(|t| (nr::priority(&t.kind), t.source != "log"));
        out
    }

    /// Враги комнаты для выдачи (по числу попаданий).
    fn enemy_list(&self, with_ref: bool) -> Vec<EnemyLive> {
        let mut v: Vec<EnemyLive> = self
            .enemies
            .iter()
            .map(|(n, e)| {
                let mut x = e.live(n);
                if with_ref {
                    x.abilities = crate::npc_ref::abilities(n).iter().map(|s| s.to_string()).collect();
                }
                x
            })
            .collect();
        v.sort_by(|a, b| (b.hits_out + b.hits_in).cmp(&(a.hits_out + a.hits_in)).then(a.name.cmp(&b.name)));
        v
    }

    /// Основное семейство врагов комнаты. Призываемые «Vila»-юниты — только если больше никого нет.
    fn spawn(&self) -> Option<String> {
        if self.enemies.values().any(|e| e.family == "Leshak") {
            return Some("Leshak".into());
        }
        if self.enemies.values().any(|e| e.family == "Overmind") {
            return Some("Overmind".into());
        }
        let mut fam: HashMap<&str, u32> = HashMap::new();
        for e in self.enemies.values() {
            *fam.entry(e.family.as_str()).or_default() += e.hits_in + e.hits_out + 1;
        }
        let mut v: Vec<_> = fam.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        v.iter().find(|(f, _)| *f != "Vila").or(v.first()).map(|(f, _)| f.to_string())
    }
}

struct ActiveRun {
    id: String,
    char_id: u64,
    start: NaiveDateTime,
    rooms: Vec<RoomAcc>,
    last_combat: Option<NaiveDateTime>,
    last_event: NaiveDateTime,
    seen: HashSet<String>,
    weather: Option<(String, u8)>,
    manual: bool,
    /// Корабль (type_id, название) — из ESI, если подключён.
    ship: Option<(i32, String)>,
    /// Фит на входе (ESI, по снимку ассетов).
    fit: RunFit,
    /// Тир по Овермайнду, как только он встретился.
    overmind_tier: Option<u8>,
    /// Филамент, выбранный для этого забега (оверлей): (тир, погода).
    pinned: Option<(u8, String)>,
    /// Лог боя по кораблям (время, имя, что было) — для пересборки комнат по завершении.
    log: Vec<(NaiveDateTime, String, Hit)>,
    /// Система перед входом (Local).
    entry_system: Option<String>,
    /// Признаки группы с другими игроками.
    party: Party,
}

#[derive(Default)]
struct CharState {
    name: Option<String>,
    system: Option<String>,
    run: Option<ActiveRun>,
    last_run: Option<RunSummary>,
    last_seen: Option<NaiveDateTime>,
    /// Чат флота: последняя активность и кто писал (время, имя).
    fleet_at: Option<NaiveDateTime>,
    fleet_names: Vec<(NaiveDateTime, String)>,
    /// Бой последних секунд (в абиссе и вне его) — подписи миниатюр мультибокса.
    combat: crate::multibox::CombatLog,
}

#[derive(Default)]
pub struct History {
    by_spawn: HashMap<String, (f64, u32)>,
    by_room: [(f64, u32); 3],
    /// То же по тирам: средние комнаты зависят от тира сильнее, чем от чего-либо ещё.
    by_tier_spawn: HashMap<(u8, String), (f64, u32)>,
    by_tier_room: HashMap<(u8, usize), (f64, u32)>,
    /// Последний забег персонажа с известным тиром: (конец, тир, филамент).
    last_tier: HashMap<u64, (NaiveDateTime, u8, Option<String>)>,
    /// Филаменты, которые персонаж жёг (manual/esi): (конец забега, тир, погода).
    used: HashMap<u64, Vec<(NaiveDateTime, u8, String)>>,
    /// Комнаты прошлых забегов: кто в них был (для «возможно»).
    rooms: Vec<crate::rooms_ref::PastRoom>,
    /// Концы забегов (любых персонажей), по возрастанию — для срока «сейчас жгу» (сессия игры).
    ends: Vec<NaiveDateTime>,
}

impl History {
    /// Последний конец забега не позже `t`.
    fn last_end_before(&self, t: NaiveDateTime) -> Option<NaiveDateTime> {
        let i = self.ends.partition_point(|e| *e <= t);
        i.checked_sub(1).map(|i| self.ends[i])
    }
}

fn avg(x: Option<&(f64, u32)>, min: u32) -> Option<f64> {
    x.filter(|x| x.1 >= min.max(1)).map(|x| x.0 / x.1 as f64)
}

impl History {
    /// Среднее комнаты со спавном: по тиру, если по нему ≥ 3 комнат, иначе общее.
    fn spawn_avg(&self, tier: Option<u8>, s: &str) -> Option<f64> {
        tier.and_then(|t| avg(self.by_tier_spawn.get(&(t, s.to_string())), MIN_TIER_ROOMS))
            .or_else(|| avg(self.by_spawn.get(s), 1))
    }
    fn room_avg(&self, tier: Option<u8>, idx: usize) -> f64 {
        let idx = idx.min(2);
        tier.and_then(|t| avg(self.by_tier_room.get(&(t, idx)), MIN_TIER_ROOMS))
            .or_else(|| avg(Some(&self.by_room[idx]), 1))
            .unwrap_or(DEFAULT_ROOM_S)
    }
}

fn parse_iso(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()
}

/// Готовый забег + признак ручной правки (для хранилища).
pub struct Finished {
    pub run: RunSummary,
    pub manual: bool,
}

#[derive(Default)]
pub struct Tracker {
    chars: BTreeMap<u64, CharState>,
    hist: History,
    /// «Сейчас жгу» из настроек: (тир, погода, с какого момента UTC).
    current: Option<(u8, String, Option<NaiveDateTime>)>,
    /// Филаменты в ассетах персонажа (ESI): (тир, погода).
    assets: HashMap<u64, Vec<(u8, String)>>,
}

impl Tracker {
    /// Клиент персонажа пишет логи — считаем его активным, даже если событий ещё не было.
    pub fn touch(&mut self, id: u64, t: NaiveDateTime) {
        let ch = self.chars.entry(id).or_default();
        if ch.last_seen.map(|x| t > x).unwrap_or(true) {
            ch.last_seen = Some(t);
        }
    }

    pub fn set_name(&mut self, id: u64, name: String) {
        self.chars.entry(id).or_default().name = Some(name);
    }

    pub fn reset_live(&mut self) {
        self.chars.clear();
    }

    pub fn load_history(&mut self, runs: &[RunSummary]) {
        self.hist = History::default();
        for r in runs {
            self.add_history(r);
        }
    }

    pub fn add_history(&mut self, r: &RunSummary) {
        for room in &r.rooms {
            let names: std::collections::BTreeSet<String> = room.enemy_stats.iter().map(|e| e.name.clone()).chain(room.enemies.iter().cloned()).collect();
            if !names.is_empty() {
                self.hist.rooms.push((r.tier, names));
            }
        }
        if let Some(start) = parse_iso(&r.started_at) {
            let end = r.ended_at.as_deref().and_then(parse_iso).unwrap_or(start + chrono::Duration::seconds(r.duration_s));
            let i = self.hist.ends.partition_point(|e| *e <= end);
            self.hist.ends.insert(i, end);
        }
        if let (Some(t), Some(start)) = (r.tier, parse_iso(&r.started_at)) {
            let end = r.ended_at.as_deref().and_then(parse_iso).unwrap_or(start + chrono::Duration::seconds(r.duration_s));
            let e = self.hist.last_tier.entry(r.char_id).or_insert((end, t, r.filament.clone()));
            if end >= e.0 {
                *e = (end, t, r.filament.clone());
            }
            let known = r.filament.is_some() && tiers::source_rank(r.tier_source.as_deref()) > 0;
            if let (true, Some(w)) = (known, r.weather.as_ref()) {
                self.hist.used.entry(r.char_id).or_default().push((end, t, w.clone()));
            }
        }
        if r.status != "completed" && r.status != "single_room" {
            return;
        }
        let n = r.rooms.len();
        let add = |e: &mut (f64, u32), d: i64| {
            e.0 += d as f64;
            e.1 += 1;
        };
        for (i, room) in r.rooms.iter().enumerate() {
            // последняя комната включает лут и выход — это честное время комнаты для прогноза
            add(self.hist.by_spawn.entry(room.spawn.clone()).or_default(), room.duration_s);
            if let Some(t) = r.tier {
                add(self.hist.by_tier_spawn.entry((t, room.spawn.clone())).or_default(), room.duration_s);
            }
            if r.status == "completed" && n == 3 {
                add(&mut self.hist.by_room[i], room.duration_s);
                if let Some(t) = r.tier {
                    add(self.hist.by_tier_room.entry((t, i)).or_default(), room.duration_s);
                }
            }
        }
    }

    /// «Сейчас жгу»: применяется к забегам, начавшимся после выбора (`since`).
    pub fn set_current_filament(&mut self, cf: Option<&CurrentFilament>) {
        self.current = cf.map(|c| (c.tier, c.weather.clone(), c.since.as_deref().and_then(parse_iso)));
    }

    /// «Сейчас жгу» (тир, погода) или `None`.
    pub fn current_filament(&self) -> Option<(u8, String)> {
        self.current.as_ref().map(|c| (c.0, c.1.clone()))
    }

    /// Филаменты в ассетах персонажа (из снимка ESI) — для быстрого выбора.
    pub fn set_asset_filaments(&mut self, char_id: u64, list: Vec<(u8, String)>) {
        self.assets.insert(char_id, list);
    }

    /// Закрепить филамент за идущими забегами: одного персонажа (`Some`) или всех (`None`).
    /// `fil = None` — снять закрепление.
    pub fn pin_filament(&mut self, char_id: Option<u64>, fil: Option<(u8, String)>) {
        for (id, ch) in self.chars.iter_mut() {
            if char_id.is_some_and(|c| c != *id) {
                continue;
            }
            if let Some(run) = ch.run.as_mut() {
                run.pinned = fil.clone();
            }
        }
    }

    /// Обработать события; вернуть завершённые забеги.
    pub fn feed(&mut self, events: Vec<Event>) -> Vec<Finished> {
        let mut done = Vec::new();
        for ev in events {
            let ch = self.chars.entry(ev.char_id).or_default();
            ch.last_seen = Some(ev.t);
            match ev.kind {
                EventKind::System(sys) => match sys {
                    None => {
                        if let Some(old) = ch.run.take() {
                            // вход без выхода (вылет игры, перезаход) — закрываем старый
                            let m = manual_for(&self.current, &old, &self.hist);
                            done.push(finish(ev.char_id, ch.name.clone(), old, None, m));
                        }
                        let entry_system = ch.system.take();
                        let mut party = Party::default();
                        if ch.fleet_at.is_some_and(|f| (ev.t - f).num_seconds() <= FLEET_BEFORE_S) {
                            party.add_source("fleet_chat");
                            for (t, n) in &ch.fleet_names {
                                if (ev.t - *t).num_seconds() <= FLEET_BEFORE_S {
                                    party.add_other(n);
                                }
                            }
                        }
                        ch.run = Some(ActiveRun {
                            id: run_id(ev.char_id, ev.t),
                            char_id: ev.char_id,
                            start: ev.t,
                            rooms: vec![RoomAcc::new(ev.t)],
                            last_combat: None,
                            last_event: ev.t,
                            seen: HashSet::new(),
                            weather: None,
                            manual: false,
                            ship: None,
                            fit: RunFit::default(),
                            overmind_tier: None,
                            pinned: None,
                            log: Vec::new(),
                            entry_system,
                            party,
                        });
                    }
                    Some(s) => {
                        if let Some(run) = ch.run.take() {
                            let m = manual_for(&self.current, &run, &self.hist);
                            let f = finish(ev.char_id, ch.name.clone(), run, Some(ev.t), m);
                            ch.last_run = Some(f.run.clone());
                            done.push(f);
                        }
                        ch.system = Some(s);
                    }
                },
                EventKind::Loot => {
                    if let Some(run) = ch.run.as_mut() {
                        run.last_event = ev.t;
                        if let Some(r) = run.rooms.last_mut() {
                            r.looted = true;
                        }
                    }
                }
                EventKind::Combat(c) => {
                    if combat_for_multibox(&c) {
                        ch.combat.push(ev.t, &c);
                    }
                    if let Some(run) = ch.run.as_mut() {
                        on_combat(run, ev.t, c);
                    }
                }
                EventKind::Notify(_) => {
                    if let Some(run) = ch.run.as_mut() {
                        run.last_event = ev.t;
                    }
                }
                EventKind::Fleet(name) => {
                    ch.fleet_at = Some(ev.t);
                    if !name.is_empty() {
                        ch.fleet_names.retain(|(t, n)| *n != name && (ev.t - *t).num_seconds() <= 2 * 3600);
                        ch.fleet_names.push((ev.t, name.clone()));
                    }
                    if let Some(run) = ch.run.as_mut() {
                        run.party.add_source("fleet_chat");
                        run.party.add_other(&name);
                    }
                }
            }
        }
        // свои персонажи — не «другие игроки»
        let own = self.own_names();
        for f in done.iter_mut() {
            if let Some(p) = f.run.party.as_mut() {
                p.others.retain(|n| !own.contains(n));
            }
            if f.run.party.as_ref().is_some_and(|p| p.others.is_empty() && p.sources.is_empty()) {
                f.run.party = None;
            }
        }
        for ch in self.chars.values_mut() {
            if let Some(lr) = ch.last_run.as_mut() {
                if let Some(p) = lr.party.as_mut() {
                    p.others.retain(|n| !own.contains(n));
                }
            }
        }
        done
    }

    /// Персонажи (id, имя из шапок логов) и их бой «сейчас» — для мультибокса (дёшево, без базы).
    /// «Другая цель» размечается по всем, у кого есть бой.
    pub fn combat_now(&self, now: NaiveDateTime) -> Vec<(u64, String, Option<crate::multibox::CharCombat>)> {
        let mut out: Vec<(u64, String, Option<crate::multibox::CharCombat>)> = self
            .chars
            .iter()
            .filter_map(|(id, ch)| Some((*id, ch.name.clone()?, ch.combat.summary(now))))
            .collect();
        let mut list: Vec<&mut crate::multibox::CharCombat> = out.iter_mut().filter_map(|c| c.2.as_mut()).collect();
        crate::multibox::mark_other_target(&mut list);
        out
    }

    /// Когда клиент каждого персонажа последний раз писал логи (UTC) — «последний активный».
    pub fn last_seen(&self) -> Vec<(u64, NaiveDateTime)> {
        self.chars.iter().filter_map(|(id, ch)| Some((*id, ch.last_seen?))).collect()
    }

    /// Имена своих персонажей (из шапок логов).
    fn own_names(&self) -> HashSet<String> {
        self.chars.values().filter_map(|c| c.name.clone()).collect()
    }

    /// ESI: персонаж во флоте (роль, участников — если командир). `false` — такого забега уже нет.
    pub fn set_fleet(&mut self, char_id: u64, run_id: &str, role: Option<String>, size: Option<u32>) -> bool {
        match self.chars.get_mut(&char_id).and_then(|c| c.run.as_mut()).filter(|r| r.id == run_id) {
            Some(run) => {
                run.party.add_source("esi_fleet");
                run.party.fleet_role = role;
                run.party.fleet_size = size;
                true
            }
            None => false,
        }
    }

    /// Запомнить корабль активного забега. `false` — такого забега уже нет.
    pub fn set_ship(&mut self, char_id: u64, run_id: &str, ship: (i32, String)) -> bool {
        match self.chars.get_mut(&char_id).and_then(|c| c.run.as_mut()).filter(|r| r.id == run_id) {
            Some(run) => {
                run.ship = Some(ship);
                true
            }
            None => false,
        }
    }

    pub fn set_fit(&mut self, char_id: u64, run_id: &str, fit: RunFit) -> bool {
        match self.chars.get_mut(&char_id).and_then(|c| c.run.as_mut()).filter(|r| r.id == run_id) {
            Some(run) => {
                run.fit = fit;
                true
            }
            None => false,
        }
    }

    pub fn force_next_room(&mut self, char_id: u64, now: NaiveDateTime) {
        if let Some(run) = self.chars.get_mut(&char_id).and_then(|c| c.run.as_mut()) {
            if run.rooms.len() < 3 {
                run.rooms.push(RoomAcc::new(now));
                run.manual = true;
            }
        }
    }

    pub fn snapshot(&self, now: NaiveDateTime) -> Snapshot {
        let mut chars = Vec::new();
        for (&id, ch) in &self.chars {
            let recent = ch.last_seen.map(|t| (now - t).num_hours() < 12).unwrap_or(false);
            if !recent {
                continue;
            }
            let run = ch.run.as_ref().filter(|r| (now - r.last_event).num_seconds() < 30 * 60).map(|r| self.live(r, now));
            chars.push(CharLive {
                char_id: id,
                name: ch.name.clone().unwrap_or_else(|| format!("#{id}")),
                system: if run.is_some() { None } else { ch.system.clone() },
                run,
                last_run: ch.last_run.clone(),
                cargo: None,
                ready: None,
                combat: ch.combat.summary(now),
            });
        }
        {
            // «другая цель»: двое бьют одну цель, а этот — другую
            let mut list: Vec<&mut crate::multibox::CharCombat> = chars.iter_mut().filter_map(|c| c.combat.as_mut()).collect();
            crate::multibox::mark_other_target(&mut list);
        }
        chars.sort_by_key(|c| (c.run.is_none(), c.name.clone()));
        // свои окна, вошедшие почти одновременно из одной системы, — одна группа
        let live: Vec<(String, String, Option<String>)> = chars
            .iter()
            .filter_map(|c| c.run.as_ref().map(|r| (r.id.clone(), r.started_at.clone(), r.entry_system.clone())))
            .collect();
        let groups = group_ids(&live);
        let own = self.own_names();
        for c in chars.iter_mut() {
            if let Some(r) = c.run.as_mut() {
                r.group_id = groups.get(&r.id).cloned();
                if let Some(p) = r.party.as_mut() {
                    p.others.retain(|n| !own.contains(n));
                }
            }
        }
        Snapshot { now: iso(now), chars, ..Default::default() }
    }

    fn live(&self, r: &ActiveRun, now: NaiveDateTime) -> LiveRun {
        let elapsed = (now - r.start).num_seconds().max(0);
        let left = RUN_LIMIT_S - elapsed;
        let room = r.rooms.last().unwrap();
        let idx = r.rooms.len();
        let room_elapsed = (now - room.start).num_seconds().max(0);
        let spawn = room.spawn();

        // тир: по Овермайнду (факт журнала; ручной выбор того же тира даёт погоду) → вручную → как у последнего
        // забега персонажа за 2 часа («вероятно»)
        let manual = manual_for(&self.current, r, &self.hist);
        let (tier, tier_source, filament) = if let Some(t) = r.overmind_tier {
            let f = manual.as_ref().filter(|(mt, _)| *mt == t).map(|(_, w)| tiers::filament_label(t, Some(w)));
            (Some(t), Some(tiers::SOURCE_OVERMIND), f)
        } else if let Some((t, w)) = &manual {
            (Some(*t), Some(tiers::SOURCE_MANUAL), Some(tiers::filament_label(*t, Some(w))))
        } else {
            match self.hist.last_tier.get(&r.char_id) {
                Some((end, t, f)) if (r.start - *end).num_seconds() <= RECENT_TIER_S && *end <= r.start + chrono::Duration::seconds(60) => {
                    (Some(*t), Some(tiers::SOURCE_RECENT), f.clone())
                }
                _ => (None, None, None),
            }
        };
        let weather = match &manual {
            Some((_, w)) if r.weather.as_ref().map(|x| &x.0) != Some(w) => Some((w.clone(), None)),
            _ => r.weather.as_ref().map(|w| (w.0.clone(), Some(w.1))),
        };

        let spawn_avg = spawn.as_deref().and_then(|s| self.hist.spawn_avg(tier, s));
        let single = idx == 1 && has_leshak(room);

        let cur_avg = spawn_avg.unwrap_or_else(|| self.hist.room_avg(tier, idx - 1));
        let cur_left = (cur_avg - room_elapsed as f64).max(cur_avg * 0.15);
        let next: Vec<f64> = if single { vec![] } else { (idx..3).map(|i| self.hist.room_avg(tier, i)).collect() };
        let rest: f64 = next.iter().sum();
        let predicted = cur_left + rest;
        let margin = left as f64 - predicted;
        let mut room_plan = vec![room_elapsed as f64 + cur_left];
        room_plan.extend(next.iter().copied());
        let room_starts: Vec<i64> = r.rooms.iter().map(|x| (x.start - r.start).num_seconds().max(0)).collect();
        let verdict = if margin >= 120.0 {
            "ok"
        } else if margin >= 0.0 {
            "tight"
        } else {
            "danger"
        };

        let enemies = room.enemy_list(true);
        let mut room_threats = room.threats(true);
        // кого ещё не видно, но в таких комнатах бывает — пока идёт начало комнаты (дальше все уже показались)
        if room_elapsed <= MAYBE_ROOM_S {
            let seen: Vec<&str> = room.enemies.keys().map(String::as_str).collect();
            let known: Vec<&str> = room_threats.iter().map(|t| t.kind.as_str()).collect();
            let maybe = crate::rooms_ref::maybe(&seen, &known, tier, &self.hist.rooms);
            room_threats.extend(maybe.into_iter().map(|(kind, mobs)| RoomThreat {
                kind: kind.into(),
                source: "maybe".into(),
                mobs: mobs.into_iter().map(|name| ThreatMob { name, count: None, amount: None }).collect(),
            }));
        }

        LiveRun {
            id: r.id.clone(),
            started_at: iso(r.start),
            elapsed_s: elapsed,
            left_s: left,
            room: idx as u32,
            room_elapsed_s: room_elapsed,
            spawn,
            spawn_avg_s: spawn_avg,
            room_avg_s: Some(cur_avg),
            predicted_left_s: Some(margin),
            exit_in_s: Some(predicted),
            room_starts_s: room_starts,
            room_plan_s: room_plan,
            rooms_total: if single { 1 } else { 3 },
            verdict: verdict.into(),
            weather: weather.as_ref().map(|w| w.0.clone()),
            weather_level: weather.and_then(|w| w.1),
            dmg_out: r.rooms.iter().map(|x| x.dmg_out).sum(),
            dmg_in: r.rooms.iter().map(|x| x.dmg_in).sum(),
            enemies,
            room_threats,
            tier,
            tier_source: tier_source.map(str::to_string),
            filament,
            filament_choices: self.choices(r, manual.as_ref()),
            ship_type_id: r.ship.as_ref().map(|s| s.0),
            ship_name: r.ship.as_ref().map(|s| s.1.clone()),
            ship_item_id: r.fit.ship_item_id,
            fit_hash: r.fit.fit_hash.clone(),
            fit_stale: r.fit.fit_stale,
            entry_system: r.entry_system.clone(),
            group_id: None,
            party: (!r.party.others.is_empty() || !r.party.sources.is_empty()).then(|| r.party.clone()),
        }
    }

    /// 2–4 варианта филамента для быстрого выбора: выбранный, недавние персонажа, из ассетов.
    fn choices(&self, r: &ActiveRun, manual: Option<&(u8, String)>) -> Vec<FilamentChoice> {
        let mut list: Vec<(u8, String)> = Vec::new();
        let mut push = |x: (u8, String)| {
            if !list.contains(&x) {
                list.push(x);
            }
        };
        if let Some(m) = manual {
            push(m.clone());
        }
        if let Some((t, w, _)) = &self.current {
            push((*t, w.clone()));
        }
        if let Some(u) = self.hist.used.get(&r.char_id) {
            let mut u: Vec<_> = u.iter().filter(|x| x.0 <= r.start).collect();
            u.sort_by(|a, b| b.0.cmp(&a.0));
            for x in u {
                push((x.1, x.2.clone()));
            }
        }
        for x in self.assets.get(&r.char_id).into_iter().flatten() {
            push(x.clone());
        }
        list.truncate(4);
        list.into_iter()
            .map(|(t, w)| FilamentChoice {
                current: manual.is_some_and(|m| m.0 == t && m.1 == w),
                label: tiers::filament_label(t, Some(&w)),
                tier: t,
                weather: w,
            })
            .collect()
    }
}

/// Событие боя для мультибокса: попадания/урон/нейт/скрам по кораблям (не облака погоды и не маяки).
fn combat_for_multibox(c: &Combat) -> bool {
    let who = match c {
        Combat::Out { target, .. } => target,
        Combat::In { source, .. } | Combat::Neut { source, .. } | Combat::Scram { source } => source,
        _ => return false,
    };
    parse::weather_of(who).is_none() && !parse::is_nonship(who)
}

fn on_combat(run: &mut ActiveRun, t: NaiveDateTime, c: Combat) {
    run.last_event = t;
    let (who, hit) = match &c {
        Combat::Out { target, dmg, .. } => (target.clone(), Hit::Out(*dmg as u64)),
        Combat::In { source, dmg } => (source.clone(), Hit::In(*dmg as u64)),
        Combat::MissIn { source } => (source.clone(), Hit::Miss),
        Combat::Neut { source, amount } => (source.clone(), Hit::Neut(*amount as u64)),
        Combat::Scram { source } => (source.clone(), Hit::Scram),
        Combat::Friendly { pilot } => {
            run.party.add_source("rep");
            run.party.add_other(pilot);
            return;
        }
        Combat::Other => return,
    };
    if let Some(w) = parse::weather_of(&who) {
        run.weather = Some(w);
        return;
    }
    if parse::is_nonship(&who) {
        return;
    }
    if let Some(t) = tiers::overmind_tier(&who) {
        run.overmind_tier = Some(run.overmind_tier.map_or(t, |x| x.max(t)));
    }

    // новая комната?
    let gap = run.last_combat.map(|l| (t - l).num_seconds()).unwrap_or(0);
    let is_new = !run.seen.contains(&who);
    {
        let room = run.rooms.last().unwrap();
        let need = if room.looted { ROOM_GAP_S } else { ROOM_GAP_NO_LOOT_S };
        let room_age = (t - room.start).num_seconds();
        if room.fight_started && is_new && gap >= need && room_age >= MIN_ROOM_S && run.rooms.len() < 3 {
            run.rooms.push(RoomAcc::new(t));
        }
    }
    run.last_combat = Some(t);
    run.seen.insert(who.clone());
    run.log.push((t, who.clone(), hit));
    run.rooms.last_mut().unwrap().apply(&who, hit);
}

/// Ручной тир забега: закреплённый за ним или «сейчас жгу», выбранный до его начала в ту же сессию игры.
/// Сессия (0.6.5): от выбора или конца прошлого забега (что позже) до входа — не больше [`CURRENT_TTL_S`]; выбор
/// вчерашнего вечера сам на сегодняшние забеги не переходит — остаётся только в быстром выборе филамента.
fn manual_for(current: &Option<(u8, String, Option<NaiveDateTime>)>, run: &ActiveRun, hist: &History) -> Option<(u8, String)> {
    if run.pinned.is_some() {
        return run.pinned.clone();
    }
    let (t, w, since) = current.as_ref()?;
    if since.is_some_and(|s| run.start < s) {
        return None;
    }
    let anchor = [*since, hist.last_end_before(run.start)].into_iter().flatten().max();
    // нет ни времени выбора, ни прошлых забегов (старые настройки) — как раньше
    let fresh = anchor.is_none_or(|a| (run.start - a).num_seconds() <= CURRENT_TTL_S);
    fresh.then(|| (*t, w.clone()))
}

/// Сколько «сейчас жгу» действует без забегов: перерыв дольше — новая сессия, выбор — только подсказка.
pub const CURRENT_TTL_S: i64 = 2 * 3600;

/// Совместимы ли системы входа: обе известны — должны совпасть; иначе — только по времени.
pub fn same_entry(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
}

/// Группы своих окон: (id забега, вход UTC ISO, система перед входом) → id забега → id группы
/// (id забега группы, начавшегося первым). Одиночные в результат не попадают.
pub fn group_ids(runs: &[(String, String, Option<String>)]) -> HashMap<String, String> {
    let mut v: Vec<&(String, String, Option<String>)> = runs.iter().collect();
    v.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    let mut out = HashMap::new();
    let mut i = 0;
    while i < v.len() {
        let head = v[i];
        let t0 = parse_iso(&head.1);
        let mut j = i + 1;
        while j < v.len() {
            let close = match (t0, parse_iso(&v[j].1)) {
                (Some(a), Some(b)) => (b - a).num_seconds() <= GROUP_START_S,
                _ => false,
            };
            if !close || !same_entry(head.2.as_deref(), v[j].2.as_deref()) {
                break;
            }
            j += 1;
        }
        if j - i > 1 {
            for x in &v[i..j] {
                out.insert(x.0.clone(), head.0.clone());
            }
        }
        i = j;
    }
    out
}

fn has_leshak(r: &RoomAcc) -> bool {
    r.enemies.values().any(|e| e.family == "Leshak")
}

/// Пересобрать комнаты по логу боя: две самые «сильные» паузы, после которых появились новые враги.
fn resegment(run: &ActiveRun) -> Option<Vec<RoomAcc>> {
    let log = &run.log;
    let mut seen: HashSet<&str> = HashSet::new();
    let mut cands: Vec<(usize, usize)> = Vec::new(); // (число новых имён, индекс)
    for i in 0..log.len() {
        if i > 0 && (log[i].0 - log[i - 1].0).num_seconds() >= 10 {
            let mut fresh: HashSet<&str> = HashSet::new();
            for x in &log[i..] {
                if (x.0 - log[i].0).num_seconds() > 40 {
                    break;
                }
                if !seen.contains(x.1.as_str()) {
                    fresh.insert(x.1.as_str());
                }
            }
            if !fresh.is_empty() {
                cands.push((fresh.len(), i));
            }
        }
        seen.insert(log[i].1.as_str());
    }
    if cands.len() < 2 {
        return None;
    }
    cands.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut cuts: Vec<usize> = cands.iter().take(2).map(|c| c.1).collect();
    cuts.sort();
    let mut rooms = vec![RoomAcc::new(run.start)];
    for (i, (t, who, hit)) in log.iter().enumerate() {
        if cuts.contains(&i) {
            rooms.push(RoomAcc::new(*t));
        }
        rooms.last_mut().unwrap().apply(who, *hit);
    }
    Some(rooms)
}

fn finish(char_id: u64, name: Option<String>, mut run: ActiveRun, end: Option<NaiveDateTime>, manual_tier: Option<(u8, String)>) -> Finished {
    let end_t = end.unwrap_or(run.last_event);
    let single = run.rooms.len() == 1 && has_leshak(&run.rooms[0]);
    if end.is_some() && run.rooms.len() != 3 && !single && !run.manual {
        if let Some(r) = resegment(&run) {
            run.rooms = r;
        }
    }
    let n = run.rooms.len();
    let mut rooms = Vec::new();
    for (i, r) in run.rooms.iter().enumerate() {
        let next = run.rooms.get(i + 1).map(|x| x.start).unwrap_or(end_t);
        let mut en: Vec<String> = r.enemies.keys().cloned().collect();
        en.sort();
        let stats = r.enemy_list(false);
        rooms.push(RoomSummary {
            idx: i as u32 + 1,
            started_at: iso(r.start),
            duration_s: (next - r.start).num_seconds().max(0),
            spawn: r.spawn().unwrap_or_else(|| "—".into()),
            enemies: en,
            dmg_out: r.dmg_out,
            dmg_in: r.dmg_in,
            enemy_stats: stats,
            threats: r.threats(false),
        });
    }
    let status = if end.is_none() {
        "unclear"
    } else if n == 3 {
        "completed"
    } else if n == 1 && single {
        "single_room"
    } else {
        "unclear"
    };
    let mut run_s = RunSummary {
        id: run.id,
        char_id,
        char_name: name.unwrap_or_else(|| format!("#{char_id}")),
        started_at: iso(run.start),
        ended_at: end.map(iso),
        duration_s: (end_t - run.start).num_seconds().max(0),
        status: status.into(),
        weather: run.weather.as_ref().map(|w| w.0.clone()),
        weather_level: run.weather.as_ref().map(|w| w.1),
        dmg_out: rooms.iter().map(|r| r.dmg_out).sum(),
        dmg_in: rooms.iter().map(|r| r.dmg_in).sum(),
        rooms,
        loot_isk: None,
        ship_type_id: run.ship.as_ref().map(|s| s.0),
        ship_name: run.ship.map(|s| s.1),
        tier: None,
        tier_source: None,
        filament: None,
        filament_candidates: Vec::new(),
        log_weather: run.weather.as_ref().map(|w| w.0.clone()),
        log_weather_level: run.weather.as_ref().map(|w| w.1),
        ship_item_id: run.fit.ship_item_id,
        fit_hash: run.fit.fit_hash.clone(),
        fit_stale: run.fit.fit_stale,
        loot: None,
        entry_system: run.entry_system.clone(),
        group_id: None,
        group_split: None,
        party: (!run.party.others.is_empty() || !run.party.sources.is_empty()).then(|| run.party.clone()),
        consumables: None,
        group: None,
    };
    // Овермайнд в журнале достовернее ручного выбора: тир — его; погода из выбора остаётся, только если тир совпал
    let overmind = run.overmind_tier.or_else(|| tiers::overmind_tier_of_run(&run_s));
    match (overmind, manual_tier) {
        (Some(o), Some((t, w))) if o == t => run_s.apply_tier(Some(o), Some(tiers::SOURCE_OVERMIND), Some(&w)),
        (Some(o), _) => run_s.apply_tier(Some(o), Some(tiers::SOURCE_OVERMIND), None),
        (None, Some((t, w))) => run_s.apply_tier(Some(t), Some(tiers::SOURCE_MANUAL), Some(&w)),
        (None, None) => run_s.apply_tier(None, None, None),
    }
    Finished { run: run_s, manual: run.manual }
}

#[cfg(test)]
mod threat_tests {
    use super::*;

    fn ev(t: &str, kind: EventKind) -> Event {
        Event { t: NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S").unwrap(), char_id: 1, kind }
    }
    fn c(text: &str) -> EventKind {
        EventKind::Combat(parse::classify_combat(text))
    }

    #[test]
    fn room_threats_log_and_ref() {
        let mut tr = Tracker::default();
        tr.feed(vec![
            ev("2026-12-04T20:00:00", EventKind::System(None)),
            ev("2026-12-04T20:00:20", c("Попытка варп-глушения: источник Ephialtes Spearfisher*, цель вы!")),
            ev("2026-12-04T20:00:21", c("109 ГДж энергии нейтрализовано Ephialtes Dissipator* - Ephialtes Dissipator*")),
            ev("2026-12-04T20:00:26", c("40 ГДж энергии нейтрализовано Ephialtes Dissipator* - Ephialtes Dissipator*")),
            ev("2026-12-04T20:00:27", c("355 из Ephialtes Lancer* - Раздробил")),
            ev("2026-12-04T20:00:28", c("1508 на Ephialtes Entangler* - Medium Vorton Projector II* - Попал")),
            ev("2026-12-04T20:00:29", c("Ephialtes Spearfisher*: промах мимо вашего корабля")),
        ]);
        let s = tr.snapshot(NaiveDateTime::parse_from_str("2026-12-04T20:00:30", "%Y-%m-%dT%H:%M:%S").unwrap());
        let r = s.chars[0].run.as_ref().unwrap();
        let k: Vec<(&str, &str)> = r.room_threats.iter().map(|t| (t.kind.as_str(), t.source.as_str())).collect();
        assert_eq!(k.iter().filter(|x| x.1 != "maybe").copied().collect::<Vec<_>>(), vec![("scram", "log"), ("web", "ref"), ("neut", "log"), ("dps", "log")]);
        assert!(k.iter().filter(|x| x.1 == "maybe").all(|x| !["scram", "web", "neut"].contains(&x.0)), "известное не повторяется: {k:?}");
        assert_eq!(r.room_threats[2].mobs[0].amount, Some(149.0));
        assert_eq!(r.room_threats[3].mobs[0].name, "Ephialtes Lancer");
        let ent = r.enemies.iter().find(|e| e.name == "Ephialtes Entangler").unwrap();
        assert_eq!((ent.dmg_out, ent.abilities.clone()), (1508, vec!["web".to_string()]));
        // в истории — только факты журнала
        let done = tr.feed(vec![ev("2026-12-04T20:01:00", EventKind::System(Some("Tuuriainas".into())))]);
        let room = &done[0].run.rooms[0];
        assert!(room.threats.iter().all(|t| t.source == "log"));
        assert_eq!(room.threats.iter().map(|t| t.kind.as_str()).collect::<Vec<_>>(), vec!["scram", "neut", "dps"]);
        let st = crate::store::by_mob(&[done[0].run.clone()]);
        let dis = st.iter().find(|m| m.name == "Ephialtes Dissipator").unwrap();
        assert_eq!((dis.rooms, dis.neut_avg, dis.abilities.clone()), (1, 149.0, vec!["neut".to_string()]));
        assert_eq!(st.iter().find(|m| m.name == "Ephialtes Spearfisher").unwrap().scram_share, 1.0);
    }

    /// Первый забег без истории: первый же враг комнаты — и видно, кто ещё в таких комнатах опасен.
    #[test]
    fn first_shot_shows_possible_threats() {
        let mut tr = Tracker::default();
        tr.feed(vec![ev("2026-12-04T20:00:00", EventKind::System(None)), ev("2026-12-04T20:00:20", c("355 из Ephialtes Lancer* - Раздробил"))]);
        let at = |tr: &Tracker, s: &str| tr.snapshot(NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()).chars[0].run.clone().unwrap();
        let has = |r: &LiveRun, src: &str| r.room_threats.iter().any(|t| t.source == src && t.kind == "scram");
        let r = at(&tr, "2026-12-04T20:00:21");
        assert!(has(&r, "maybe") && r.room_threats.iter().find(|t| t.kind == "scram").unwrap().mobs[0].name == "Ephialtes Spearfisher", "{:?}", r.room_threats);
        assert!(!at(&tr, "2026-12-04T20:04:00").room_threats.iter().any(|t| t.source == "maybe"), "комната давно идёт");
        // скрамер показался — «возможно» сменилось фактом
        tr.feed(vec![ev("2026-12-04T20:00:25", c("Попытка варп-глушения: источник Ephialtes Spearfisher*, цель вы!"))]);
        let r = at(&tr, "2026-12-04T20:00:26");
        assert!(has(&r, "log") && !has(&r, "maybe"));
    }

    /// «3:53 из ~5:02»: обычная длительность комнаты (`room_avg_s`) не растёт, когда комната затянулась;
    /// растёт только прогноз (`room_plan_s[0]`).
    #[test]
    fn room_avg_is_static_while_plan_grows() {
        let mut tr = Tracker::default();
        tr.feed(vec![
            ev("2026-12-04T20:00:00", EventKind::System(None)),
            ev("2026-12-04T20:00:20", c("355 из Ephialtes Lancer* - Раздробил")),
        ]);
        let at = |s: &str| {
            let snap = tr.snapshot(NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap());
            let r = snap.chars[0].run.clone().unwrap();
            (r.room_avg_s.unwrap(), r.room_plan_s[0], r.room_elapsed_s)
        };
        let (a1, p1, _) = at("2026-12-04T20:01:00");
        let (a2, p2, e2) = at("2026-12-04T20:05:40");
        assert_eq!(a1, DEFAULT_ROOM_S, "истории нет — среднее по умолчанию");
        assert_eq!(a1, a2, "«из ~X» не двигается");
        assert_eq!(p1, DEFAULT_ROOM_S);
        assert!(p2 > p1 && e2 as f64 > a2, "комната затянулась: прогноз растёт, превышение = {}", e2 as f64 - a2);
    }

    /// «Сейчас жгу», выбранный вчера, на сегодняшний забег после перерыва не переходит (0.6.5); в ту же сессию
    /// (выбор или прошлый забег ≤ 2 ч назад) — тир забега, как раньше.
    #[test]
    fn current_filament_expires_between_sessions() {
        let mut tr = Tracker::default();
        let cf = CurrentFilament { tier: 2, weather: "Firestorm".into(), since: Some("2026-12-14T20:00:00".into()) };
        tr.set_current_filament(Some(&cf));
        let run = |tr: &mut Tracker, a: &str, b: &str| {
            tr.feed(vec![ev(a, EventKind::System(None))]);
            let done = tr.feed(vec![ev(b, EventKind::System(Some("Jita".into())))]);
            let r = done[0].run.clone();
            tr.add_history(&r);
            (r.tier, r.tier_source)
        };
        assert_eq!(run(&mut tr, "2026-12-14T20:30:00", "2026-12-14T20:45:00"), (Some(2), Some("manual".into())), "та же сессия");
        assert_eq!(run(&mut tr, "2026-12-14T22:30:00", "2026-12-14T22:45:00"), (Some(2), Some("manual".into())), "1:45 после прошлого забега");
        let (t, src) = run(&mut tr, "2026-12-15T19:00:00", "2026-12-15T19:15:00");
        assert_ne!(src.as_deref(), Some("manual"), "вчерашний выбор — не ручной тир сегодняшнего забега");
        assert_eq!(t, None);
        // выбрал заново сегодня — снова тир забега
        tr.set_current_filament(Some(&CurrentFilament { since: Some("2026-12-15T19:20:00".into()), ..cf }));
        assert_eq!(run(&mut tr, "2026-12-15T19:30:00", "2026-12-15T19:45:00"), (Some(2), Some("manual".into())));
    }

    fn evc(t: &str, char_id: u64, kind: EventKind) -> Event {
        Event { t: NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S").unwrap(), char_id, kind }
    }

    #[test]
    fn two_windows_entering_together_are_one_live_group() {
        let mut tr = Tracker::default();
        tr.set_name(1, "Main Pilot".into());
        tr.set_name(2, "Alt Pilot".into());
        tr.set_name(3, "Third".into());
        tr.feed(vec![
            evc("2026-12-06T09:59:00", 1, EventKind::System(Some("Otanuomi".into()))),
            evc("2026-12-06T09:59:10", 2, EventKind::System(Some("Otanuomi".into()))),
            evc("2026-12-06T09:59:10", 3, EventKind::System(Some("Jita".into()))),
            evc("2026-12-06T10:00:00", 1, EventKind::System(None)),
            evc("2026-12-06T10:00:45", 2, EventKind::System(None)),
            evc("2026-12-06T10:00:50", 3, EventKind::System(None)),
            // свой второй персонаж чинит первого — это не «другой игрок»
            evc("2026-12-06T10:01:00", 1, c("63 единиц запаса прочности брони отремонтировано  Vexor* [CORP]  [Alt Pilot] - - Medium Remote Armor Repairer II*")),
        ]);
        let s = tr.snapshot(NaiveDateTime::parse_from_str("2026-12-06T10:02:00", "%Y-%m-%dT%H:%M:%S").unwrap());
        let g = |id: u64| s.chars.iter().find(|c| c.char_id == id).unwrap().run.as_ref().unwrap().group_id.clone();
        assert!(g(1).is_some() && g(1) == g(2), "старт в пределах 90 с из одной системы — группа");
        assert_eq!(g(3), None, "из другой системы — нет");
        let r1 = s.chars.iter().find(|c| c.char_id == 1).unwrap().run.as_ref().unwrap();
        assert_eq!(r1.entry_system.as_deref(), Some("Otanuomi"));
        assert!(r1.party.as_ref().is_none_or(|p| p.others.is_empty()), "свой персонаж — не другой игрок");
        let done = tr.feed(vec![evc("2026-12-06T10:15:00", 1, EventKind::System(Some("Otanuomi".into())))]);
        assert!(done[0].run.party.as_ref().is_none_or(|p| p.others.is_empty()));
        assert_eq!(done[0].run.entry_system.as_deref(), Some("Otanuomi"));
    }

    #[test]
    fn other_player_rep_and_fleet_chat_mark_party() {
        let mut tr = Tracker::default();
        tr.set_name(1, "Main Pilot".into());
        tr.feed(vec![
            evc("2026-12-06T09:58:00", 1, EventKind::Fleet(String::new())),
            evc("2026-12-06T09:59:00", 1, EventKind::Fleet("Main Pilot".into())),
            evc("2026-12-06T09:59:30", 1, EventKind::Fleet("Some Pilot".into())),
            evc("2026-12-06T10:00:00", 1, EventKind::System(None)),
            evc("2026-12-06T10:03:00", 1, c("312 remote shield boosted by Kestrel* [TICK]  [Other Pilot] - - Small Remote Shield Booster II*")),
        ]);
        let done = tr.feed(vec![evc("2026-12-06T10:15:00", 1, EventKind::System(Some("Otanuomi".into())))]);
        let p = done[0].run.party.clone().unwrap();
        assert_eq!(p.others, vec!["Some Pilot".to_string(), "Other Pilot".to_string()]);
        assert_eq!(p.sources, vec!["fleet_chat".to_string(), "rep".to_string()]);
        assert!(p.likely_group(1));
    }

    /// Мультибокс: три Нергала, журнал боя (строки как в Gamelogs) → по кому стреляет, сколько секунд, «другая
    /// цель», кого бьют; бой ведётся и вне абисса.
    #[test]
    fn multibox_combat_from_game_lines() {
        use crate::parse::parse_game_line;
        let mut tr = Tracker::default();
        tr.set_name(1, "Nergal One".into());
        tr.set_name(2, "Nergal Two".into());
        tr.set_name(3, "Nergal Three".into());
        let line = |ts: &str, text: &str, id: u64| parse_game_line(&format!("[ 2026.12.13 10:00:{ts} ] (combat) {text}"), id).unwrap();
        let mut evs = vec![evc("2026-12-13T09:59:00", 1, EventKind::System(None))]; // первый — в абиссе, остальные — нет
        for s in [10, 12, 14, 16, 18, 20] {
            let ts = format!("{s:02}");
            evs.push(line(&ts, "<b>420</b> <font size=10>на</font> <b>Ephialtes Lancer*</b> - Light Entropic Disintegrator II* - Попал", 1));
            evs.push(line(&ts, "<b>390</b> to <b>Ephialtes Lancer</b> - Light Entropic Disintegrator II - Hits", 2));
        }
        evs.push(line("15", "<b>400</b> to <b>Ephialtes Entangler</b> - Light Entropic Disintegrator II - Hits", 3));
        evs.push(line("19", "<b>410</b> to <b>Ephialtes Entangler</b> - Light Entropic Disintegrator II - Hits", 3));
        evs.push(line("18", "<b>600</b> from <b>Ephialtes Lancer</b> - Hits", 3));
        evs.push(line("19", "Попытка варп-глушения: источник Ephialtes Spearfisher*, цель вы!", 2));
        // облако погоды — не цель
        evs.push(line("20", "<b>50</b> to <b>electric_storm_weather_3</b> - Light Entropic Disintegrator II - Hits", 3));
        evs.sort_by_key(|e| e.order_key());
        tr.feed(evs);
        let now = NaiveDateTime::parse_from_str("2026-12-13T10:00:21", "%Y-%m-%dT%H:%M:%S").unwrap();
        let snap = tr.snapshot(now);
        let cb = |id: u64| snap.chars.iter().find(|c| c.char_id == id).unwrap().combat.clone().unwrap();
        let (a, b, c) = (cb(1), cb(2), cb(3));
        assert_eq!((a.target.as_deref(), a.target_s, a.other_target), (Some("Ephialtes Lancer"), 11, false));
        assert_eq!(a.out_dps, 210.0, "5 попаданий по 420 за 10 с (12..20)");
        assert!(!a.alert());
        assert!(b.scram && b.alert() && !b.hit && !b.other_target);
        assert_eq!((c.target.as_deref(), c.other_target, c.hit, c.in_dps), (Some("Ephialtes Entangler"), true, true, 120.0));
        let list = tr.combat_now(now);
        let names: Vec<(&str, Option<&crate::multibox::CharCombat>)> = list.iter().map(|x| (x.1.as_str(), x.2.as_ref())).collect();
        assert_eq!(crate::multibox::most_hit(&names), Some("Nergal Three"));
        assert!(list.iter().find(|x| x.0 == 3).unwrap().2.as_ref().unwrap().other_target);
    }
}
