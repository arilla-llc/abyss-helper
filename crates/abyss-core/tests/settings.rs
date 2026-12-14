// settings.json прежних версий читается: новые поля (тема, язык, звук) получают значения по умолчанию.
use abyss_core::{Settings, SoundSettings, SOUNDS_REV};

#[test]
fn old_settings_json_reads_with_defaults() {
    let old = r#"{"logs_dir":"D:\\EVE\\logs","overlay_opacity":0.8,"sharing_enabled":false,"share_anonymous":true,
        "share_server":null,"esi_client_id":null,"esi_contact":null,"current_filament":null,"cargo_clipboard":true}"#;
    let s: Settings = serde_json::from_str(old).unwrap();
    assert_eq!(s.logs_dir.as_deref(), Some("D:\\EVE\\logs"));
    assert_eq!(s.theme, "dark");
    assert_eq!(s.language, "auto");
    assert_eq!(s.sounds, SoundSettings::default());
    assert_eq!(s.window_dark(), Some(true));
    let kinds: Vec<_> = s.sounds.alerts.iter().map(|a| a.kind.as_str()).collect();
    assert_eq!(kinds, ["time_left", "time_left", "time_left", "time_left", "forecast_danger", "room_over_avg", "run_end_copy", "supply_low"]);
    assert!(s.sounds.enabled && s.sounds.voice);
    // до 0.3.0 — заглушки sharing_enabled/share_anonymous/share_server: отбрасываются, обмен выключен
    assert_eq!(s.sharing, abyss_core::SharingSettings::default());
    assert!(!s.sharing.enabled);
    assert_eq!((s.sharing.mode.as_str(), s.sharing.server_url.as_str()), ("ask", ""));
    assert!(s.sharing.blocks.combat && s.sharing.blocks.fit && s.sharing.blocks.loot);
    assert_eq!(s.sharing.display_name, None);
    let back = serde_json::to_value(&s).unwrap();
    assert!(back.get("sharing_enabled").is_none() && back["sharing"]["enabled"] == false);
}

#[test]
fn sharing_partial_fields_use_defaults() {
    let s: Settings = serde_json::from_str(r#"{"sharing":{"enabled":true,"blocks":{"loot":false}}}"#).unwrap();
    assert!(s.sharing.enabled);
    assert_eq!(s.sharing.mode, "ask");
    assert!(s.sharing.blocks.combat && s.sharing.blocks.fit && !s.sharing.blocks.loot);
}

#[test]
fn partial_sounds_and_unknown_fields_survive() {
    let j = r#"{"theme":"system","language":"de","sounds":{"volume":0.3,"alerts":[{"kind":"time_left","minutes":7},
        {"kind":"room_over_avg","enabled":true,"percent":25,"future":"x"}]}}"#;
    let s: Settings = serde_json::from_str(j).unwrap();
    assert_eq!(s.window_dark(), None);
    assert!(s.sounds.enabled, "не указано — включено");
    assert_eq!(s.sounds.volume, 0.3);
    assert_eq!(s.sounds.alerts.len(), 2);
    assert!(s.sounds.alerts[0].enabled);
    assert_eq!(s.sounds.alerts[0].minutes, Some(7.0));
    let back = serde_json::to_value(&s).unwrap();
    assert_eq!(back["sounds"]["alerts"][1]["future"], "x");
    assert!(back["sounds"]["alerts"][0].get("percent").is_none());
    let light: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
    assert_eq!(light.window_dark(), Some(false));
}

#[test]
fn settings_020_read_with_sound_presets_defaults() {
    // settings.json версии 0.2.0: звук без пресетов, голосов и своих файлов
    let v020 = r#"{"theme":"dark","language":"ru","sounds":{"enabled":true,"volume":0.5,"voice":true,
        "alerts":[{"kind":"time_left","enabled":true,"minutes":5},{"kind":"forecast_danger","enabled":true}]}}"#;
    let s: Settings = serde_json::from_str(v020).unwrap();
    assert_eq!(s.sounds.preset, "rock", "0.2.0 — пресетов не было: новый по умолчанию");
    assert_eq!(s.sounds.rev, SOUNDS_REV);
    assert_eq!(s.sounds.voice_name, None);
    assert_eq!(s.sounds.voice_rate, 1.0);
    assert_eq!(s.sounds.voice_pitch, 1.0);
    assert!(s.sounds.custom.is_empty());
    assert!(s.sounds.voice);
    assert_eq!(s.sounds.alerts[0].sound, None);
    // не пишем лишнего: sound у уведомления без своего звука не сериализуется
    let back = serde_json::to_value(&s).unwrap();
    assert!(back["sounds"]["alerts"][0].get("sound").is_none());
}

#[test]
fn sound_presets_voice_and_custom_round_trip() {
    let j = r#"{"sounds":{"preset":"klaxon","voice":false,"voice_name":"Microsoft Irina - Russian (Russia)",
        "voice_rate":1.3,"voice_pitch":0.8,"custom":[{"id":"0123456789abcdef0123456789abcdef.wav","name":"Кэп, валим!.wav"}],
        "alerts":[{"kind":"time_left","minutes":1,"sound":"custom:0123456789abcdef0123456789abcdef.wav"},
                  {"kind":"forecast_danger","sound":"siren"}]}}"#;
    let s: Settings = serde_json::from_str(j).unwrap();
    assert_eq!(s.sounds.preset, "klaxon");
    assert!(!s.sounds.voice, "«только сигнал»");
    assert_eq!(s.sounds.voice_name.as_deref(), Some("Microsoft Irina - Russian (Russia)"));
    assert_eq!(s.sounds.voice_rate, 1.3);
    assert_eq!(s.sounds.custom.len(), 1);
    assert_eq!(s.sounds.custom[0].name, "Кэп, валим!.wav");
    assert_eq!(s.sounds.alerts[0].sound.as_deref(), Some("custom:0123456789abcdef0123456789abcdef.wav"));
    assert_eq!(s.sounds.alerts[1].sound.as_deref(), Some("siren"));
    assert!(s.sounds.alerts[1].extra.is_empty(), "sound — своё поле, не в extra");
    let again: Settings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
    assert_eq!(again.sounds, s.sounds);
}

#[test]
fn preset_default_is_rock() {
    let d = SoundSettings::default();
    assert_eq!(d.preset, "rock");
    assert_eq!(d.rev, SOUNDS_REV);
    let back = serde_json::to_value(&d).unwrap();
    assert_eq!(back["rev"], SOUNDS_REV);
    assert_eq!(back["preset"], "rock");
}

#[test]
fn settings_021_default_soft_migrates_to_rock() {
    // 0.2.1 всегда писал preset (по умолчанию «soft»), rev не было: отличить от явного выбора нельзя → rock
    let v021 = r#"{"sounds":{"enabled":true,"volume":0.7,"voice":true,"preset":"soft","voice_name":null,
        "voice_rate":1.0,"voice_pitch":1.0,"custom":[],"alerts":[{"kind":"time_left","enabled":true,"minutes":5}]}}"#;
    let s: Settings = serde_json::from_str(v021).unwrap();
    assert_eq!(s.sounds.preset, "rock");
    assert_eq!(s.sounds.rev, SOUNDS_REV);
    assert_eq!(s.sounds.volume, 0.7);
    assert_eq!(s.sounds.alerts.len(), 1);
    // миграция однократная: после записи «soft» уже не трогается
    let again: Settings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
    assert_eq!(again.sounds, s.sounds);
}

#[test]
fn explicit_presets_survive_migration() {
    // 0.2.1, явно выбран не-умолчательный пресет — не трогаем
    for p in ["alarm", "siren", "klaxon", "radar"] {
        let j = format!(r#"{{"sounds":{{"preset":"{p}"}}}}"#);
        let s: Settings = serde_json::from_str(&j).unwrap();
        assert_eq!(s.sounds.preset, p);
        assert_eq!(s.sounds.rev, SOUNDS_REV);
    }
    // 0.2.2+: «soft», выбранный пользователем (rev = 2), остаётся
    let s: Settings = serde_json::from_str(r#"{"sounds":{"rev":2,"preset":"soft"}}"#).unwrap();
    assert_eq!(s.sounds.preset, "soft");
    // 0.2.2+: «rock» остаётся
    let s: Settings = serde_json::from_str(r#"{"sounds":{"rev":2,"preset":"rock"}}"#).unwrap();
    assert_eq!(s.sounds.preset, "rock");
}

#[test]
fn startup_flags_default_and_round_trip() {
    let d = Settings::default();
    assert!(!d.start_minimized, "по умолчанию главное окно показывается при запуске");
    assert!(!d.first_run);
    // settings.json 0.2.0 — без новых полей: окно показывается, блок «первый запуск» не появляется у старых пользователей
    let old: Settings = serde_json::from_str(r#"{"theme":"dark","language":"ru"}"#).unwrap();
    assert!(!old.start_minimized && !old.first_run);
    let s: Settings = serde_json::from_str(r#"{"start_minimized":true,"first_run":true}"#).unwrap();
    assert!(s.start_minimized && s.first_run);
    let back = serde_json::to_value(&s).unwrap();
    assert_eq!(back["start_minimized"], true);
    assert_eq!(back["first_run"], true);
}

/// 0.4.0: мультибокс — старые settings.json без раздела читаются (выключен, скрывать при чужом окне — да);
/// частичный раздел дополняется значениями по умолчанию.
#[test]
fn multibox_defaults_and_partial() {
    let s: Settings = serde_json::from_str(r#"{"logs_dir":null}"#).unwrap();
    assert_eq!(s.multibox, abyss_core::MultiboxSettings::default());
    assert!(!s.multibox.enabled && s.multibox.hide_inactive && !s.multibox.hide_active && s.multibox.labels);
    let s: Settings = serde_json::from_str(
        r#"{"multibox":{"enabled":true,"order":["B","A"],"chars":[{"name":"A","hotkey":"ctrl+Digit1"},{"name":"B","show":false}]}}"#,
    )
    .unwrap();
    let m = &s.multibox;
    assert!(m.enabled && m.always_on_top && m.keep_ratio);
    assert_eq!(m.char("a").unwrap().hotkey.as_deref(), Some("ctrl+Digit1"));
    assert!(m.shows(Some("A")) && !m.shows(Some("b")) && m.shows(Some("Unknown")));
    // 0.5.1: окна экрана входа по умолчанию без миниатюры, опция включает
    assert!(!m.shows(None) && !m.show_login);
    let on = abyss_core::MultiboxSettings { show_login: true, ..m.clone() };
    assert!(on.shows(None));
}

/// 0.5.0: «Системы» — старые settings.json без раздела: база не задана, радиус 5, только хайсек, сбор включён;
/// частичный раздел дополняется; JSON плоский (фильтры рядом с `collect`).
#[test]
fn systems_defaults_and_partial() {
    let s: Settings = serde_json::from_str(r#"{"logs_dir":null}"#).unwrap();
    let q = &s.systems.query;
    assert!(s.systems.collect && q.base.is_none() && q.radius == 5 && q.only_highsec && !q.only_station && !q.highsec_route);
    let s: Settings = serde_json::from_str(r#"{"systems":{"base":30000142,"radius":3,"highsec_route":true}}"#).unwrap();
    assert_eq!(s.systems.query.base, Some(30000142));
    assert_eq!(s.systems.query.radius, 3);
    assert!(s.systems.query.highsec_route && s.systems.query.only_highsec && s.systems.collect);
    let back = serde_json::to_value(&s).unwrap();
    assert_eq!(back["systems"]["base"], 30000142);
    assert_eq!(back["systems"]["collect"], true);
}

#[test]
fn settings_051_sharing_and_systems_read_unchanged() {
    // settings.json 0.5.1: обмен включён в режиме «только вручную», «Системы» без выбора персонажа маршрута
    let v051 = r#"{"sharing":{"enabled":true,"server_url":"","mode":"off","blocks":{"combat":true,"fit":false,"loot":true},"display_name":"Nick"},
        "systems":{"collect":false,"base":30002659,"radius":7,"only_highsec":true,"min_sec":0.7,"only_station":true,"highsec_route":false}}"#;
    let s: Settings = serde_json::from_str(v051).unwrap();
    assert!(s.sharing.enabled);
    assert_eq!((s.sharing.mode.as_str(), s.sharing.display_name.as_deref()), ("off", Some("Nick")));
    assert!(s.sharing.blocks.combat && !s.sharing.blocks.fit && s.sharing.blocks.loot);
    assert_eq!(s.systems.route_char, None);
    assert!(!s.systems.collect);
    assert_eq!((s.systems.query.base, s.systems.query.radius), (Some(30002659), 7));
    // 0.6.0: запомненный персонаж для «Маршрут в игре» — рядом с фильтрами, остальное не трогает
    let mut next = s.clone();
    next.systems.route_char = Some(90000001);
    let back = serde_json::to_value(&next).unwrap();
    assert_eq!(back["systems"]["route_char"], 90000001);
    assert_eq!(back["systems"]["radius"], 7);
    let again: Settings = serde_json::from_value(back).unwrap();
    assert_eq!(again.systems, next.systems);
}
