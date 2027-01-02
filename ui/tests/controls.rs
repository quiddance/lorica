use eidos::{Bytes, Commands, Ui, eidos_ui_event, eidos_ui_snapshot, eidos_ui_updates};
use lorica_ui::{Action, Site, Snapshot};

struct App(*mut Ui);
impl App {
    fn new(factory: fn() -> Ui) -> Self {
        let app = eidos::create_app(factory);
        assert!(!app.is_null());
        Self(app)
    }
}
// The test is the sole owner and uses the app only on the creating thread.
impl std::ops::Deref for App {
    type Target = Ui;
    fn deref(&self) -> &Ui {
        unsafe { &*self.0 }
    }
}
impl std::ops::DerefMut for App {
    fn deref_mut(&mut self) -> &mut Ui {
        unsafe { &mut *self.0 }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        unsafe { eidos::eidos_ui_destroy(self.0) }
    }
}
fn snapshot() -> Snapshot {
    Snapshot {
        ads: true,
        trackers: true,
        hiding: None,
        lists: None,
        packs: None,
        exception_count: 2,
        site: None,
        permissions: None,
        advanced: None,
        error: None,
    }
}
fn bytes(value: &[u8]) -> Bytes {
    Bytes {
        data: value.as_ptr(),
        len: value.len(),
    }
}
fn update(ui: &mut Ui, state: &Snapshot) -> i32 {
    let payload = serde_json::to_vec(state).unwrap();
    // The UI is borrowed on this thread and the buffer lives through the call.
    unsafe { eidos_ui_snapshot(ui, bytes(&payload)) }
}
fn event(ui: &mut Ui, label: &str, checked: Option<bool>) -> i32 {
    let nodes = ui.inspect();
    let id = nodes
        .iter()
        .find(|n| n.label == label || n.label.starts_with(&format!("{label}, ")))
        .or_else(|| nodes.iter().find(|n| n.text == label))
        .unwrap_or_else(|| panic!("Missing {label} in {nodes:?}"))
        .id;
    unsafe {
        eidos_ui_event(
            ui,
            id,
            if checked.is_some() { 2 } else { 0 },
            bytes(&[]),
            checked.unwrap_or_default() as u8,
        )
    }
}
fn intents(ui: &mut Ui) -> Vec<Action> {
    let mut out = Commands::default();
    // Copy the batch before the next UI call invalidates it.
    unsafe {
        assert_eq!(eidos_ui_updates(ui, &mut out), 1);
        if out.len == 0 {
            return vec![];
        }
        std::slice::from_raw_parts(out.data, out.len)
            .iter()
            .filter(|c| c.op == 30)
            .map(|c| {
                serde_json::from_slice(std::slice::from_raw_parts(c.text.data, c.text.len)).unwrap()
            })
            .collect()
    }
}
fn contains(ui: &Ui, text: &str) -> bool {
    ui.inspect().iter().any(|n| n.text.contains(text))
}
#[test]
fn privacy_reconciles_host_values_and_keeps_details_mounted() {
    let mut ui = App::new(lorica_ui::privacy);
    let mut state = snapshot();
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "Standard"));
    assert!(!contains(&ui, "Block ads"));
    assert_eq!(event(&mut ui, "Protection level", None), 1);
    assert!(!contains(&ui, "Hide matching elements"));
    assert!(intents(&mut ui).is_empty());
    assert_eq!(event(&mut ui, "Block ads", Some(false)), 1);
    assert_eq!(intents(&mut ui), [Action::Ads(false)]);
    state.error = Some("Save failed".into());
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "Save failed"));
    state.ads = false;
    state.error = None;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(intents(&mut ui).is_empty());
    assert_eq!(event(&mut ui, "Back", None), 1);
    assert!(contains(&ui, "Custom"));
    assert_eq!(event(&mut ui, "Site exceptions", None), 1);
    assert_eq!(intents(&mut ui), [Action::Exceptions]);
    assert_eq!(event(&mut ui, "Filter lists", None), 1);
    assert_eq!(event(&mut ui, "Update now", None), 0);
}
#[test]
fn page_does_not_sum_categories_or_retarget_queued_actions() {
    let mut ui = App::new(lorica_ui::page);
    let mut state = snapshot();
    assert_eq!(update(&mut ui, &state), 0);
    state.site = Some(Site {
        host: "news.example".into(),
        allow_ads: false,
        allow_trackers: false,
        blocked_ads: 2,
        blocked_trackers: 4,
        blocked_requests: Some(5),
        can_repair: false,
        repair: None,
        hidden_elements: Some(12),
        destinations: vec![lorica_ui::Destination {
            host: "ad.example".into(),
            ads: 2,
            trackers: 1,
            requests: 2,
        }],
    });
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "5  ›"));
    assert!(
        ui.inspect()
            .iter()
            .any(|n| n.label == "Blocked requests, 5")
    );
    assert!(!contains(&ui, "Allow ads"));
    assert!(!contains(&ui, "Site not working?"));
    assert_eq!(event(&mut ui, "Site controls", None), 1);
    assert!(
        ui.inspect()
            .iter()
            .any(|n| n.label == "Site controls, Default, expanded")
    );
    assert_eq!(event(&mut ui, "Allow ads", Some(true)), 1);
    assert_eq!(intents(&mut ui), [Action::AllowAds(true)]);
    assert_eq!(event(&mut ui, "Blocked requests", None), 1);
    assert_eq!(intents(&mut ui), [Action::Inspect(true)]);
    assert!(contains(&ui, "1 request matched both"));
    assert!(contains(&ui, "12"));
    assert!(contains(&ui, "ad.example"));
    assert!(contains(&ui, "Ads and trackers"));
    assert!(ui.inspect().iter().any(|n| n.text == "2"));
    assert!(contains(&ui, "Other destinations"));
    assert!(ui.inspect().iter().any(|n| n.text == "3"));
    let mut bad = state.clone();
    bad.site.as_mut().unwrap().destinations[0].host = "ad.example/t?key".into();
    assert_eq!(update(&mut ui, &bad), 0);
    let mut bad = state.clone();
    let page = bad.site.as_mut().unwrap();
    page.destinations[0].requests = 3;
    assert_eq!(update(&mut ui, &bad), 0);
    let page = bad.site.as_mut().unwrap();
    page.destinations[0].requests = 1;
    page.destinations[0].ads = 0;
    page.destinations.push(page.destinations[0].clone());
    assert_eq!(update(&mut ui, &bad), 0);
    assert!(contains(&ui, "Other destinations"));
    assert!(ui.inspect().iter().any(|n| n.text == "3"));
    assert_eq!(event(&mut ui, "Back", None), 1);
    assert_eq!(intents(&mut ui), [Action::Inspect(false)]);
    assert!(contains(&ui, "Allow ads"));
    let page = state.site.as_mut().unwrap();
    page.can_repair = true;
    assert_eq!(update(&mut ui, &state), 1);
    assert_eq!(event(&mut ui, "Site not working?", None), 1);
    assert_eq!(intents(&mut ui), [Action::Repair]);
    state.site.as_mut().unwrap().repair = Some(lorica_ui::Repair {
        can_reload: false,
        original_host: None,
        can_reveal: true,
        revealed: false,
        ads_paused: false,
    });
    assert_eq!(update(&mut ui, &state), 1);
    let reject_invalid = |ui: &mut App| {
        for host in ["", "https://example.org/?a=b", "host\0more"] {
            let mut bad = state.clone();
            bad.site
                .as_mut()
                .unwrap()
                .repair
                .as_mut()
                .unwrap()
                .original_host = Some(host.into());
            assert_eq!(update(ui, &bad), 0);
        }
    };
    reject_invalid(&mut ui);
    assert_eq!(event(&mut ui, "Site not working?", None), 1);
    reject_invalid(&mut ui);
    assert!(intents(&mut ui).is_empty());
    assert_eq!(event(&mut ui, "Allow ads for one reload", None), 0);
    assert_eq!(event(&mut ui, "Show hidden elements", Some(true)), 1);
    assert_eq!(intents(&mut ui), [Action::Reveal(true)]);
    let repair = state.site.as_mut().unwrap().repair.as_mut().unwrap();
    repair.revealed = true;
    assert!(!contains(&ui, "Open original link"));
    repair.can_reload = true;
    repair.original_host = Some("news.example".into());
    assert_eq!(update(&mut ui, &state), 1);
    assert_eq!(event(&mut ui, "Open original link", None), 1);
    assert_eq!(intents(&mut ui), [Action::OpenOriginal]);
    assert_eq!(event(&mut ui, "Show hidden elements", Some(false)), 1);
    assert_eq!(event(&mut ui, "Allow ads for one reload", None), 1);
    assert_eq!(
        intents(&mut ui),
        [Action::Reveal(false), Action::ReloadOnce]
    );
    assert_eq!(event(&mut ui, "Back", None), 1);
    assert!(intents(&mut ui).is_empty());
    assert_eq!(event(&mut ui, "Site not working?", None), 1);
    assert_eq!(event(&mut ui, "Change site settings", None), 1);
    assert!(contains(&ui, "Allow trackers"));
    assert!(contains(&ui, "Applies across profiles"));
    assert!(contains(&ui, "Repair active"));
    let repair = state.site.as_mut().unwrap().repair.as_mut().unwrap();
    repair.revealed = false;
    repair.ads_paused = true;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "Applies across profiles"));
    assert!(contains(&ui, "Repair active"));
    assert!(intents(&mut ui).is_empty());
    assert_eq!(event(&mut ui, "Site not working?", None), 1);
    state.site.as_mut().unwrap().can_repair = false;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(!contains(&ui, "Allow ads for one reload"));
    assert!(contains(&ui, "Blocked requests"));
    assert!(intents(&mut ui).is_empty());
    state.site.as_mut().unwrap().blocked_requests = Some(7);
    assert_eq!(update(&mut ui, &state), 0);
    state.site.as_mut().unwrap().blocked_requests = None;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "Details"));
    assert!(
        ui.inspect()
            .iter()
            .any(|n| n.label == "Blocked requests, Details")
    );
    state.site.as_mut().unwrap().host = "other.example".into();
    assert_eq!(update(&mut ui, &state), 0);
}

#[test]
fn reject_invalid_text_before_mount_and_before_replacing_state() {
    let mut ui = App::new(lorica_ui::privacy);
    let mut state = snapshot();
    state.lists = Some(lorica_ui::Lists {
        summary: "2 active".into(),
        details: "Packaged lists".into(),
        can_update: true,
    });
    let mut bad = state.clone();
    bad.lists.as_mut().unwrap().details = "not\0visible".into();
    assert_eq!(update(&mut ui, &bad), 0);
    assert_eq!(update(&mut ui, &state), 1);
    assert_eq!(update(&mut ui, &bad), 0);
    bad = state.clone();
    bad.lists.as_mut().unwrap().summary.push('\0');
    assert_eq!(update(&mut ui, &bad), 0);
    bad = state.clone();
    bad.error = Some("error\0".into());
    assert_eq!(update(&mut ui, &bad), 0);
    assert!(contains(&ui, "2 active"));
    assert_eq!(event(&mut ui, "Filter lists", None), 1);
    assert!(!contains(&ui, "Packaged lists"));
    assert_eq!(event(&mut ui, "List details", None), 1);
    assert!(contains(&ui, "Packaged lists"));
    assert_eq!(event(&mut ui, "Update now", None), 1);
    assert_eq!(intents(&mut ui), [Action::Update]);
    state.lists.as_mut().unwrap().details = "Revision 42".into();
    state.lists.as_mut().unwrap().can_update = false;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "Revision 42"));
    assert_eq!(event(&mut ui, "List details", None), 1);
    assert!(!contains(&ui, "Revision 42"));
    assert!(intents(&mut ui).is_empty());
    assert_eq!(update(&mut ui, &state), 1);
    assert_eq!(event(&mut ui, "Update now", None), 0);
}

#[test]
fn packs_are_optional_and_share_one_confirmed_cookie_setting() {
    let mut ui = App::new(lorica_ui::privacy);
    let mut s = snapshot();
    assert_eq!(update(&mut ui, &s), 1);
    event(&mut ui, "Filter lists", None);
    assert!(!contains(&ui, "EasyList Italy"));
    s.packs = Some(lorica_ui::Packs {
        suggested: Some(lorica_ui::Region::Germany),
        ..Default::default()
    });
    assert_eq!(update(&mut ui, &s), 1);
    assert!(!contains(&ui, "EasyList Italy"));
    event(&mut ui, "Regional lists", None);
    assert!(!contains(&ui, "EasyList China"));
    assert!(contains(&ui, "Suggested for your language"));
    assert!(intents(&mut ui).is_empty());
    event(&mut ui, "EasyList Germany", Some(true));
    event(&mut ui, "EasyList Italy", Some(true));
    event(&mut ui, "Block cookie banners", Some(true));
    assert_eq!(
        intents(&mut ui),
        [
            Action::Germany(true),
            Action::Italy(true),
            Action::Cookie(true)
        ]
    );
    s.packs.as_mut().unwrap().cookie = true;
    s.ads = false;
    s.trackers = false;
    update(&mut ui, &s);
    assert!(contains(&ui, "paused"));
    event(&mut ui, "Back", None);
    assert!(contains(&ui, "Custom"));
    event(&mut ui, "Protection level", None);
    assert!(contains(&ui, "without accepting"));
    event(&mut ui, "Block cookie banners", Some(false));
    assert_eq!(intents(&mut ui), [Action::Cookie(false)]);
    s.packs = None;
    update(&mut ui, &s);
    assert!(!contains(&ui, "Block cookie banners"));
}

#[test]
fn cookie_only_sites_can_be_exempted() {
    let mut ui = App::new(lorica_ui::page);
    let mut state = snapshot();
    state.ads = false;
    state.trackers = false;
    state.packs = Some(lorica_ui::Packs {
        cookie: true,
        ..Default::default()
    });
    state.site = Some(Site {
        host: "news.example".into(),
        allow_ads: false,
        allow_trackers: false,
        blocked_ads: 2,
        blocked_trackers: 4,
        blocked_requests: Some(5),
        can_repair: false,
        repair: None,
        hidden_elements: Some(12),
        destinations: vec![lorica_ui::Destination {
            host: "ad.example".into(),
            ads: 2,
            trackers: 1,
            requests: 2,
        }],
    });
    assert_eq!(update(&mut ui, &state), 1);
    event(&mut ui, "Site protection", Some(false));
    event(&mut ui, "Site controls", None);
    assert!(contains(&ui, "also allows cookie banners"));
    event(&mut ui, "Allow ads", Some(true));
    assert_eq!(
        intents(&mut ui),
        [Action::Protect(false), Action::AllowAds(true)]
    );
    state.packs = None;
    update(&mut ui, &state);
    assert_eq!(event(&mut ui, "Site protection", Some(false)), 0);
}

#[test]
fn expanded_catalog_preserves_selection_and_skips_unavailable_sources() {
    let mut app = App::new(lorica_ui::privacy);
    let mut state = snapshot();
    state.packs = Some(lorica_ui::Packs {
        china: Some(false),
        dutch: Some(true),
        spanish: Some(false),
        portuguese: Some(false),
        ..Default::default()
    });
    update(&mut app, &state);
    event(&mut app, "Filter lists", None);
    assert!(!contains(&app, "EasyList Dutch") && contains(&app, "1 selected"));
    event(&mut app, "Regional lists", None);
    for name in ["China", "Dutch", "Portuguese", "Spanish"] {
        event(&mut app, &format!("EasyList {name}"), Some(name != "Dutch"));
    }
    assert_eq!(
        intents(&mut app),
        [
            Action::China(true),
            Action::Dutch(false),
            Action::Portuguese(true),
            Action::Spanish(true)
        ]
    );
    state.packs.as_mut().unwrap().china = Some(true);
    update(&mut app, &state);
    assert!(contains(&app, "EasyList China") && contains(&app, "2 selected"));
    event(&mut app, "Regional lists", None);
    assert!(!contains(&app, "EasyList Dutch") && contains(&app, "Block cookie banners"));
    assert!(intents(&mut app).is_empty());
}

#[test]
fn panel_back_leaves_details_before_returning_to_the_host() {
    let mut ui = App::new(|| lorica_ui::page_panel_with_title("Browser protection"));
    let mut state = snapshot();
    state.site = Some(Site {
        host: "shop.example".into(),
        allow_ads: false,
        allow_trackers: false,
        blocked_ads: 0,
        blocked_trackers: 0,
        blocked_requests: Some(0),
        can_repair: false,
        repair: None,
        hidden_elements: None,
        destinations: Vec::new(),
    });
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "shop.example"));
    assert!(contains(&ui, "Browser protection"));
    assert!(
        ui.inspect()
            .iter()
            .any(|n| n.label == "Back, Browser protection, shop.example")
    );
    let mut default_panel = App::new(lorica_ui::page_panel);
    assert_eq!(update(&mut default_panel, &state), 1);
    assert!(contains(&default_panel, "Site protection"));
    state.advanced = Some(Default::default());
    assert_eq!(update(&mut ui, &state), 1);
    assert_eq!(event(&mut ui, "Advanced protection", None), 1);
    assert!(contains(&ui, "All sites"));
    assert!(!contains(&ui, "shop.example"));
    assert_eq!(event(&mut ui, "Back", None), 1);
    assert!(intents(&mut ui).is_empty());
    assert_eq!(event(&mut ui, "Blocked requests", None), 1);
    assert_eq!(intents(&mut ui), [Action::Inspect(true)]);
    assert!(!contains(&ui, "matched both"));
    assert!(contains(&ui, "shop.example"));
    assert_eq!(event(&mut ui, "Back", None), 1);
    assert_eq!(intents(&mut ui), [Action::Inspect(false)]);
    assert!(contains(&ui, "Protect this site"));
    assert!(contains(&ui, "Browser protection"));
    assert_eq!(event(&mut ui, "Back", None), 1);
    assert_eq!(intents(&mut ui), [Action::Back]);
    state.site.as_mut().unwrap().host = "other.example".into();
    assert_eq!(update(&mut ui, &state), 0);
}

#[test]
fn profile_and_site_permissions_are_independent_confirmed_controls() {
    use lorica_ui::Permissions;
    let mut ui = App::new(lorica_ui::privacy);
    let mut state = snapshot();
    assert_eq!(update(&mut ui, &state), 1);
    assert!(!contains(&ui, "Site permissions"));
    state.permissions = Some(Permissions {
        third_party_cookies: Some(false),
        scripts: Some(false),
        upgrade: Some(true),
        ..Default::default()
    });
    assert_eq!(update(&mut ui, &state), 1);
    assert_eq!(event(&mut ui, "Site permissions", None), 1);
    assert!(!contains(&ui, "Forget when closed"));
    assert_eq!(event(&mut ui, "Block third-party cookies", Some(true)), 1);
    assert_eq!(event(&mut ui, "Upgrade to HTTPS", Some(false)), 1);
    assert_eq!(
        intents(&mut ui),
        [Action::ThirdPartyCookies(true), Action::Upgrade(false)]
    );
    let mut ui = App::new(lorica_ui::page_panel);
    state.site = Some(Site {
        host: "news.shop.example".into(),
        allow_ads: false,
        allow_trackers: false,
        blocked_ads: 0,
        blocked_trackers: 0,
        blocked_requests: Some(0),
        can_repair: false,
        repair: None,
        hidden_elements: None,
        destinations: Vec::new(),
    });

    assert_eq!(update(&mut ui, &state), 0);
    // The host may supply permissions after its first snapshot.
    state.permissions = None;
    assert_eq!(update(&mut ui, &state), 1);
    assert_eq!(event(&mut ui, "Site controls", None), 1);
    assert!(contains(&ui, "Allow ads"));
    state.permissions = Some(Permissions {
        site_cookies: Some(false),
        scripts: Some(false),
        custom: true,
        domain: Some("shop.example".into()),
        forget: Some(false),
        ..Default::default()
    });
    assert_eq!(update(&mut ui, &state), 1);
    assert!(!contains(&ui, "Allow ads"));
    assert!(!contains(&ui, "Block site cookies"));
    assert_eq!(event(&mut ui, "Site controls", None), 1);
    assert!(!contains(&ui, "Upgrade to HTTPS"));
    assert!(!contains(&ui, "Protect this site"));
    assert!(contains(&ui, "Across profiles"));
    assert_eq!(event(&mut ui, "Block site cookies", Some(true)), 1);
    assert_eq!(event(&mut ui, "Block JavaScript", Some(true)), 1);
    assert_eq!(event(&mut ui, "Forget when closed", Some(true)), 1);
    assert_eq!(event(&mut ui, "Reset permissions", None), 1);
    assert_eq!(
        intents(&mut ui),
        [
            Action::SiteCookies(true),
            Action::Scripts(true),
            Action::Forget(true),
            Action::Inherit
        ]
    );
    state.permissions.as_mut().unwrap().failed = true;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "shop.example and its subdomains"));
    assert!(contains(&ui, "signed out"));
    assert!(contains(&ui, "couldn’t be cleared"));
    for unrelated in ["other.example", "hop.example", ".shop.example"] {
        state.permissions.as_mut().unwrap().domain = Some(unrelated.into());
        assert_eq!(update(&mut ui, &state), 0);
    }
    assert_eq!(event(&mut ui, "Back", None), 1);
    assert!(contains(&ui, "Protect this site"));
    assert!(!contains(&ui, "Forget when closed"));
    assert!(!contains(&ui, "Allow ads"));
    assert!(intents(&mut ui).is_empty());
    state.permissions.as_mut().unwrap().domain = None;
    assert_eq!(update(&mut ui, &state), 0);
}

#[test]
fn settings_share_one_back_action_and_show_help_only_for_available_controls() {
    use lorica_ui::Permissions;
    let mut ui = App::new(lorica_ui::privacy);
    let mut state = snapshot();
    state.permissions = Some(Permissions {
        scripts: Some(false),
        ..Default::default()
    });
    assert_eq!(update(&mut ui, &state), 1);
    for title in ["Protection level", "Filter lists", "Site permissions"] {
        assert_eq!(event(&mut ui, title, None), 1);
        let nodes = ui.inspect();
        let backs: Vec<_> = nodes
            .iter()
            .filter(|n| n.label.starts_with("Back, "))
            .collect();
        assert_eq!(backs.len(), 1);
        assert_eq!(backs[0].label, format!("Back, {title}"));
        assert!(
            nodes
                .iter()
                .any(|n| n.parent == Some(backs[0].id) && n.text == "back")
        );
        if title == "Site permissions" {
            assert!(contains(&ui, "This profile"));
            assert!(contains(&ui, "Some sites need scripts"));
            assert!(!contains(&ui, "Limits tracking"));
            assert!(!contains(&ui, "secure connection"));
            let p = state.permissions.as_mut().unwrap();
            p.scripts = None;
            p.third_party_cookies = Some(true);
            p.upgrade = Some(true);
            assert_eq!(update(&mut ui, &state), 1);
            assert!(!contains(&ui, "Some sites need scripts"));
            assert!(contains(&ui, "Limits tracking"));
            assert!(contains(&ui, "secure connection"));
        }
        assert_eq!(event(&mut ui, "Back", None), 1);
        assert!(contains(&ui, "Site exceptions"));
        assert!(intents(&mut ui).is_empty());
    }
}

#[test]
fn losing_the_last_permission_returns_to_the_overview() {
    use lorica_ui::Permissions;
    let mut ui = App::new(lorica_ui::privacy);
    let mut state = snapshot();
    for empty in [Some(Permissions::default()), None] {
        state.permissions = Some(Permissions {
            upgrade: Some(false),
            ..Default::default()
        });
        assert_eq!(update(&mut ui, &state), 1);
        assert_eq!(event(&mut ui, "Site permissions", None), 1);
        assert!(contains(&ui, "Upgrade to HTTPS"));
        state.permissions = empty;
        assert_eq!(update(&mut ui, &state), 1);
        assert!(contains(&ui, "Protection level"));
        assert!(!contains(&ui, "Site permissions"));
        assert!(!contains(&ui, "Upgrade to HTTPS"));
        assert!(intents(&mut ui).is_empty());
    }
}

#[test]
fn advanced_controls_wait_for_confirmation_and_follow_capabilities() {
    let mut ui = App::new(lorica_ui::privacy);
    let mut state = snapshot();
    assert_eq!(update(&mut ui, &state), 1);
    assert!(!contains(&ui, "Advanced protection"));
    state.advanced = Some(Default::default());
    assert_eq!(update(&mut ui, &state), 1);
    assert_eq!(event(&mut ui, "Advanced protection", None), 1);
    assert_eq!(event(&mut ui, "DNS alias filtering", Some(true)), 1);
    assert_eq!(event(&mut ui, "Fingerprint protection", Some(true)), 1);
    assert_eq!(
        intents(&mut ui),
        [Action::DnsAliases(true), Action::ReduceWebgl(true)]
    );
    assert_eq!(
        contains(&ui, "Limits what sites learn about your device."),
        cfg!(feature = "extended-fingerprint")
    );
    assert!(!contains(&ui, "Restart to turn on"));
    state.advanced.as_mut().unwrap().reduce_webgl = true;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "Restart to turn on"));
    assert_eq!(event(&mut ui, "Back", None), 1);
    assert!(contains(&ui, "Restart pending"));
    assert_eq!(event(&mut ui, "Advanced protection", None), 1);
    state.advanced.as_mut().unwrap().webgl_active = true;
    state.advanced.as_mut().unwrap().reduce_webgl = false;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "Restart to turn off"));
    let advanced = state.advanced.as_mut().unwrap();
    advanced.webgl_forced = true;
    advanced.dns_forced = true;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "Managed. Restart to turn off."));
    event(&mut ui, "DNS alias filtering", Some(true));
    event(&mut ui, "Fingerprint protection", Some(true));
    assert!(intents(&mut ui).is_empty());
    let advanced = state.advanced.as_mut().unwrap();
    advanced.webgl_active = false;
    advanced.reduce_webgl = true;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "Managed. Restart to turn on."));
    state.advanced = None;
    assert_eq!(update(&mut ui, &state), 1);
    assert!(contains(&ui, "Site exceptions"));
    assert!(intents(&mut ui).is_empty());
}

#[test]
fn list_details_distinguish_user_sources_without_exposing_paths() {
    let mut ui = App::new(lorica_ui::privacy);
    let mut s = snapshot();
    s.lists = Some(lorica_ui::Lists {
        summary: "Filter status".into(),
        details: include_str!("../../sdk/tests/user-details.txt")
            .trim_end()
            .into(),
        can_update: false,
    });
    assert_eq!(update(&mut ui, &s), 1);
    assert_eq!(event(&mut ui, "Filter lists", None), 1);
    assert!(!contains(&ui, "lists.example.com"));
    assert_eq!(event(&mut ui, "List details", None), 1);
    for line in [
        "EasyList · Verified",
        "Local rules · Ads · Off",
        "User subscription · lists.example.com",
        "Update failed, cached rules available",
    ] {
        assert!(contains(&ui, line));
    }
    assert!(!contains(&ui, "/personal/"));
    s.lists.as_mut().unwrap().details = "EasyList · Verified".into();
    assert_eq!(update(&mut ui, &s), 1);
    assert!(!contains(&ui, "User subscription"));
    assert!(intents(&mut ui).is_empty());
}
