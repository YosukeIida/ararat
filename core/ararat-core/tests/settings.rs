use ararat_core::model::{Kind, LittleWindowDevice, LittleWindowHotKey, LittleWindowOpenIn, Op, Record, Settings, SiteDefaults, SitePermissionValue, SpaceScrollDirection, Theme, Workspace};

#[test]
fn a_fresh_workspace_shows_the_new_tab_row_and_stores_no_record_for_it() {
    assert!(Workspace::default().settings.new_tab_row_shown);
    assert_eq!(Workspace::default().settings, Settings::default());
    assert!(!Workspace::default().to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));
}

#[test]
fn turning_the_new_tab_row_off_writes_one_synced_record_and_a_reset_deletes_it() {
    let mut ws = Workspace::default();
    let ops = ws.set_new_tab_row_shown(false);
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))] if !settings.new_tab_row_shown));
    assert!(!ws.settings.new_tab_row_shown);
    let mut peer = Workspace::default();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    // The change is a workspace record, so a sync carries it.
    assert!(ws.to_ops().iter().any(|op|
        matches!(op, Op::Put(Record::Settings(Settings { new_tab_row_shown: false, .. })))));
    // Setting the value it already holds writes nothing.
    let before = ws.clone();
    assert!(ws.set_new_tab_row_shown(false).is_empty());
    assert_eq!(ws, before);
    // Back to the built-in value: a tombstone, not a row restating the default.
    let reset = ws.set_new_tab_row_shown(true);
    assert!(matches!(&reset[..], [Op::Delete(Kind::Settings, id)] if id == "workspace"));
    assert_eq!(ws.settings, Settings::default());
    assert!(!ws.to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));
    let mut peer = peer;
    for op in &reset { peer.apply(op); }
    assert_eq!(peer, ws);
}

// U27d: the Tooltips switch (D4) is the same synced settings record, on by default.
#[test]
fn tooltips_start_on_and_turning_them_off_writes_one_synced_record() {
    assert!(Workspace::default().settings.tooltips_shown);
    assert!(!Workspace::default().to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));
    let mut ws = Workspace::default();
    let ops = ws.set_tooltips_shown(false);
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))] if !settings.tooltips_shown));
    assert!(!ws.settings.tooltips_shown);
    // The record reads back: a peer that applies it and a store that replays it agree.
    let mut peer = Workspace::default();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    assert!(ws.to_ops().iter().any(|op|
        matches!(op, Op::Put(Record::Settings(Settings { tooltips_shown: false, .. })))));
    // The same value again writes nothing; the New Tab row and the direction stay untouched.
    let before = ws.clone();
    assert!(ws.set_tooltips_shown(false).is_empty());
    assert_eq!(ws, before);
    assert!(ws.settings.new_tab_row_shown && ws.settings.space_scroll_direction == SpaceScrollDirection::Natural);
    // Back to the built-in value: a tombstone, not a row restating the default.
    let reset = ws.set_tooltips_shown(true);
    assert!(matches!(&reset[..], [Op::Delete(Kind::Settings, id)] if id == "workspace"));
    assert_eq!(ws.settings, Settings::default());
    assert!(!ws.to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));
    let mut peer = peer;
    for op in &reset { peer.apply(op); }
    assert_eq!(peer, ws);
}

// U27c: one sideways scroll direction for every device, Natural by default (D3).
#[test]
fn a_fresh_workspace_scrolls_naturally_and_stores_no_record_for_it() {
    assert_eq!(Workspace::default().settings.space_scroll_direction, SpaceScrollDirection::Natural);
    assert!(!Workspace::default().to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));
}

#[test]
fn reversing_the_scroll_direction_writes_one_synced_record_and_a_reset_deletes_it() {
    let mut ws = Workspace::default();
    let ops = ws.set_space_scroll_direction(SpaceScrollDirection::Reversed);
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))]
        if settings.space_scroll_direction == SpaceScrollDirection::Reversed));
    assert_eq!(ws.settings.space_scroll_direction, SpaceScrollDirection::Reversed);
    // The record reads back: a peer that applies it and a store that replays it agree.
    let mut peer = Workspace::default();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    assert!(ws.to_ops().iter().any(|op| matches!(op,
        Op::Put(Record::Settings(Settings { space_scroll_direction: SpaceScrollDirection::Reversed, .. })))));
    // The same value again writes nothing.
    let before = ws.clone();
    assert!(ws.set_space_scroll_direction(SpaceScrollDirection::Reversed).is_empty());
    assert_eq!(ws, before);
    // Back to Natural: a tombstone, and the New Tab row's own value rides in the same record.
    let reset = ws.set_space_scroll_direction(SpaceScrollDirection::Natural);
    assert!(matches!(&reset[..], [Op::Delete(Kind::Settings, id)] if id == "workspace"));
    assert_eq!(ws.settings, Settings::default());
    let mut peer = peer;
    for op in &reset { peer.apply(op); }
    assert_eq!(peer, ws);
}

#[test]
fn the_three_settings_share_one_synced_record() {
    let mut ws = Workspace::default();
    ws.set_new_tab_row_shown(false);
    ws.set_space_scroll_direction(SpaceScrollDirection::Reversed);
    ws.set_tooltips_shown(false);
    let ops = ws.to_ops();
    let records = ops.iter().filter(|op| matches!(op, Op::Put(Record::Settings(_)))).count();
    assert_eq!(records, 1);
    // Turning the New Tab row back on keeps the reversed direction and the hidden tooltips.
    let ops = ws.set_new_tab_row_shown(true);
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))]
        if settings.new_tab_row_shown && settings.space_scroll_direction == SpaceScrollDirection::Reversed
            && !settings.tooltips_shown));
}

// A value the core does not know is refused when the record is parsed, so a future device's
// direction never reads as one of today's two.
#[test]
fn an_unknown_scroll_direction_is_refused() {
    let parsed = Record::parse(Kind::Settings, "workspace", r#"{"space_scroll_direction":"Sideways"}"#);
    assert!(parsed.is_err());
    let parsed = Record::parse(Kind::Settings, "workspace", r#"{"space_scroll_direction":"Reversed"}"#);
    assert!(matches!(parsed, Ok(Record::Settings(Settings { space_scroll_direction: SpaceScrollDirection::Reversed, .. }))));
}

// U27k D5: the Theme is one synced record, System by default, and a reset is a tombstone. The
// stored value reads back on a peer that applies the op, which is what the FFI's reopen test checks
// against the store.
#[test]
fn the_theme_starts_at_system_and_writes_one_synced_record() {
    assert_eq!(Workspace::default().settings.theme, Theme::System);
    assert!(!Workspace::default().to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));
    let mut ws = Workspace::default();
    let ops = ws.set_theme(Theme::Dark);
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))] if settings.theme == Theme::Dark));
    assert_eq!(ws.settings.theme, Theme::Dark);
    let mut peer = Workspace::default();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    assert!(ws.to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(Settings { theme: Theme::Dark, .. })))));
    // The same value again writes nothing; the other settings are untouched.
    let before = ws.clone();
    assert!(ws.set_theme(Theme::Dark).is_empty());
    assert_eq!(ws, before);
    assert!(ws.settings.new_tab_row_shown && ws.settings.tooltips_shown);
    // Light replaces Dark in the same one record, and System again is a tombstone.
    let ops = ws.set_theme(Theme::Light);
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))] if settings.theme == Theme::Light));
    let reset = ws.set_theme(Theme::System);
    assert!(matches!(&reset[..], [Op::Delete(Kind::Settings, id)] if id == "workspace"));
    assert_eq!(ws.settings, Settings::default());
    assert!(!ws.to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));
    let mut peer = peer;
    for op in &reset { peer.apply(op); }
    assert_eq!(peer, ws);
}

// A theme this build does not know is refused when the record is parsed (as the direction is).
#[test]
fn an_unknown_theme_is_refused() {
    assert!(Record::parse(Kind::Settings, "workspace", r#"{"theme":"Sepia"}"#).is_err());
    let parsed = Record::parse(Kind::Settings, "workspace", r#"{"theme":"Dark"}"#);
    assert!(matches!(parsed, Ok(Record::Settings(Settings { theme: Theme::Dark, .. }))));
}

// U27w W1: the Websites pane's eight defaults are one synced record; Ask is the built-in value
// except for pop-ups (Block) and sound (Allow), a change writes that record, and a reset is a
// tombstone. The core record is what the app pushes into Chromium, so the values round-trip.
#[test]
fn the_site_defaults_start_at_the_boards_values_and_write_one_synced_record() {
    let defaults = SiteDefaults::default();
    assert_eq!(defaults.camera, SitePermissionValue::Ask);
    assert_eq!(defaults.microphone, SitePermissionValue::Ask);
    assert_eq!(defaults.location, SitePermissionValue::Ask);
    assert_eq!(defaults.notifications, SitePermissionValue::Ask);
    assert_eq!(defaults.popups, SitePermissionValue::Block);
    assert_eq!(defaults.automatic_downloads, SitePermissionValue::Ask);
    assert_eq!(defaults.auto_picture_in_picture, SitePermissionValue::Ask);
    assert_eq!(defaults.sound, SitePermissionValue::Allow);
    assert!(!Workspace::default().to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));

    let mut ws = Workspace::default();
    let mut changed = SiteDefaults::default();
    changed.notifications = SitePermissionValue::Block;
    let ops = ws.set_site_defaults(changed.clone());
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))]
        if settings.site_defaults.notifications == SitePermissionValue::Block));
    // The other kinds keep the built-in values, and the record reads back on a peer.
    assert_eq!(ws.settings.site_defaults, changed);
    let mut peer = Workspace::default();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    assert!(ws.to_ops().iter().any(|op| matches!(op,
        Op::Put(Record::Settings(Settings { site_defaults: SiteDefaults { notifications: SitePermissionValue::Block, .. }, .. })))));
    // The same record again writes nothing; the New Tab row and the theme stay untouched.
    let before = ws.clone();
    assert!(ws.set_site_defaults(changed).is_empty());
    assert_eq!(ws, before);
    assert!(ws.settings.new_tab_row_shown && ws.settings.theme == Theme::System);
    // A second kind changes the same one record, not a second one. Location accepts Allow as a
    // default (camera and microphone do not; see `invalid`).
    let mut second = ws.settings.site_defaults.clone();
    second.location = SitePermissionValue::Allow;
    let ops = ws.set_site_defaults(second.clone());
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))]
        if settings.site_defaults == second));
    assert_eq!(ws.to_ops().iter().filter(|op| matches!(op, Op::Put(Record::Settings(_)))).count(), 1);
    // Back to the built-in values: one tombstone, not a row restating them.
    let reset = ws.set_site_defaults(SiteDefaults::default());
    assert!(matches!(&reset[..], [Op::Delete(Kind::Settings, id)] if id == "workspace"));
    assert_eq!(ws.settings, Settings::default());
    assert!(!ws.to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));
}

// A value this build does not know, and a value its kind cannot take as a default, are refused
// when the record is parsed: a future device's third state never reads as one of today's, and a
// default Chromium refuses (Allow for the camera or microphone, Ask for pop-ups or sound) never
// reaches the engine. A missing kind takes the built-in value.
#[test]
fn an_unknown_or_unacceptable_site_default_value_is_refused() {
    assert!(Record::parse(Kind::Settings, "workspace", r#"{"site_defaults":{"camera":"Sometimes"}}"#).is_err());
    assert!(Record::parse(Kind::Settings, "workspace", r#"{"site_defaults":{"camera":"Allow"}}"#).is_err());
    assert!(Record::parse(Kind::Settings, "workspace", r#"{"site_defaults":{"microphone":"Allow"}}"#).is_err());
    assert!(Record::parse(Kind::Settings, "workspace", r#"{"site_defaults":{"popups":"Ask"}}"#).is_err());
    assert!(Record::parse(Kind::Settings, "workspace", r#"{"site_defaults":{"sound":"Ask"}}"#).is_err());
    let parsed = Record::parse(Kind::Settings, "workspace", r#"{"site_defaults":{"camera":"Block","location":"Allow","popups":"Allow"}}"#);
    assert!(matches!(parsed, Ok(Record::Settings(Settings { site_defaults: SiteDefaults {
        camera: SitePermissionValue::Block, location: SitePermissionValue::Allow,
        popups: SitePermissionValue::Allow, microphone: SitePermissionValue::Ask,
        sound: SitePermissionValue::Allow, .. }, .. }))));
    // The record's own values pass.
    assert!(SiteDefaults::default().invalid().is_none());
}

// U27i D8/D9: the Little Window's Open-in destination and close-after are the same synced
// record as the switches above; the frame, "Remember its size and place" and the global
// shortcut stay on the device.
#[test]
fn the_little_window_pair_is_synced_and_starts_at_most_recent_and_close() {
    assert_eq!(Workspace::default().settings.little_window_open_in, LittleWindowOpenIn::MostRecent);
    assert!(Workspace::default().settings.little_window_close_after);
    let mut ws = Workspace::default();
    let ops = ws.set_little_window_open_in(LittleWindowOpenIn::Space("work".into()));
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))]
        if settings.little_window_open_in == LittleWindowOpenIn::Space("work".into())));
    let mut peer = Workspace::default();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    // The same value again writes nothing; the other Little Window switch stays untouched.
    let before = ws.clone();
    assert!(ws.set_little_window_open_in(LittleWindowOpenIn::Space("work".into())).is_empty());
    assert_eq!(ws, before);
    assert!(ws.settings.little_window_close_after);
    let ops = ws.set_little_window_close_after(false);
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))]
        if !settings.little_window_close_after
            && settings.little_window_open_in == LittleWindowOpenIn::Space("work".into())));
    // Back to both built-in values: one tombstone, not a row restating the defaults.
    let reset = ws.set_little_window_open_in(LittleWindowOpenIn::MostRecent);
    assert!(matches!(&reset[..], [Op::Put(Record::Settings(_))]));
    let reset = ws.set_little_window_close_after(true);
    assert!(matches!(&reset[..], [Op::Delete(Kind::Settings, id)] if id == "workspace"));
    assert_eq!(ws.settings, Settings::default());
}

#[test]
fn the_little_window_device_record_starts_at_remember_and_command_option_n_and_stays_off_the_synced_kinds() {
    let ws = Workspace::default();
    assert!(ws.little_window_device.remember_frame);
    assert_eq!(ws.little_window_device.hot_key, Some(LittleWindowHotKey::default_shortcut()));
    assert!(!ws.to_ops().iter().any(|op| matches!(op, Op::Put(Record::LittleWindowDevice(_)))));
    let mut ws = Workspace::default();
    let ops = ws.set_little_window_remember_frame(false);
    assert!(matches!(&ops[..], [Op::Put(Record::LittleWindowDevice(device))]
        if !device.remember_frame && device.hot_key == Some(LittleWindowHotKey::default_shortcut())));
    let mut peer = Workspace::default();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    // The user's own "no global shortcut" is a stored None, not the absence of a record.
    let ops = ws.set_little_window_hot_key(None);
    assert!(matches!(&ops[..], [Op::Put(Record::LittleWindowDevice(device))]
        if device.hot_key.is_none() && !device.remember_frame));
    // Back to the built-in state: a tombstone, which reads as the defaults again.
    ws.set_little_window_remember_frame(true);
    let reset = ws.set_little_window_hot_key(Some(LittleWindowHotKey::default_shortcut()));
    assert!(matches!(&reset[..], [Op::Delete(Kind::LittleWindowDevice, id)] if id == "workspace"));
    assert_eq!(ws.little_window_device, LittleWindowDevice::default());
    let mut peer = peer;
    for op in &reset { peer.apply(op); }
    assert_eq!(peer, ws);
}

// The device record has no serde defaults (it is new in this unit and always written whole), and
// an unknown destination value is refused like the direction.
#[test]
fn the_device_record_has_no_serde_defaults_and_a_future_destination_is_refused() {
    // L5: the device record is new in this unit and always written whole. A partial body — which
    // no producer writes — must not gain the built-in shortcut: without serde defaults a missing
    // hot key reads as None (the user's "off"), and a missing non-optional field is refused.
    let parsed = Record::parse(Kind::LittleWindowDevice, "workspace", r#"{"remember_frame":false}"#);
    assert!(matches!(parsed, Ok(Record::LittleWindowDevice(LittleWindowDevice { remember_frame: false, hot_key: None }))));
    assert!(Record::parse(Kind::LittleWindowDevice, "workspace", r#"{"hot_key":null}"#).is_err());
    let parsed = Record::parse(Kind::Settings, "workspace", r#"{"little_window_open_in":"Elsewhere"}"#);
    assert!(parsed.is_err());
    let parsed = Record::parse(Kind::Settings, "workspace", r#"{"little_window_open_in":{"Space":"work"},"little_window_close_after":false}"#);
    assert!(matches!(parsed, Ok(Record::Settings(Settings {
        little_window_open_in: LittleWindowOpenIn::Space(ref id), little_window_close_after: false, .. })) if id == "work"));
}

// U27p P2/P3: the Privacy pane's cookie choice, GPC signal and history retention are one synced
// record with the board's built-in values (Block, on, One year), and a change writes that record
// while a reset is a tombstone.
#[test]
fn the_privacy_record_starts_at_the_boards_values_and_writes_one_synced_record() {
    use ararat_core::model::{HistoryRetention, PrivacySettings, ThirdPartyCookies};
    assert_eq!(PrivacySettings::default(), PrivacySettings {
        third_party_cookies: ThirdPartyCookies::Block,
        global_privacy_control: true,
        history_retention: HistoryRetention::Year,
    });
    assert!(!Workspace::default().to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));

    let mut ws = Workspace::default();
    let changed = PrivacySettings { third_party_cookies: ThirdPartyCookies::Allow,
        global_privacy_control: false, history_retention: HistoryRetention::Week };
    let ops = ws.set_privacy(changed);
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))]
        if settings.privacy == changed));
    assert_eq!(ws.settings.privacy, changed);
    // The other fields of the shared record keep their values, and a peer reads the change.
    assert!(ws.settings.new_tab_row_shown && ws.settings.theme == Theme::System);
    let mut peer = Workspace::default();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    // The same record again writes nothing.
    let before = ws.clone();
    assert!(ws.set_privacy(changed).is_empty());
    assert_eq!(ws, before);
    // Back to the built-in values: one tombstone, not a row restating them.
    let reset = ws.set_privacy(PrivacySettings::default());
    assert!(matches!(&reset[..], [Op::Delete(Kind::Settings, id)] if id == "workspace"));
    assert_eq!(ws.settings, Settings::default());
}

// A privacy value this build does not know is refused when the record is parsed; a missing field
// takes the built-in value, so a record written before the pane existed still reads.
#[test]
fn an_unknown_privacy_value_is_refused_and_missing_fields_take_the_built_in() {
    use ararat_core::model::{HistoryRetention, PrivacySettings, ThirdPartyCookies};
    assert!(Record::parse(Kind::Settings, "workspace",
        r#"{"privacy":{"third_party_cookies":"Sometimes"}}"#).is_err());
    assert!(Record::parse(Kind::Settings, "workspace",
        r#"{"privacy":{"history_retention":"TwoWeeks"}}"#).is_err());
    let parsed = Record::parse(Kind::Settings, "workspace",
        r#"{"privacy":{"history_retention":"Forever"}}"#);
    assert!(matches!(parsed, Ok(Record::Settings(Settings { privacy: PrivacySettings {
        history_retention: HistoryRetention::Forever, third_party_cookies: ThirdPartyCookies::Block,
        global_privacy_control: true }, .. }))));
    // A record with no privacy field at all keeps the built-in record.
    let parsed = Record::parse(Kind::Settings, "workspace", r#"{"theme":"Dark"}"#);
    assert!(matches!(parsed, Ok(Record::Settings(Settings { privacy: PrivacySettings {
        history_retention: HistoryRetention::Year, .. }, .. }))));
}

// P5b: When Ararat opens is one synced record, Restore by default (the behaviour before the
// setting), and a reset is a tombstone. A missing field takes the built-in value, so a record
// written before the pane existed still reads.
#[test]
fn the_startup_choice_starts_at_restore_and_writes_one_synced_record() {
    use ararat_core::model::StartupBehavior;
    assert_eq!(Workspace::default().settings.startup, StartupBehavior::RestoreWindows);
    assert!(!Workspace::default().to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));

    let mut ws = Workspace::default();
    let ops = ws.set_startup(StartupBehavior::NewWindow);
    assert!(matches!(&ops[..], [Op::Put(Record::Settings(settings))]
        if settings.startup == StartupBehavior::NewWindow));
    assert_eq!(ws.settings.startup, StartupBehavior::NewWindow);
    let mut peer = Workspace::default();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    // The other fields of the shared record keep their values.
    assert!(ws.settings.new_tab_row_shown && ws.settings.theme == Theme::System);
    // The same value again writes nothing; Restore again is a tombstone.
    let before = ws.clone();
    assert!(ws.set_startup(StartupBehavior::NewWindow).is_empty());
    assert_eq!(ws, before);
    let reset = ws.set_startup(StartupBehavior::RestoreWindows);
    assert!(matches!(&reset[..], [Op::Delete(Kind::Settings, id)] if id == "workspace"));
    assert_eq!(ws.settings, Settings::default());
    assert!(Record::parse(Kind::Settings, "workspace", r#"{"startup":"Later"}"#).is_err());
    let parsed = Record::parse(Kind::Settings, "workspace", r#"{"startup":"NewWindow"}"#);
    assert!(matches!(parsed, Ok(Record::Settings(Settings { startup: StartupBehavior::NewWindow, .. }))));
    let parsed = Record::parse(Kind::Settings, "workspace", r#"{"theme":"Dark"}"#);
    assert!(matches!(parsed, Ok(Record::Settings(Settings { startup: StartupBehavior::RestoreWindows, .. }))));
}

// P5b (review 1 F3): the downloads pair is a device record, not part of the synced Settings, so
// the folder of one Mac never enters the sync journal and a changed pair writes no settings row.
// Chromium's defaults until changed (no folder, no prompt), and a reset is a tombstone.
#[test]
fn the_download_device_starts_at_chromiums_defaults_and_stays_out_of_the_synced_settings() {
    use ararat_core::model::DownloadDevice;
    assert_eq!(Workspace::default().download_device, DownloadDevice::default());
    assert_eq!(DownloadDevice::default(), DownloadDevice { directory: String::new(), ask_where_to_save: false });
    assert!(!Workspace::default().to_ops().iter().any(|op| matches!(op, Op::Put(Record::DownloadDevice(_)) | Op::Put(Record::Settings(_)))));

    let mut ws = Workspace::default();
    let changed = DownloadDevice { directory: "/Users/someone/Desktop".into(), ask_where_to_save: true };
    let ops = ws.set_download_device(changed.clone());
    assert!(matches!(&ops[..], [Op::Put(Record::DownloadDevice(device))] if *device == changed));
    assert_eq!(ws.download_device, changed);
    // Not the synced record: nothing about the downloads pair rides in Settings, so to_ops has no
    // settings row and the pair keeps its own kind.
    assert_eq!(ws.settings, Settings::default());
    assert!(!ws.to_ops().iter().any(|op| matches!(op, Op::Put(Record::Settings(_)))));
    let mut peer = Workspace::default();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    // The same record again writes nothing; the folder alone keeps the switch's value.
    let before = ws.clone();
    assert!(ws.set_download_device(changed.clone()).is_empty());
    assert_eq!(ws, before);
    let folder_only = DownloadDevice { directory: String::new(), ask_where_to_save: true };
    let ops = ws.set_download_device(folder_only.clone());
    assert!(matches!(&ops[..], [Op::Put(Record::DownloadDevice(device))] if *device == folder_only));
    // Back to Chromium's defaults: one tombstone of its own kind, not a settings row.
    let reset = ws.set_download_device(DownloadDevice::default());
    assert!(matches!(&reset[..], [Op::Delete(Kind::DownloadDevice, id)] if id == "workspace"));
    assert_eq!(ws.download_device, DownloadDevice::default());
    assert!(!ws.to_ops().iter().any(|op| matches!(op, Op::Put(Record::DownloadDevice(_)))));
    // A relative folder is refused; the record is written whole, like the Little Window's device
    // record, so a partial body is refused rather than gaining a built-in value.
    assert!(DownloadDevice { directory: "Desktop".into(), ask_where_to_save: false }.invalid().is_some());
    assert!(DownloadDevice { directory: "/Users/someone/Desktop".into(), ask_where_to_save: false }.invalid().is_none());
    let parsed = Record::parse(Kind::DownloadDevice, "workspace", r#"{"ask_where_to_save":true}"#);
    assert!(parsed.is_err());
    let parsed = Record::parse(Kind::DownloadDevice, "workspace",
        r#"{"directory":"/Users/someone/Desktop","ask_where_to_save":true}"#);
    assert!(matches!(parsed, Ok(Record::DownloadDevice(DownloadDevice { ref directory, ask_where_to_save: true }))
        if directory == "/Users/someone/Desktop"));
}
