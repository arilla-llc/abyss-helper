//! Мультибокс (несколько окон EVE на одном ПК): чистая логика без Win32 — тестируется на любой ОС.
//!
//! - разбор заголовков окон клиента («EVE - Имя персонажа», окно входа — просто «EVE») и связь окна с
//!   персонажем из логов по имени;
//! - бой по логам для подписей миниатюр: бьют ли персонажа сейчас (урон за 5 с, скрам/нейт), по кому он
//!   стреляет и сколько секунд подряд по одной цели, урон в секунду за 10 с, «другая цель»;
//! - порядок переключения по кругу, «к тому, кого бьют сильнее всего»;
//! - геометрия миниатюр (вписать с сохранением пропорций, подогнать высоту окна, место по умолчанию).
//!
//! **Жёсткое правило (бан от CCP за автоматизацию ввода):** программа никогда не отправляет в клиенты EVE
//! клавиши, клики, движение курсора, не повторяет действия в нескольких окнах. Здесь только данные; оболочка
//! (`src-tauri/src/multibox`) лишь показывает миниатюры (DWM) и по нажатию пользователя делает одно окно
//! активным — одно нажатие пользователя = максимум одно переключение окна.

use crate::parse::Combat;
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

/// Сколько секунд событий боя храним для подписей.
pub const KEEP_S: i64 = 30;
/// «Бьют сейчас»: урон по персонажу за столько последних секунд.
pub const HIT_WINDOW_S: i64 = 5;
/// Скрам/нейт: сообщения журнала идут раз в цикл модуля (5–12 с) — окно шире.
pub const EWAR_WINDOW_S: i64 = 12;
/// Урон в секунду персонажа — за столько последних секунд.
pub const DPS_WINDOW_S: i64 = 10;
/// Стреляет сейчас, если последнее попадание было не раньше стольких секунд назад.
pub const TARGET_ACTIVE_S: i64 = 6;
/// Серия по одной цели прерывается паузой длиннее этой (промахи в журнал не пишутся; цикл оружия ≤ 5 с).
pub const TARGET_GAP_S: i64 = 8;
/// Подписи выдаются, только если за столько секунд был бой (иначе — просто имя).
pub const SHOW_S: i64 = 20;

// ---------------------------------------------------------------- заголовки окон

/// Что видно по заголовку окна клиента EVE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowTitle {
    /// «EVE - Имя персонажа» — персонаж в игре.
    Char(String),
    /// «EVE» — экран входа / выбора персонажа.
    Login,
}

/// Разобрать заголовок окна. `None` — не окно клиента EVE (лаунчер, браузер «EVE Online — …» и т.п.).
/// Принимаются разделители « - », « – », « — » (на всякий случай: локализация/шрифт).
pub fn parse_title(title: &str) -> Option<WindowTitle> {
    let t = title.trim();
    if t == "EVE" {
        return Some(WindowTitle::Login);
    }
    let rest = t.strip_prefix("EVE")?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('-').or_else(|| rest.strip_prefix('–')).or_else(|| rest.strip_prefix('—'))?;
    // «EVE-Name» без пробела — не наш формат (так бывают названы посторонние окна)
    if !title.trim().starts_with("EVE ") {
        return None;
    }
    let name = rest.trim();
    // имя персонажа EVE: 3–37 символов, буквы/цифры/пробел/'-
    let n = name.chars().count();
    if !(3..=37).contains(&n) || !name.chars().all(|c| c.is_alphanumeric() || " '-._".contains(c)) {
        return None;
    }
    Some(WindowTitle::Char(name.to_string()))
}

/// Окно клиента EVE, найденное оболочкой (Windows: EnumWindows).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct RawWindow {
    /// HWND как число.
    pub id: u64,
    pub title: String,
    pub minimized: bool,
}

/// Окно EVE для интерфейса.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct EveWindow {
    /// HWND как число (для `mb_activate`).
    pub id: u64,
    pub title: String,
    /// Имя персонажа из заголовка; `None` — экран входа.
    pub name: Option<String>,
    /// Персонаж из логов с тем же именем; `None` — логов этого персонажа нет (подписи — только имя).
    pub char_id: Option<u64>,
    pub minimized: bool,
    /// Это окно сейчас активно (на переднем плане).
    pub active: bool,
    /// Метка окна-миниатюры (`mbthumb-…`), если миниатюра сейчас показана.
    pub thumb: Option<String>,
    /// Бой персонажа «сейчас» (по логам) — подписи миниатюры; `None` — только имя.
    #[serde(default)]
    pub combat: Option<CharCombat>,
    /// Номер в порядке круга (1, 2, 3…) — показывается на миниатюре; `None` — экран входа.
    #[serde(default)]
    pub order: Option<u32>,
}

/// Окна → окна EVE с персонажами. Порядок — как пришли; не EVE — отбрасываются.
/// `chars` — персонажи из логов (id, имя); имя сравнивается без учёта регистра и пробелов по краям.
pub fn link_windows(raw: &[RawWindow], chars: &[(u64, String)], active: Option<u64>) -> Vec<EveWindow> {
    let by_name: HashMap<String, u64> = chars.iter().map(|(id, n)| (n.trim().to_lowercase(), *id)).collect();
    raw.iter()
        .filter_map(|w| {
            let name = match parse_title(&w.title)? {
                WindowTitle::Char(n) => Some(n),
                WindowTitle::Login => None,
            };
            let char_id = name.as_ref().and_then(|n| by_name.get(&n.to_lowercase()).copied());
            Some(EveWindow {
                id: w.id,
                title: w.title.clone(),
                name,
                char_id,
                minimized: w.minimized,
                active: active == Some(w.id),
                thumb: None,
                combat: None,
                order: None,
            })
        })
        .collect()
}

// ---------------------------------------------------------------- бой для подписей

/// Бой персонажа «сейчас» — подписи миниатюр. Всё из игрового журнала (ничего с сервера).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CharCombat {
    /// Урон по персонажу за последние 5 с, ед./с.
    pub in_dps: f64,
    /// Бьют: урон по нему за последние 5 с.
    pub hit: bool,
    /// Скрамят (попытка варп-глушения за последние 12 с).
    pub scram: bool,
    /// Нейтят (за последние 12 с).
    pub neut: bool,
    /// По кому стреляет сейчас (основное оружие; `None` — не стреляет).
    pub target: Option<String>,
    /// Сколько секунд подряд по этой цели (смена цели сбрасывает — важно для разгона дезинтеграторов).
    pub target_s: i64,
    /// Свой урон в секунду за последние 10 с.
    pub out_dps: f64,
    /// Двое из группы бьют одну цель, а этот — другую (заполняется по всем персонажам).
    pub other_target: bool,
}

impl CharCombat {
    /// Красная рамка: бьют, скрамят или нейтят.
    pub fn alert(&self) -> bool {
        self.hit || self.scram || self.neut
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Ev {
    Out { weapon: String, dmg: u32 },
    In(u32),
    Neut,
    Scram,
}

/// Серия попаданий одним оружием по одной цели.
#[derive(Debug, Clone)]
struct Streak {
    target: String,
    start: NaiveDateTime,
    last: NaiveDateTime,
}

/// Скользящий журнал боя одного персонажа (последние 30 с) + серии «по одной цели» по оружию.
/// Ведётся всегда, не только в абиссе.
#[derive(Debug, Clone, Default)]
pub struct CombatLog {
    ev: VecDeque<(NaiveDateTime, Ev)>,
    streaks: HashMap<String, Streak>,
}

impl CombatLog {
    /// Учесть событие боя. Цели-«не корабли» (облака погоды, маяки) отсекает вызывающий.
    pub fn push(&mut self, t: NaiveDateTime, c: &Combat) {
        let e = match c {
            Combat::Out { target, dmg, weapon } => {
                let s = self.streaks.entry(weapon.clone()).or_insert_with(|| Streak { target: target.clone(), start: t, last: t });
                if s.target != *target || (t - s.last).num_seconds() > TARGET_GAP_S || t < s.last {
                    *s = Streak { target: target.clone(), start: t, last: t };
                } else {
                    s.last = t;
                }
                Ev::Out { weapon: weapon.clone(), dmg: *dmg }
            }
            Combat::In { dmg, .. } => Ev::In(*dmg),
            Combat::Neut { .. } => Ev::Neut,
            Combat::Scram { .. } => Ev::Scram,
            _ => return,
        };
        self.ev.push_back((t, e));
        while self.ev.front().is_some_and(|(x, _)| (t - *x).num_seconds() > KEEP_S) {
            self.ev.pop_front();
        }
        self.streaks.retain(|_, s| (t - s.last).num_seconds() <= KEEP_S);
    }

    /// Сводка на момент `now`; `None` — за последние 20 с боя не было (подписи — только имя).
    pub fn summary(&self, now: NaiveDateTime) -> Option<CharCombat> {
        let age = |t: &NaiveDateTime| (now - *t).num_seconds();
        if !self.ev.iter().any(|(t, _)| (0..=SHOW_S).contains(&age(t))) {
            return None;
        }
        let mut c = CharCombat::default();
        let mut dmg_in = 0u64;
        let mut by_weapon: HashMap<&str, u64> = HashMap::new();
        let mut dmg_out = 0u64;
        for (t, e) in &self.ev {
            let a = age(t);
            if a < 0 {
                continue;
            }
            match e {
                Ev::In(d) if a < HIT_WINDOW_S => dmg_in += *d as u64,
                Ev::Neut if a < EWAR_WINDOW_S => c.neut = true,
                Ev::Scram if a < EWAR_WINDOW_S => c.scram = true,
                Ev::Out { weapon, dmg } if a < DPS_WINDOW_S => {
                    dmg_out += *dmg as u64;
                    *by_weapon.entry(weapon).or_default() += *dmg as u64;
                }
                _ => {}
            }
        }
        c.hit = dmg_in > 0;
        c.in_dps = round1(dmg_in as f64 / HIT_WINDOW_S as f64);
        c.out_dps = round1(dmg_out as f64 / DPS_WINDOW_S as f64);
        // основное оружие — больше всего урона за 10 с (дроны по другой цели не сбивают серию дезинтеграторов)
        let main = self
            .streaks
            .iter()
            .filter(|(_, s)| (0..=TARGET_ACTIVE_S).contains(&age(&s.last)))
            .max_by(|a, b| {
                let da = by_weapon.get(a.0.as_str()).copied().unwrap_or(0);
                let db = by_weapon.get(b.0.as_str()).copied().unwrap_or(0);
                da.cmp(&db).then(b.0.cmp(a.0))
            });
        if let Some((_, s)) = main {
            c.target = Some(s.target.clone());
            c.target_s = age(&s.start).max(0);
        }
        Some(c)
    }
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// «Другая цель»: если двое (или больше) бьют одну цель, а кто-то — другую, ему `other_target = true`.
/// Цель большинства должна быть одна (ничья — никого не помечаем).
pub fn mark_other_target(list: &mut [&mut CharCombat]) {
    let mut count: HashMap<String, usize> = HashMap::new();
    for c in list.iter() {
        if let Some(t) = &c.target {
            *count.entry(t.clone()).or_default() += 1;
        }
    }
    let max = count.values().copied().max().unwrap_or(0);
    let tops: Vec<&String> = count.iter().filter(|(_, n)| **n == max).map(|(t, _)| t).collect();
    let main = (max >= 2 && tops.len() == 1).then(|| tops[0].clone());
    for c in list.iter_mut() {
        c.other_target = match (&main, &c.target) {
            (Some(m), Some(t)) => t != m,
            _ => false,
        };
    }
}

/// «К тому, кого сейчас бьют сильнее всего»: больший урон за 5 с; никого не бьют — того, кого скрамят/нейтят;
/// никого — `None` (переключения нет). Ключи — имена персонажей окон.
pub fn most_hit<'a>(list: &[(&'a str, Option<&CharCombat>)]) -> Option<&'a str> {
    let score = |c: &CharCombat| -> (u8, f64) {
        if c.in_dps > 0.0 {
            (2, c.in_dps)
        } else if c.scram || c.neut {
            (1, if c.scram { 1.0 } else { 0.0 })
        } else {
            (0, 0.0)
        }
    };
    let mut best: Option<(&str, (u8, f64))> = None;
    for (name, c) in list {
        let Some(c) = c else { continue };
        let s = score(c);
        if s.0 == 0 {
            continue;
        }
        let better = match &best {
            None => true,
            Some((bn, bs)) => s.0 > bs.0 || (s.0 == bs.0 && (s.1 > bs.1 || (s.1 == bs.1 && *name < *bn))),
        };
        if better {
            best = Some((name, s));
        }
    }
    best.map(|b| b.0)
}

// ---------------------------------------------------------------- порядок переключения

/// Порядок круга: сначала имена из настроек (`order`), которые сейчас есть среди окон, затем остальные
/// окна по алфавиту.
pub fn cycle_list(order: &[String], present: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in order {
        if present.iter().any(|p| p.eq_ignore_ascii_case(n)) && !out.iter().any(|o| o.eq_ignore_ascii_case(n)) {
            out.push(present.iter().find(|p| p.eq_ignore_ascii_case(n)).unwrap().clone());
        }
    }
    let mut rest: Vec<String> = present.iter().filter(|p| !out.iter().any(|o| o.eq_ignore_ascii_case(p))).cloned().collect();
    rest.sort_by_key(|a| a.to_lowercase());
    rest.dedup();
    out.extend(rest);
    out
}

/// Следующий (`forward`) или предыдущий по кругу после `current`. Активно не окно EVE — первый
/// (назад — последний). `None` — переключать некуда (нет окон или единственное уже активно).
pub fn cycle_next(list: &[String], current: Option<&str>, forward: bool) -> Option<String> {
    if list.is_empty() {
        return None;
    }
    let n = list.len();
    match current.and_then(|c| list.iter().position(|x| x.eq_ignore_ascii_case(c))) {
        Some(i) => {
            if n == 1 {
                return None;
            }
            let j = if forward { (i + 1) % n } else { (i + n - 1) % n };
            Some(list[j].clone())
        }
        None => Some(if forward { list[0].clone() } else { list[n - 1].clone() }),
    }
}

// ---------------------------------------------------------------- геометрия миниатюр

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Вписать источник `src_w × src_h` в `slot` с сохранением пропорций, по центру.
pub fn fit_rect(slot: Rect, src_w: i32, src_h: i32) -> Rect {
    if src_w <= 0 || src_h <= 0 || slot.w <= 0 || slot.h <= 0 {
        return slot;
    }
    let (sw, sh) = (src_w as f64, src_h as f64);
    let scale = (slot.w as f64 / sw).min(slot.h as f64 / sh);
    let w = (sw * scale).round() as i32;
    let h = (sh * scale).round() as i32;
    Rect { x: slot.x + (slot.w - w) / 2, y: slot.y + (slot.h - h) / 2, w, h }
}

/// Высота окна-миниатюры, при которой область миниатюры (`slot` — окно минус подписи и рамка) имеет
/// пропорции источника. Ширина окна не меняется.
pub fn snap_height(win_w: i32, win_h: i32, slot_w: i32, slot_h: i32, src_w: i32, src_h: i32) -> i32 {
    if src_w <= 0 || src_h <= 0 || slot_w <= 0 {
        return win_h;
    }
    let extra_w = (win_w - slot_w).max(0);
    let extra_h = (win_h - slot_h).max(0);
    let sw = (win_w - extra_w).max(1);
    ((sw as f64) * src_h as f64 / src_w as f64).round() as i32 + extra_h
}

/// Отступ авто-раскладки от края рабочей области и между миниатюрами, физ. px.
pub const GAP: i32 = 8;
/// Авто-раскладка начинается правее оверлея (он по умолчанию у левого края), физ. px.
pub const OVERLAY_W: i32 = 420;
/// Сдвиг следующего «слоя», когда сетка заполнена (миниатюр больше, чем помещается), физ. px.
pub const CASCADE: i32 = 24;

/// Сетка авто-раскладки в рабочей области монитора `mon` (без панели задач): левый край, колонок, строк.
/// Колонки — правее оверлея; не помещается там ни одна — от левого края.
fn grid(w: i32, h: i32, mon: Rect) -> (i32, i32, i32) {
    let right = mon.x + mon.w - GAP;
    let (left, avail) = if right - (mon.x + OVERLAY_W) >= w { (mon.x + OVERLAY_W, right - mon.x - OVERLAY_W) } else { (mon.x + GAP, mon.w - 2 * GAP) };
    let cols = ((avail + GAP) / (w + GAP).max(1)).max(1);
    let rows = (mon.h / (h + GAP).max(1)).max(1);
    (left, cols, rows)
}

/// Сколько миниатюр помещается в авто-раскладку без наложения.
pub fn grid_capacity(w: i32, h: i32, mon: Rect) -> usize {
    let (_, c, r) = grid(w, h, mon);
    (c * r) as usize
}

/// Место авто-слота номер `i` (с 0): ряды сверху рабочей области монитора, правее оверлея (оверлей — у левого
/// края), слева направо, затем следующий ряд. Сетка заполнена — следующий «слой» той же сетки со сдвигом
/// [`CASCADE`] (миниатюр может быть сколько угодно). Миниатюра никогда не выходит за рабочую область (если
/// она сама не больше её — тогда прижата к левому верхнему углу).
pub fn default_rect(i: usize, w: i32, h: i32, mon: Rect) -> Rect {
    let (left, cols, rows) = grid(w, h, mon);
    let cap = (cols * rows) as usize;
    let (layer, j) = ((i / cap) as i32, i % cap);
    let (row, col) = (j as i32 / cols, j as i32 % cols);
    // сдвиг слоя — в пределах свободного места справа/снизу от сетки (по кругу), чтобы слои не уходили за экран
    let room_x = mon.x + mon.w - (left + (cols - 1) * (w + GAP) + w);
    let room_y = mon.y + mon.h - (mon.y + GAP + (rows - 1) * (h + GAP) + h);
    let room = (room_x.min(room_y) + GAP).max(1);
    let off = (layer * CASCADE) % room;
    let x = left + col * (w + GAP) + off;
    let y = mon.y + GAP + row * (h + GAP) + off;
    let x = x.min(mon.x + mon.w - w).max(mon.x);
    let y = y.min(mon.y + mon.h - h).max(mon.y);
    Rect { x, y, w, h }
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// Места миниатюр (0.5.1, без прыжков). `items` — (метка окна-миниатюры, персонаж; `None` — экран входа) в
/// порядке круга; `prev` — авто-слоты, занятые миниатюрами на прошлом проходе (метка → номер слота).
/// - У персонажа есть сохранённое место (двигали вручную) — оно; авто-слот освобождается.
/// - Иначе миниатюра остаётся в своём авто-слоте (экран входа, получивший имя персонажа без сохранённого места,
///   остаётся где был; появление/исчезновение других окон её не двигает).
/// - Новая — в первый свободный слот по порядку: не занятый другой миниатюрой и не перекрытый сохранённым местом
///   показанной миниатюры (если таких нет — первый не занятый).
///
/// Возвращает места в порядке `items` и новые авто-слоты (только для миниатюр без сохранённого места).
pub fn place(
    items: &[(String, Option<String>)],
    saved: &HashMap<String, Rect>,
    prev: &HashMap<String, usize>,
    w: i32,
    h: i32,
    mon: Rect,
) -> (Vec<Rect>, HashMap<String, usize>) {
    let fixed: Vec<Option<Rect>> =
        items.iter().map(|(_, n)| n.as_ref().and_then(|n| saved.get(&n.trim().to_lowercase()).copied())).collect();
    let mut slots: HashMap<String, usize> = HashMap::new();
    for (k, (label, _)) in items.iter().enumerate() {
        if fixed[k].is_none() {
            if let Some(&s) = prev.get(label) {
                if !slots.values().any(|&x| x == s) {
                    slots.insert(label.clone(), s);
                }
            }
        }
    }
    let blockers: Vec<Rect> = fixed.iter().flatten().copied().collect();
    let limit = grid_capacity(w, h, mon) * 2 + items.len();
    for (k, (label, _)) in items.iter().enumerate() {
        if fixed[k].is_some() || slots.contains_key(label) {
            continue;
        }
        let used = |s: usize| slots.values().any(|&x| x == s);
        let free = (0..limit).find(|&s| !used(s) && !blockers.iter().any(|b| intersects(*b, default_rect(s, w, h, mon))));
        let s = free.unwrap_or_else(|| (0..).find(|&s| !used(s)).unwrap_or(0));
        slots.insert(label.clone(), s);
    }
    let rects = items
        .iter()
        .enumerate()
        .map(|(k, (label, _))| fixed[k].unwrap_or_else(|| default_rect(slots[label], w, h, mon)))
        .collect();
    (rects, slots)
}

/// Смена порядка круга без сохранённых мест: i-я по новому порядку занимает авто-слот i-й по старому (обмен двух
/// окон — обмен миниатюр). `slot_of` — авто-слот по имени персонажа (в нижнем регистре). `None` — набор другой
/// или порядок тот же.
pub fn reorder_slots(old: &[String], new: &[String], slot_of: &HashMap<String, usize>) -> Option<HashMap<String, usize>> {
    let key = |n: &String| n.trim().to_lowercase();
    let (a, b): (Vec<String>, Vec<String>) = (old.iter().map(key).collect(), new.iter().map(key).collect());
    let (mut sa, mut sb) = (a.clone(), b.clone());
    sa.sort();
    sb.sort();
    if a == b || sa != sb || a.iter().any(|n| !slot_of.contains_key(n)) {
        return None;
    }
    Some(b.iter().zip(a.iter()).map(|(n, o)| (n.clone(), slot_of[o])).collect())
}

/// Системные окна, которые на мгновение становятся активными и не означают «пользователь ушёл из EVE»: панель
/// задач и трей, всплывающие меню (`#32768`), переключатель Alt+Tab / «Представление задач», «Пуск»/поиск,
/// всплывающие подсказки. Пока активно такое окно, видимость миниатюр не меняется (не мигают) и «поверх» не
/// переустанавливается (не перекрывать меню трея и Alt+Tab); после — переустанавливается.
pub const SHELL_TRANSIENT_CLASSES: &[&str] = &[
    "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland",
    "#32768", "MultitaskingViewFrame", "XamlExplorerHostIslandWindow", "TaskSwitcherWnd", "TaskSwitcherOverlayWnd",
    "ForegroundStaging", "Windows.UI.Core.CoreWindow", "Xaml_WindowedPopupClass", "tooltips_class32", "SysShadow",
    "TaskListThumbnailWnd", "TaskListOverlayWnd",
];

pub fn is_shell_transient(class: &str) -> bool {
    SHELL_TRANSIENT_CLASSES.contains(&class)
}

/// Что на переднем плане: `eve` / `ours` (окно Abyss Helper) / `shell` (трей, меню, Alt+Tab; нет окна — тоже) /
/// `other`.
pub fn foreground_kind(fg: u64, is_eve: bool, is_own: bool, class: &str) -> &'static str {
    if fg == 0 || is_shell_transient(class) {
        "shell"
    } else if is_eve {
        "eve"
    } else if is_own {
        "ours"
    } else {
        "other"
    }
}

/// Видима ли миниатюра. `fg` — последнее «настоящее» переднее окно (`eve`/`ours`/`other`; пока активно системное —
/// прежнее). Главное окно Abyss Helper (открыто, свёрнуто, спрятано в трей) на это не влияет само по себе.
pub fn thumb_visible(hide_inactive: bool, hide_active: bool, fg: &str, active: bool) -> bool {
    !(hide_inactive && fg == "other") && !(hide_active && active)
}

/// Места миниатюр в порядке круга при пустых авто-слотах: сохранённое место персонажа (двигали вручную) или первый
/// свободный авто-слот по порядку (см. [`place`]). Опции (поверх, закрепить, подписи, прозрачность…) сюда не
/// входят — от них место и размер не зависят. `names[i]` — персонаж i-й миниатюры (`None` — экран входа, его место
/// не сохраняется).
pub fn arrange(names: &[Option<String>], saved: &HashMap<String, Rect>, w: i32, h: i32, mon: Rect) -> Vec<Rect> {
    let items: Vec<(String, Option<String>)> = names.iter().enumerate().map(|(i, n)| (i.to_string(), n.clone())).collect();
    place(&items, saved, &HashMap::new(), w, h, mon).0
}

/// Порядок миниатюр сменился (те же окна, другой порядок): места переходят к новому порядку — i-я по новому
/// порядку встаёт на место, где стояла i-я по старому (при обмене двух окон их миниатюры меняются местами).
/// `current` — где миниатюры стоят сейчас (имя в нижнем регистре → место; нет — сохранённое). `None` — ни одна
/// миниатюра не двигалась вручную (тогда авто-слоты меняет [`reorder_slots`]) или набор окон другой.
pub fn reorder_layout(old: &[String], new: &[String], saved: &HashMap<String, Rect>, current: &HashMap<String, Rect>) -> Option<HashMap<String, Rect>> {
    let key = |n: &String| n.trim().to_lowercase();
    let mut a: Vec<String> = old.iter().map(key).collect();
    let mut b: Vec<String> = new.iter().map(key).collect();
    if a == b {
        return None;
    }
    a.sort();
    b.sort();
    if a != b || !old.iter().any(|n| saved.contains_key(&key(n))) {
        return None;
    }
    let old_rects: Vec<Rect> = old.iter().map(|n| current.get(&key(n)).or_else(|| saved.get(&key(n))).copied()).collect::<Option<Vec<_>>>()?;
    let mut out = saved.clone();
    for (i, n) in new.iter().enumerate() {
        out.insert(key(n), old_rects[i]);
    }
    Some(out)
}

/// Нормализовать строку горячей клавиши («Ctrl + Shift + F1» → «ctrl+shift+F1»): модификаторы в порядке
/// ctrl, alt, shift, super; клавиша — как `KeyboardEvent.code` («KeyA», «Digit1», «F1», «Numpad1»).
/// `None` — пусто или неразборчиво.
pub fn norm_hotkey(s: &str) -> Option<String> {
    let parts: Vec<String> = s.split('+').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    let (mut ctrl, mut alt, mut shift, mut sup) = (false, false, false, false);
    let mut key: Option<String> = None;
    for p in parts {
        match p.to_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "super" | "win" | "meta" | "cmd" | "command" => sup = true,
            _ => {
                if key.is_some() {
                    return None;
                }
                key = Some(norm_key(&p)?);
            }
        }
    }
    let key = key?;
    let mut out = Vec::new();
    if ctrl {
        out.push("ctrl".to_string());
    }
    if alt {
        out.push("alt".to_string());
    }
    if shift {
        out.push("shift".to_string());
    }
    if sup {
        out.push("super".to_string());
    }
    out.push(key);
    Some(out.join("+"))
}

fn norm_key(k: &str) -> Option<String> {
    let u = k.to_uppercase();
    if u.len() == 1 && u.chars().all(|c| c.is_ascii_uppercase()) {
        return Some(format!("Key{u}"));
    }
    if u.len() == 1 && u.chars().all(|c| c.is_ascii_digit()) {
        return Some(format!("Digit{u}"));
    }
    if let Some(n) = u.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        if (1..=24).contains(&n) {
            return Some(format!("F{n}"));
        }
    }
    let known = [
        "KeyA", "Digit0", "Numpad0", "Backquote", "Minus", "Equal", "BracketLeft", "BracketRight", "Backslash",
        "Semicolon", "Quote", "Comma", "Period", "Slash", "Tab", "Space", "Insert", "Delete", "Home", "End", "PageUp",
        "PageDown", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "NumpadAdd", "NumpadSubtract",
        "NumpadMultiply", "NumpadDivide", "NumpadDecimal", "Pause", "ScrollLock",
    ];
    if let Some(rest) = k.strip_prefix("Key").filter(|r| r.len() == 1 && r.chars().all(|c| c.is_ascii_alphabetic())) {
        return Some(format!("Key{}", rest.to_uppercase()));
    }
    if let Some(rest) = k.strip_prefix("Digit").filter(|r| r.len() == 1 && r.chars().all(|c| c.is_ascii_digit())) {
        return Some(format!("Digit{rest}"));
    }
    if let Some(rest) = k.strip_prefix("Numpad").filter(|r| r.len() == 1 && r.chars().all(|c| c.is_ascii_digit())) {
        return Some(format!("Numpad{rest}"));
    }
    known.iter().find(|x| x.eq_ignore_ascii_case(k)).map(|x| x.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::classify_combat;

    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()
    }

    #[test]
    fn titles() {
        assert_eq!(parse_title("EVE - Main Pilot"), Some(WindowTitle::Char("Main Pilot".into())));
        assert_eq!(parse_title("  EVE - Alt O'Neil-2 "), Some(WindowTitle::Char("Alt O'Neil-2".into())));
        assert_eq!(parse_title("EVE — Третий Пилот"), Some(WindowTitle::Char("Третий Пилот".into())));
        assert_eq!(parse_title("EVE"), Some(WindowTitle::Login));
        assert_eq!(parse_title("EVE Online Launcher"), None);
        assert_eq!(parse_title("EVE Online — Google Chrome"), None, "« — » после «EVE Online» — не имя персонажа");
        assert_eq!(parse_title("EVE-Mon"), None);
        assert_eq!(parse_title("EVE - "), None);
        assert_eq!(parse_title("EVE - <script>"), None);
        assert_eq!(parse_title("Abyss Helper"), None);
    }

    #[test]
    fn link_by_name() {
        let raw = vec![
            RawWindow { id: 10, title: "EVE - Main Pilot".into(), minimized: false },
            RawWindow { id: 11, title: "EVE - alt pilot".into(), minimized: true },
            RawWindow { id: 12, title: "EVE".into(), minimized: false },
            RawWindow { id: 13, title: "EVE - Nobody Logged".into(), minimized: false },
            RawWindow { id: 14, title: "Notepad".into(), minimized: false },
        ];
        let chars = vec![(1, "Main Pilot".to_string()), (2, "Alt Pilot".to_string())];
        let w = link_windows(&raw, &chars, Some(11));
        assert_eq!(w.len(), 4, "блокнот — не EVE");
        assert_eq!((w[0].name.as_deref(), w[0].char_id, w[0].active), (Some("Main Pilot"), Some(1), false));
        assert_eq!((w[1].char_id, w[1].active, w[1].minimized), (Some(2), true, true), "имя без учёта регистра");
        assert_eq!((w[2].name.clone(), w[2].char_id), (None, None), "экран входа");
        assert_eq!((w[3].name.as_deref(), w[3].char_id), (Some("Nobody Logged"), None), "нет логов — только имя");
    }

    fn feed(log: &mut CombatLog, at: &str, line: &str) {
        log.push(t(at), &classify_combat(line));
    }

    #[test]
    fn target_streak_and_dps() {
        let mut l = CombatLog::default();
        // Нергал: дезинтеграторы по Lancer 20 с подряд, дроны — по другой цели (серию не сбивают)
        for s in (0..=20).step_by(2) {
            feed(&mut l, &format!("2026-12-13T10:00:{s:02}"), "400 to Ephialtes Lancer - Light Entropic Disintegrator II - Hits");
        }
        feed(&mut l, "2026-12-13T10:00:19", "50 to Ephialtes Entangler - Hornet EC-300 - Hits");
        let c = l.summary(t("2026-12-13T10:00:21")).unwrap();
        assert_eq!(c.target.as_deref(), Some("Ephialtes Lancer"));
        assert_eq!(c.target_s, 21);
        // за 10 с (11..=20): попадания на 12,14,16,18,20 = 5 × 400 + дроны 50
        assert_eq!(c.out_dps, 205.0);
        assert!(!c.alert());
        // смена цели сбрасывает разгон
        feed(&mut l, "2026-12-13T10:00:23", "380 to Ephialtes Dissipator - Light Entropic Disintegrator II - Hits");
        let c = l.summary(t("2026-12-13T10:00:25")).unwrap();
        assert_eq!((c.target.as_deref(), c.target_s), (Some("Ephialtes Dissipator"), 2));
        // пауза > 8 с по той же цели — серия заново
        feed(&mut l, "2026-12-13T10:00:33", "380 to Ephialtes Dissipator - Light Entropic Disintegrator II - Hits");
        let c = l.summary(t("2026-12-13T10:00:34")).unwrap();
        assert_eq!(c.target_s, 1);
        // перестал стрелять — цели нет; через 20 с без боя — подписи не нужны
        assert_eq!(l.summary(t("2026-12-13T10:00:41")).unwrap().target, None);
        assert_eq!(l.summary(t("2026-12-13T10:00:54")), None);
    }

    #[test]
    fn being_hit_scrammed_neuted() {
        let mut l = CombatLog::default();
        feed(&mut l, "2026-12-13T10:00:00", "Попытка варп-глушения: источник Ephialtes Spearfisher*, цель вы!");
        feed(&mut l, "2026-12-13T10:00:02", "109 ГДж энергии нейтрализовано Ephialtes Dissipator* - Ephialtes Dissipator*");
        feed(&mut l, "2026-12-13T10:00:03", "355 из Ephialtes Lancer* - Раздробил");
        feed(&mut l, "2026-12-13T10:00:04", "145 from Ephialtes Lancer - Hits");
        let c = l.summary(t("2026-12-13T10:00:05")).unwrap();
        assert!(c.hit && c.scram && c.neut && c.alert());
        assert_eq!(c.in_dps, 100.0, "(355 + 145) / 5 с");
        // урон старше 5 с не считается, скрам держится 12 с
        let c = l.summary(t("2026-12-13T10:00:10")).unwrap();
        assert!(!c.hit && c.scram && c.neut);
        assert_eq!(c.in_dps, 0.0);
        let c = l.summary(t("2026-12-13T10:00:13")).unwrap();
        assert!(!c.scram && c.neut, "скрам был 13 с назад, нейт — 11");
        assert!(!l.summary(t("2026-12-13T10:00:15")).unwrap().alert());
    }

    #[test]
    fn other_target_and_most_hit() {
        let mk = |tg: Option<&str>, dps: f64| CharCombat { target: tg.map(String::from), in_dps: dps, hit: dps > 0.0, ..Default::default() };
        let (mut a, mut b, mut c) = (mk(Some("Lancer"), 0.0), mk(Some("Lancer"), 120.0), mk(Some("Entangler"), 300.0));
        mark_other_target(&mut [&mut a, &mut b, &mut c]);
        assert_eq!((a.other_target, b.other_target, c.other_target), (false, false, true));
        // двое на разных целях — ничья, никого не помечаем; не стреляющий — не «другая цель»
        let (mut d, mut e, mut f) = (mk(Some("Lancer"), 0.0), mk(Some("Entangler"), 0.0), mk(None, 0.0));
        mark_other_target(&mut [&mut d, &mut e, &mut f]);
        assert!(!d.other_target && !e.other_target && !f.other_target);

        assert_eq!(most_hit(&[("A", Some(&a)), ("B", Some(&b)), ("C", Some(&c))]), Some("C"));
        let s = CharCombat { scram: true, ..Default::default() };
        assert_eq!(most_hit(&[("A", Some(&a)), ("B", None), ("S", Some(&s))]), Some("S"), "никого не бьют — к скрамленному");
        assert_eq!(most_hit(&[("A", Some(&a)), ("B", None)]), None, "никого не бьют — не переключаем");
    }

    #[test]
    fn cycle_order() {
        let present = vec!["Charlie".to_string(), "alpha".to_string(), "Bravo".to_string()];
        let order = vec!["Bravo".to_string(), "Ghost".to_string(), "Charlie".to_string()];
        let l = cycle_list(&order, &present);
        assert_eq!(l, vec!["Bravo", "Charlie", "alpha"]);
        assert_eq!(cycle_next(&l, Some("Bravo"), true).as_deref(), Some("Charlie"));
        assert_eq!(cycle_next(&l, Some("alpha"), true).as_deref(), Some("Bravo"), "по кругу");
        assert_eq!(cycle_next(&l, Some("Bravo"), false).as_deref(), Some("alpha"));
        assert_eq!(cycle_next(&l, None, true).as_deref(), Some("Bravo"), "активно не EVE — первый");
        assert_eq!(cycle_next(&l, None, false).as_deref(), Some("alpha"));
        assert_eq!(cycle_next(&["Solo".to_string()], Some("Solo"), true), None);
        assert_eq!(cycle_next(&[], None, true), None);
    }

    #[test]
    fn geometry() {
        let slot = Rect { x: 2, y: 20, w: 316, h: 160 };
        let r = fit_rect(slot, 1920, 1080);
        assert_eq!(r, Rect { x: 18, y: 20, w: 284, h: 160 });
        assert_eq!(fit_rect(slot, 0, 0), slot);
        // окно 320×200, подписи и рамка — 4 по ширине, 40 по высоте; источник 16:9 → область 316×178
        assert_eq!(snap_height(320, 200, 316, 160, 1920, 1080), 178 + 40);
        let m = Rect { x: 0, y: 0, w: 1920, h: 1080 };
        assert_eq!(default_rect(0, 320, 200, m), Rect { x: 420, y: 8, w: 320, h: 200 });
        assert_eq!(default_rect(1, 320, 200, m).x, 420 + 328);
        assert_eq!(default_rect(4, 320, 200, m).y, 8 + 208, "пятая — во втором ряду");
    }

    #[test]
    fn arrange_and_reorder() {
        let m = Rect { x: 0, y: 0, w: 1920, h: 1080 };
        let n = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        let some = |v: &[&str]| v.iter().map(|x| Some(x.to_string())).collect::<Vec<Option<String>>>();
        let empty = HashMap::new();
        // авто-раскладка: ряд в порядке круга
        let r = arrange(&some(&["A", "B", "C"]), &empty, 320, 210, m);
        assert_eq!(r, (0..3).map(|i| default_rect(i, 320, 210, m)).collect::<Vec<_>>());
        assert_eq!(arrange(&some(&["B", "A", "C"]), &empty, 320, 210, m)[0], r[0], "B встала первой");
        let cur = |v: &[(&str, Rect)]| v.iter().map(|(k, r)| (k.to_string(), *r)).collect::<HashMap<String, Rect>>();
        assert_eq!(reorder_layout(&n(&["A", "B", "C"]), &n(&["B", "A", "C"]), &empty, &cur(&[])), None);
        // A и B двигали вручную, C — на авто-месте; обмен A↔B — их места меняются, C — на месте
        let ra = Rect { x: 100, y: 700, w: 400, h: 240 };
        let rb = Rect { x: 600, y: 700, w: 300, h: 180 };
        let saved: HashMap<String, Rect> = [("a".to_string(), ra), ("b".to_string(), rb)].into();
        let rc = default_rect(0, 320, 210, m);
        assert_eq!(arrange(&some(&["A", "B", "C"]), &saved, 320, 210, m), vec![ra, rb, rc], "C — в первом свободном слоте");
        let now = cur(&[("a", ra), ("b", rb), ("c", rc)]);
        let out = reorder_layout(&n(&["A", "B", "C"]), &n(&["B", "A", "C"]), &saved, &now).unwrap();
        assert_eq!((out["b"], out["a"], out["c"]), (ra, rb, rc));
        // C ↔ A: C встаёт на место A, A — на место C
        let out = reorder_layout(&n(&["A", "B", "C"]), &n(&["C", "B", "A"]), &saved, &now).unwrap();
        assert_eq!((out["c"], out["b"], out["a"]), (ra, rb, rc));
        // другой набор окон — не трогаем; тот же порядок — не трогаем
        assert_eq!(reorder_layout(&n(&["A", "B"]), &n(&["B", "A", "C"]), &saved, &now), None);
        assert_eq!(reorder_layout(&n(&["A", "B"]), &n(&["a", "B"]), &saved, &now), None);
        // экран входа — авто-слот, без сохранения
        assert_eq!(arrange(&[None, Some("A".into())], &saved, 320, 210, m), vec![default_rect(0, 320, 210, m), ra]);
        // без сохранённых мест обмен A↔B меняет их авто-слоты
        let slots: HashMap<String, usize> = [("a".to_string(), 0), ("b".to_string(), 1), ("c".to_string(), 2)].into();
        let out = reorder_slots(&n(&["A", "B", "C"]), &n(&["B", "A", "C"]), &slots).unwrap();
        assert_eq!((out["b"], out["a"], out["c"]), (0, 1, 2));
        assert_eq!(reorder_slots(&n(&["A", "B", "C"]), &n(&["A", "B", "C"]), &slots), None);
        assert_eq!(reorder_slots(&n(&["A", "B"]), &n(&["B", "C"]), &slots), None);
    }

    /// 0.5.1: окно EVE грузит персонажа («EVE» → «EVE - Имя») — миниатюра не прыгает.
    #[test]
    fn login_window_gets_name_without_jump() {
        let m = Rect { x: 0, y: 0, w: 1920, h: 1040 };
        let (w, h) = (320, 210);
        let ra = Rect { x: 200, y: 600, w: 400, h: 260 };
        let saved: HashMap<String, Rect> = [("a".to_string(), ra)].into();
        let it = |v: &[(&str, Option<&str>)]| v.iter().map(|(l, n)| (l.to_string(), n.map(str::to_string))).collect::<Vec<_>>();
        // экран входа скрыт (по умолчанию): окно получило имя A — сразу на сохранённом месте A
        let (r, slots) = place(&it(&[("w1", Some("A"))]), &saved, &HashMap::new(), w, h, m);
        assert_eq!(r, vec![ra]);
        assert!(slots.is_empty());
        // B без сохранённого места — первый свободный слот; потом C — следующий; B не двигается
        let (r1, s1) = place(&it(&[("w1", Some("A")), ("w2", Some("B"))]), &saved, &slots, w, h, m);
        assert_eq!(r1[1], default_rect(0, w, h, m));
        let (r2, s2) = place(&it(&[("w1", Some("A")), ("w3", Some("C")), ("w2", Some("B"))]), &saved, &s1, w, h, m);
        assert_eq!((r2[2], r2[1]), (r1[1], default_rect(1, w, h, m)), "C встала в порядке круга перед B, но B не прыгнула");
        // B ушла — её слот свободен, C на месте; новое окно D занимает освободившийся
        let (r3, s3) = place(&it(&[("w1", Some("A")), ("w3", Some("C"))]), &saved, &s2, w, h, m);
        assert_eq!(r3[1], r2[1]);
        let (r4, _) = place(&it(&[("w1", Some("A")), ("w3", Some("C")), ("w4", Some("D"))]), &saved, &s3, w, h, m);
        assert_eq!((r4[1], r4[2]), (r2[1], default_rect(0, w, h, m)));

        // опция «Показывать окна экрана входа»: миниатюра экрана входа занимает слот
        let (l0, ls) = place(&it(&[("w5", None), ("w6", None)]), &saved, &HashMap::new(), w, h, m);
        assert_eq!(l0, vec![default_rect(0, w, h, m), default_rect(1, w, h, m)]);
        // w5 вошёл персонажем A (место есть) — переезжает на него; w6 — персонажем E (места нет) — остаётся
        let (l1, ls1) = place(&it(&[("w5", Some("A")), ("w6", Some("E"))]), &saved, &ls, w, h, m);
        assert_eq!(l1, vec![ra, default_rect(1, w, h, m)]);
        assert_eq!(ls1.get("w6"), Some(&1));
        // слот 0 освободился — следующая новая миниатюра займёт его
        let (l2, _) = place(&it(&[("w5", Some("A")), ("w6", Some("E")), ("w7", None)]), &saved, &ls1, w, h, m);
        assert_eq!(l2[2], default_rect(0, w, h, m));
        // авто-слот, перекрытый сохранённым местом показанной миниатюры, пропускается
        let over: HashMap<String, Rect> = [("a".to_string(), default_rect(0, w, h, m))].into();
        let (l3, _) = place(&it(&[("w1", Some("A")), ("w2", Some("B"))]), &over, &HashMap::new(), w, h, m);
        assert_eq!(l3[1], default_rect(1, w, h, m));
    }

    /// Миниатюр сколько угодно: 5–10 окон переносятся на следующий ряд и не выходят за рабочую область монитора
    /// (в т.ч. на маленьком мониторе, на втором мониторе слева, и когда сетка заполнена).
    #[test]
    fn many_thumbs_stay_on_screen() {
        let inside = |r: Rect, m: Rect| r.x >= m.x && r.y >= m.y && r.x + r.w <= m.x + m.w && r.y + r.h <= m.y + m.h;
        let monitors = [
            Rect { x: 0, y: 0, w: 1920, h: 1040 },    // 1080p без панели задач
            Rect { x: -1920, y: 0, w: 1920, h: 1040 }, // слева от основного
            Rect { x: 0, y: 0, w: 1366, h: 728 },      // ноутбук
            Rect { x: 0, y: 40, w: 2560, h: 1400 },    // панель задач сверху
            Rect { x: 0, y: 0, w: 800, h: 600 },
        ];
        for m in monitors {
            for (w, h) in [(320, 210), (480, 300), (200, 130), (700, 450)] {
                let names: Vec<Option<String>> = (0..10).map(|i| Some(format!("P{i}"))).collect();
                let r = arrange(&names, &HashMap::new(), w, h, m);
                let cap = grid_capacity(w, h, m);
                for (i, x) in r.iter().enumerate() {
                    assert!(inside(*x, m), "{m:?} {w}x{h} #{i}: {x:?}");
                    for (j, y) in r.iter().enumerate().take(i) {
                        if i < cap {
                            assert!(!intersects(*x, *y), "{m:?} {w}x{h}: #{j} и #{i} накладываются, пока сетка не заполнена");
                        }
                    }
                }
                // все места разные (кроме вырожденного случая: миниатюра почти во весь экран)
                for i in (0..r.len()).filter(|_| w * 2 <= m.w) {
                    for j in 0..i {
                        assert_ne!(r[i], r[j], "{m:?} {w}x{h}: #{i} == #{j}");
                    }
                }
            }
        }
        // 1080p, 320×210: 4 в ряд правее оверлея, пятая — во втором ряду под первой
        let m = monitors[0];
        let r = arrange(&(0..10).map(|i| Some(format!("P{i}"))).collect::<Vec<_>>(), &HashMap::new(), 320, 210, m);
        assert_eq!((r[4].x, r[4].y), (r[0].x, r[0].y + 218));
        assert!(r.iter().all(|x| x.x >= OVERLAY_W));
    }

    /// Регресс 0.4.0 («миниатюры улетают при смене опций»): место и размер зависят только от порядка и
    /// сохранённых мест — переключение любой опции их не меняет.
    #[test]
    fn options_do_not_move_thumbs() {
        use crate::MultiboxSettings;
        let m = Rect { x: -1920, y: 0, w: 1920, h: 1040 };
        let saved: HashMap<String, Rect> = [("a".to_string(), Rect { x: -1500, y: 600, w: 480, h: 300 })].into();
        let names = vec![Some("A".to_string()), Some("B".to_string()), None];
        let base = MultiboxSettings { enabled: true, ..Default::default() };
        let geo = |s: &MultiboxSettings| arrange(&names, &saved, s.width as i32, s.height as i32, m);
        let before = geo(&base);
        let variants: Vec<MultiboxSettings> = vec![
            MultiboxSettings { always_on_top: !base.always_on_top, ..base.clone() },
            MultiboxSettings { locked: !base.locked, ..base.clone() },
            MultiboxSettings { labels: !base.labels, ..base.clone() },
            MultiboxSettings { opacity: 0.3, ..base.clone() },
            MultiboxSettings { keep_ratio: !base.keep_ratio, ..base.clone() },
            MultiboxSettings { hide_active: !base.hide_active, ..base.clone() },
            MultiboxSettings { hide_inactive: !base.hide_inactive, ..base.clone() },
        ];
        for v in &variants {
            assert_eq!(geo(v), before, "{v:?}");
        }
    }

    /// Трей, меню трея, Alt+Tab, панель задач — не «чужое окно»: миниатюры не прячутся и не мигают.
    #[test]
    fn shell_windows_are_transient() {
        for c in ["Shell_TrayWnd", "NotifyIconOverflowWindow", "#32768", "MultitaskingViewFrame", "XamlExplorerHostIslandWindow", "TaskSwitcherWnd"] {
            assert_eq!(foreground_kind(5, false, false, c), "shell", "{c}");
        }
        assert_eq!(foreground_kind(0, false, false, ""), "shell", "нет переднего окна (переход)");
        assert_eq!(foreground_kind(5, true, false, "trinityWindow"), "eve");
        assert_eq!(foreground_kind(5, false, true, "Tauri Window"), "ours");
        assert_eq!(foreground_kind(5, false, false, "Chrome_WidgetWin_1"), "other");
        assert!(thumb_visible(true, false, "eve", false) && thumb_visible(true, false, "ours", false));
        assert!(!thumb_visible(true, false, "other", false) && thumb_visible(false, false, "other", false));
        assert!(!thumb_visible(false, true, "eve", true));
    }

    #[test]
    fn hotkeys() {
        assert_eq!(norm_hotkey("Shift + Ctrl + f1").as_deref(), Some("ctrl+shift+F1"));
        assert_eq!(norm_hotkey("alt+1").as_deref(), Some("alt+Digit1"));
        assert_eq!(norm_hotkey("ctrl+KeyQ").as_deref(), Some("ctrl+KeyQ"));
        assert_eq!(norm_hotkey("Numpad3").as_deref(), Some("Numpad3"));
        assert_eq!(norm_hotkey("ctrl+backquote").as_deref(), Some("ctrl+Backquote"));
        assert_eq!(norm_hotkey("ctrl+shift"), None);
        assert_eq!(norm_hotkey("ctrl+a+b"), None);
        assert_eq!(norm_hotkey(""), None);
    }
}
