//! Privacy and document controls. The host owns policy, storage and navigation.
//! Each view consumes JSON snapshots and sends JSON actions through Eidos.

use eidos::{Align, ButtonVariant, Element, HostIntents, Signal, Ui, effect, signal, style};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

/// Supply a fresh surface for each document. Never include browsing URLs.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub ads: bool,
    pub trackers: bool,
    /// None when the host cannot control automatic hiding independently.
    pub hiding: Option<bool>,
    pub exception_count: usize,
    pub lists: Option<Lists>,
    /// Omit when the host cannot load optional lists.
    #[serde(default)]
    pub packs: Option<Packs>,
    pub site: Option<Site>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Region {
    Germany,
    Italy,
    China,
    Dutch,
    Portuguese,
    Spanish,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Deserialize, Serialize)]
pub struct Packs {
    pub germany: bool,
    pub italy: bool,
    pub cookie: bool,
    pub suggested: Option<Region>,
    /// Missing capabilities are omitted by older hosts.
    pub china: Option<bool>,
    pub dutch: Option<bool>,
    pub portuguese: Option<bool>,
    pub spanish: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lists {
    pub summary: String,
    pub details: String,
    pub can_update: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    pub host: String,
    pub allow_ads: bool,
    pub allow_trackers: bool,
    pub blocked_ads: u64,
    pub blocked_trackers: u64,
    /// Absent on engines which only expose overlapping category counts.
    pub blocked_requests: Option<u64>,
    pub can_repair: bool,
    /// Omit on hosts using an external repair view.
    #[serde(default)]
    pub repair: Option<Repair>,
    /// Current automatic matches, independent of blocked network requests.
    #[serde(default)]
    pub hidden_elements: Option<u64>,
    #[serde(default)]
    pub destinations: Vec<Destination>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repair {
    pub can_reveal: bool,
    pub can_reload: bool,
    #[serde(default)]
    pub original_host: Option<String>,
    pub revealed: bool,
    pub ads_paused: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Destination {
    pub host: String,
    pub ads: u64,
    pub trackers: u64,
    pub requests: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", content = "value", rename_all = "camelCase")]
pub enum Action {
    Ads(bool),
    Trackers(bool),
    Hiding(bool),
    Germany(bool),
    Italy(bool),
    China(bool),
    Dutch(bool),
    Portuguese(bool),
    Spanish(bool),

    Cookie(bool),
    Standard,
    Update,
    Exceptions,
    Protect(bool),
    AllowAds(bool),
    AllowTrackers(bool),
    Reset,
    Reload,
    Repair,
    Inspect(bool),
    Reveal(bool),
    ReloadOnce,
    OpenOriginal,
    Privacy,
}

type Model = Signal<Rc<Snapshot>>;

fn send(sink: &HostIntents, action: Action) {
    if let Ok(data) = serde_json::to_vec(&action) {
        sink.send(data);
    }
}

fn note(ui: &mut Ui, read: impl Fn() -> String + 'static) {
    ui.text(read)
        .style(|| style! {font_size:12,opacity:0.74,shrink:1,min_width:0});
}

fn action(ui: &mut Ui, title: &str, intent: Action) -> Element {
    let sink = ui.host_intents();
    ui.button(title, move || send(&sink, intent))
}

// Display the last confirmed value until the host sends a new snapshot.
// A rejected save needs no compensating action and cannot echo an intent.
fn switch(
    ui: &mut Ui,
    title: &'static str,
    model: &Model,
    read: impl Fn(&Snapshot) -> bool + Copy + 'static,
    enabled: impl Fn(&Snapshot) -> bool + Copy + 'static,
    intent: impl Fn(bool) -> Action + Copy + 'static,
) {
    let confirmed = model.clone();
    let active = model.clone();
    ui.row(style! {align:Align::Center,gap:8}, |ui| {
        ui.text(move || title.into())
            .style(|| style! {font_size:13,grow:1,shrink:1,min_width:0});
        let shown = signal(read(&confirmed.get()));
        let sync = shown.clone();
        let source = model.clone();
        let binding = effect(move || sync.set(read(&source.get())));
        let sink = ui.host_intents();
        ui.switch_with_action(title, shown.clone(), move |value| {
            let _keep_binding = &binding;
            let snapshot = confirmed.get();
            shown.set(read(&snapshot));
            if enabled(&snapshot) && value != read(&snapshot) {
                send(&sink, intent(value));
            }
        })
        .style(move || style! {width:40,height:24,shrink:0,enabled:enabled(&active.get())});
    });
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Overview,
    Level,
    Lists,
    Requests,
    Controls,
    Repair,
}

#[derive(Clone)]
struct Navigation {
    view: Signal<View>,
    returning: Signal<View>,
}
fn link(
    ui: &mut Ui,
    title: &'static str,
    press: impl FnMut() + 'static,
    summary: impl Fn() -> String + 'static,
) -> Element {
    let spoken = Rc::new(summary);
    let visible = spoken.clone();
    let button = ui.button_content(title, press, |ui| {
        ui.text(move || title.into())
            .style(|| style! {font_size:13,grow:1,shrink:1,min_width:0});
        ui.text(move || visible())
            .style(|| style! {font_size:12,opacity:0.74,shrink:1,min_width:0});
    });
    button.button_accessible_label(move || {
        let summary = spoken();
        let suffix = summary.trim_end_matches(['›', '⌄', '⌃']).trim_end();
        if suffix.is_empty() {
            title.into()
        } else {
            let state = if summary.ends_with('⌄') {
                ", collapsed"
            } else if summary.ends_with('⌃') {
                ", expanded"
            } else {
                ""
            };
            format!("{title}, {suffix}{state}")
        }
    });
    button.style(
        || style! {button_variant:ButtonVariant::Plain,align:Align::Center,gap:8,min_height:32},
    );
    button
}

impl Navigation {
    fn row(
        &self,
        ui: &mut Ui,
        target: View,
        title: &'static str,
        summary: impl Fn() -> String + 'static,
    ) {
        let view = self.view.clone();
        let sink = ui.host_intents();
        let link = link(
            ui,
            title,
            move || {
                view.set(target);
                if target == View::Requests {
                    send(&sink, Action::Inspect(true));
                }
            },
            summary,
        );
        if self.returning.get() == target {
            link.request_focus();
        }
    }

    fn detail(
        &self,
        ui: &mut Ui,
        target: View,
        title: &'static str,
        content: impl Fn(&mut Ui) + 'static,
    ) {
        let nav = self.clone();
        let view = self.view.clone();
        ui.show_when(
            move || view.get() == target,
            move |ui| {
                ui.column(style! {gap:10}, |ui| {
                    ui.row(style! {align:Align::Center,gap:8}, |ui| {
                        let back = nav.clone();
                        let sink = ui.host_intents();
                        let leave = move || {
                            if target == View::Requests {
                                send(&sink, Action::Inspect(false));
                            }
                            back.returning.set(target);
                            back.view.set(View::Overview);
                        };
                        if matches!(target, View::Level | View::Lists) {
                            let button = ui.button_content("Back", leave, |ui| {
                                ui.text(|| "‹".into()).style(|| style! {font_size:20});
                                ui.text(move || title.into()).style(|| style! {font_size:13,font_weight:600,shrink:1});
                            });
                            button.button_accessible_label(move || format!("Back, {title}"));
                            button.style(|| style! {button_variant:ButtonVariant::Plain,align:Align::Center,gap:6,min_height:28,padding_x:2,padding_y:0});
                            button.request_focus();
                        } else {
                            ui.button("Back", leave).request_focus();
                            ui.text(move || title.into())
                                .style(|| style! {font_size:13,font_weight:600,shrink:1});
                        }
                    });
                    content(ui);
                });
            },
        );
    }
}

fn separator(ui: &mut Ui) {
    ui.column(style! {height:1,background:0x88888840}, |_| {});
}

impl Region {
    const ALL: [Self; 6] = [
        Self::China,
        Self::Dutch,
        Self::Germany,
        Self::Italy,
        Self::Portuguese,
        Self::Spanish,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Germany => "EasyList Germany",
            Self::Italy => "EasyList Italy",
            Self::China => "EasyList China",
            Self::Dutch => "EasyList Dutch",
            Self::Portuguese => "EasyList Portuguese",
            Self::Spanish => "EasyList Spanish",
        }
    }

    fn selected(self, state: &Snapshot) -> Option<bool> {
        let p = state.packs?;
        match self {
            Self::Germany => Some(p.germany),
            Self::Italy => Some(p.italy),
            Self::China => p.china,
            Self::Dutch => p.dutch,
            Self::Portuguese => p.portuguese,
            Self::Spanish => p.spanish,
        }
    }

    fn change(self, value: bool) -> Action {
        match self {
            Self::Germany => Action::Germany(value),
            Self::Italy => Action::Italy(value),
            Self::China => Action::China(value),
            Self::Dutch => Action::Dutch(value),
            Self::Portuguese => Action::Portuguese(value),
            Self::Spanish => Action::Spanish(value),
        }
    }
}

fn regional_lists(ui: &mut Ui, model: &Model) {
    let expanded = signal(false);
    let toggle = expanded.clone();
    let caption = expanded.clone();
    let status = model.clone();
    link(
        ui,
        "Regional lists",
        move || toggle.set(!toggle.get()),
        move || {
            let s = status.get();
            let count = Region::ALL
                .iter()
                .filter(|r| r.selected(&s) == Some(true))
                .count();
            let summary = if !s.ads && count > 0 {
                format!("{count} paused")
            } else {
                format!("{count} selected")
            };
            format!("{summary}  {}", if caption.get() { "⌃" } else { "⌄" })
        },
    );
    let state = model.clone();
    ui.show_when(
        move || expanded.get(),
        move |ui| {
            ui.column(style! {gap:0}, |ui| {
                for region in Region::ALL {
                    let show = state.clone();
                    let row = state.clone();
                    ui.show_when(
                        move || region.selected(&show.get()).is_some(),
                        move |ui| {
                            ui.column(style! {gap:6,padding_y:6}, |ui| {
                                switch(
                                    ui,
                                    region.title(),
                                    &row,
                                    move |s| region.selected(s) == Some(true),
                                    move |s| region.selected(s).is_some(),
                                    move |value| region.change(value),
                                );
                            });
                        },
                    );
                }
                let show = state.clone();
                let hint = state.clone();
                ui.show_when(
                    move || {
                        let s = show.get();
                        !s.ads
                            || s.packs
                                .and_then(|p| p.suggested)
                                .is_some_and(|r| r.selected(&s) == Some(false))
                    },
                    move |ui| {
                        let source = hint.clone();
                        note(ui, move || {
                            let s = source.get();
                            if !s.ads {
                                return "Regional lists are paused while Block ads is off.".into();
                            }
                            s.packs
                                .and_then(|p| p.suggested)
                                .map_or_else(String::new, |r| {
                                    format!("Suggested for your language: {}.", r.title())
                                })
                        });
                    },
                );
            });
        },
    );
}

fn optional_lists(ui: &mut Ui, model: &Model, regions: bool) {
    let cap = model.clone();
    let state = model.clone();
    ui.show_when(
        move || cap.get().packs.is_some(),
        move |ui| {
            // Conditional content has its own layout. Keep row spacing
            // independent of the parent and of optional help text.
            ui.column(style! {gap:9}, |ui| {
                separator(ui);
                if regions {
                    ui.column(style! {gap:0}, |ui| regional_lists(ui, &state));
                    separator(ui);
                }
                ui.column(style! {gap:2}, |ui| {
                    switch(
                        ui,
                        "Block cookie banners",
                        &state,
                        |s| s.packs.is_some_and(|p| p.cookie),
                        |s| s.packs.is_some(),
                        Action::Cookie,
                    );
                    note(ui, || {
                        "Hides notices without accepting or rejecting cookies.".into()
                    });
                });
                if regions {
                    separator(ui);
                }
            });
        },
    );
}

fn list_status(ui: &mut Ui, model: &Model) {
    let expanded = signal(false);
    let toggle = expanded.clone();
    let s = model.clone();
    let open = expanded.clone();
    ui.row(style! {gap:8,align:Align::Center}, |ui| {
        let details = ui.button_content("List details", move || toggle.set(!toggle.get()), |ui| {
            ui.text(move || if open.get() { "⌄".into() } else { "›".into() })
                .style(|| style! {font_size:14,opacity:0.72,min_width:14,shrink:0});
            ui.text(move || s.get().lists.as_ref().map_or_else(|| "Lists unavailable".into(), |l| l.summary.clone()))
                .style(|| style! {font_size:12,opacity:0.76,shrink:1,min_width:0});
        });
        let s = model.clone();
        let read = expanded.clone();
        details.button_accessible_label(move || {
            let value = s.get();
            let status = value.lists.as_ref().map_or("Unavailable", |l| l.summary.as_str());
            format!("List details, {status}, {}", if read.get() { "expanded" } else { "collapsed" })
        });
        let s = model.clone();
        details.style(move || style! {button_variant:ButtonVariant::Plain,align:Align::Center,gap:4,min_height:28,padding_x:2,padding_y:0,shrink:1,min_width:0,enabled:s.get().lists.is_some()});
        ui.column(style! {grow:1}, |_| {});
        let s = model.clone();
        action(ui, "Update now", Action::Update)
            .style(move || style! {shrink:0,enabled:s.get().lists.as_ref().is_some_and(|l|l.can_update)});
    });
    let source = model.clone();
    ui.show_when(
        move || expanded.get(),
        move |ui| {
            let s = source.clone();
            note(ui, move || {
                s.get().lists.as_ref().map_or_else(
                    || "List information unavailable.".into(),
                    |l| l.details.clone(),
                )
            });
        },
    );
}

fn level(s: &Snapshot) -> &'static str {
    if s.banners() {
        return "Custom";
    }
    match (s.ads, s.trackers, s.hiding) {
        (false, false, _) => "Off",
        (true, true, None | Some(true)) => "Standard",
        _ => "Custom",
    }
}

fn privacy_controls(ui: &mut Ui, model: Model, nav: Navigation) {
    let state = model.clone();
    let overview = nav.clone();
    let view = nav.view.clone();
    ui.show_when(
        move || view.get() == View::Overview,
        move |ui| {
            ui.column(style! {gap:6}, |ui| {
                let s = state.clone();
                overview.row(ui, View::Level, "Protection level", move || {
                    format!("{}  ›", level(&s.get()))
                });
                let s = state.clone();
                overview.row(ui, View::Lists, "Filter lists", move || {
                    s.get()
                        .lists
                        .as_ref()
                        .map_or_else(|| "Unavailable".into(), |l| format!("{}  ›", l.summary))
                });
                let s = state.clone();
                let sink = ui.host_intents();
                link(
                    ui,
                    "Site exceptions",
                    move || send(&sink, Action::Exceptions),
                    move || format!("{} saved  ›", s.get().exception_count),
                );
            });
        },
    );
    let state = model.clone();
    nav.detail(ui, View::Level, "Protection level", move |ui| {
        separator(ui);
        switch(ui, "Block ads", &state, |s| s.ads, |_| true, Action::Ads);
        separator(ui);
        switch(
            ui,
            "Block trackers",
            &state,
            |s| s.trackers,
            |_| true,
            Action::Trackers,
        );
        let cap = state.clone();
        let s = state.clone();
        ui.show_when(
            move || cap.get().hiding.is_some(),
            move |ui| {
                ui.column(style! {gap:9}, |ui| {
                    separator(ui);
                    switch(
                        ui,
                        "Hide matching elements",
                        &s,
                        |s| s.hiding.unwrap_or(false),
                        |s| s.ads || s.trackers || s.banners(),
                        Action::Hiding,
                    );
                });
            },
        );
        optional_lists(ui, &state, false);
        separator(ui);
        ui.row(style! {gap:8,align:Align::Center}, |ui| {
            ui.text(|| "Reload after changes. Site exceptions stay saved.".into())
                .style(|| style! {font_size:12,opacity:0.74,grow:1,shrink:1,min_width:0});
            let s = state.clone();
            action(ui, "Use Standard", Action::Standard)
                .style(move || style! {shrink:0,enabled:level(&s.get())!="Standard"});
        });
    });
    nav.detail(ui, View::Lists, "Filter lists", move |ui| {
        optional_lists(ui, &model, true);
        list_status(ui, &model);
    });
}

impl Snapshot {
    fn page(&self) -> &Site {
        self.site.as_ref().expect("validated document surface")
    }
    fn banners(&self) -> bool {
        self.packs.is_some_and(|p| p.cookie)
    }
    fn protecting(&self) -> bool {
        ((self.ads || self.banners()) && !self.page().allow_ads)
            || (self.trackers && !self.page().allow_trackers)
    }
}

fn options(ui: &mut Ui, expanded: Signal<bool>, state: Model) {
    let s = state;
    ui.show_when(
        move || expanded.get(),
        move |ui| {
            ui.column(style! {gap:6}, |ui| {
                switch(
                    ui,
                    "Allow ads",
                    &s,
                    |v| v.page().allow_ads,
                    |v| v.ads || v.banners(),
                    Action::AllowAds,
                );
                switch(
                    ui,
                    "Allow trackers",
                    &s,
                    |v| v.page().allow_trackers,
                    |v| v.trackers,
                    Action::AllowTrackers,
                );
                let scope=s.clone();
                note(ui, move || {
                    if scope.get().banners() {
                        "Allow ads also allows cookie banners on this host across profiles. Reload for network changes.".into()
                    } else {
                        "Changes apply to this exact host across profiles. Reload for network changes.".into()
                    }
                });
                let read = s.clone();
                action(ui, "Use defaults", Action::Reset).style(move || {
                    let snapshot = read.get();
                    style! {enabled:snapshot.page().allow_ads || snapshot.page().allow_trackers}
                });
                action(ui, "Reload page", Action::Reload);
            });
        },
    );
}

fn site_controls(ui: &mut Ui, model: Model, nav: Navigation) {
    let expanded = signal(false);
    let open_settings = expanded.clone();
    let state = model.clone();
    let overview = nav.clone();
    let view = nav.view.clone();
    ui.show_when(
        move || view.get() == View::Overview,
        move |ui| {
            ui.column(style! {gap:6}, |ui| {
                switch(
                    ui,
                    "Site protection",
                    &state,
                    Snapshot::protecting,
                    |s| s.ads || s.trackers || s.banners(),
                    Action::Protect,
                );
                note(ui, || "Site changes apply across profiles.".into());
                let s = state.clone();
                overview.row(ui, View::Requests, "Blocked requests", move || {
                    s.get()
                        .page()
                        .blocked_requests
                        .map_or_else(|| "Details  ›".into(), |n| format!("{n}  ›"))
                });
                let open = expanded.clone();
                let caption = expanded.clone();
                let s = state.clone();
                let controls = link(
                    ui,
                    "Site controls",
                    move || open.update(|v| *v = !*v),
                    move || {
                        let m = s.get();
                        let p = m.page();
                        let status = if p
                            .repair
                            .as_ref()
                            .is_some_and(|r| r.ads_paused || r.revealed)
                        {
                            "Temporary repair"
                        } else if !(m.ads || m.trackers || m.banners()) {
                            "Off in Privacy"
                        } else if p.allow_ads || p.allow_trackers {
                            "Saved exception"
                        } else {
                            "Uses defaults"
                        };
                        format!("{status}  {}", if caption.get() { "⌃" } else { "⌄" })
                    },
                );
                if overview.returning.get() == View::Controls {
                    controls.request_focus();
                }
                options(ui, expanded.clone(), state.clone());
                let cap = state.clone();
                let nav = overview.clone();
                let local = state.clone();
                ui.row(style! {align:Align::Center,gap:8}, |ui| {
                    ui.show_when(
                        move || {
                            let m = cap.get();
                            m.page().can_repair && m.page().repair.is_some()
                        },
                        move |ui| nav.row(ui, View::Repair, "Site not working?", String::new),
                    );
                    ui.show_when(
                        move || {
                            let m = local.get();
                            m.page().can_repair && m.page().repair.is_none()
                        },
                        |ui| {
                            action(ui, "Site not working?", Action::Repair);
                        },
                    );
                    action(ui, "Privacy settings", Action::Privacy)
                        .style(|| style! {button_variant:ButtonVariant::Plain,shrink:1});
                });
            });
        },
    );
    let requests = model.clone();
    nav.detail(ui, View::Requests, "Blocked requests", move |ui| {
        for (label, read) in [
            (
                "Ad requests",
                (|p: &Site| Some(p.blocked_ads)) as fn(&Site) -> Option<u64>,
            ),
            ("Tracker requests", |p: &Site| Some(p.blocked_trackers)),
            ("Unique requests", |p: &Site| p.blocked_requests),
            ("Hidden elements", |p: &Site| p.hidden_elements),
        ] {
            let s = requests.clone();
            ui.row(style! {align:Align::Center,gap:8}, |ui| {
                ui.text(move || label.into())
                    .style(|| style! {font_size:13,grow:1});
                ui.text(move || read(s.get().page()).map_or_else(|| "—".into(), |n| n.to_string()));
            });
        }
        let s = requests.clone();
        note(ui, move || {
            let m = s.get();
            let p = m.page();
            let overlap = p
                .blocked_requests
                .map(|n| p.blocked_ads - (n - p.blocked_trackers));
            let message = match overlap {
                Some(1) => "1 request matched both categories.".into(),
                Some(n) => format!("{n} requests matched both categories."),
                None => "Categories may overlap.".into(),
            };
            let banners = if m.banners() {
                " Ad counts include cookie banner requests."
            } else {
                ""
            };
            format!("{message}{banners} Hidden elements are counted separately.")
        });
        let s = requests.clone();
        let cap = requests.clone();
        ui.show_when(
            move || !cap.get().page().destinations.is_empty(),
            move |ui| {
                let s = s.clone();
                ui.text(|| "Destinations".into())
                    .style(|| style! {font_weight:600,font_size:13});
                note(ui, move || {
                    let m = s.get();
                    let p = m.page();
                    let mut total = 0u64;
                    let mut lines = Vec::new();
                    for d in &p.destinations {
                        total = total.saturating_add(d.requests);
                        let reason = match (d.ads > 0, d.trackers > 0) {
                            (true, true) => "Ads and trackers",
                            (true, false) => "Ads",
                            _ => "Trackers",
                        };
                        lines.push(format!("{} · {reason} · {}", d.host, d.requests));
                    }
                    if let Some(n) = p.blocked_requests.filter(|n| *n > total) {
                        lines.push(format!("Other destinations · {}", n - total));
                    }
                    lines.join("\n")
                });
            },
        );
        let s = requests.clone();
        note(ui, move || {
            s.get().lists.as_ref().map_or_else(
                || "List information unavailable.".into(),
                |l| l.summary.clone(),
            )
        });
    });
    let return_view = nav.view.clone();
    let returning = nav.returning.clone();
    nav.detail(ui, View::Repair, "Site not working?", move |ui| {
        let s = model.clone();
        note(ui, move || format!("{} · This tab only", s.get().page().host));
        let cap = model.clone();
        let original = model.clone();
        ui.show_when(move || cap.get().page().repair.as_ref().is_some_and(|r| r.original_host.is_some()), move |ui| {
            action(ui, "Open original link", Action::OpenOriginal);
            let original = original.clone();
            note(ui, move || original.get().page().repair.as_ref()
                .and_then(|r| r.original_host.as_ref())
                .map_or_else(String::new, |host| format!("Opens {host} once with tracking intact.")));
        });
        let s = model.clone();
        let cap = model.clone();
        ui.show_when(move || cap.get().page().repair.as_ref().is_some_and(|r| !r.revealed), move |ui| {
            let s = s.clone();
            action(ui, "Show hidden elements", Action::Reveal(true))
                .style(move || style! {enabled:s.get().page().repair.as_ref().is_some_and(|r|r.can_reveal)});
        });
        let cap = model.clone();
        ui.show_when(move || cap.get().page().repair.as_ref().is_some_and(|r|r.revealed), |ui| {
            action(ui, "Restore element hiding", Action::Reveal(false));
        });
        note(ui, || "Shows automatic matches until you leave or reload. Your own hidden elements stay hidden.".into());
        let s = model.clone();
        let cap = model.clone();
        ui.show_when(move || cap.get().page().repair.as_ref().is_some_and(|r|!r.ads_paused), move |ui| {
            let s = s.clone();
            action(ui, "Allow ads for one reload", Action::ReloadOnce)
                .style(move || style! {enabled:s.get().page().repair.as_ref().is_some_and(|r|r.can_reload)});
        });
        let cap = model.clone();
        ui.show_when(move || cap.get().page().repair.as_ref().is_some_and(|r|r.ads_paused), |ui| {
            action(ui, "Reload with usual settings", Action::Reload);
        });
        let s = model.clone();
        note(ui, move || match &s.get().page().repair {
            Some(r) if r.ads_paused => "Ads allowed until the next navigation. Tracker settings are unchanged.".into(),
            Some(r) if r.can_reload => "Tracker blocking stays on. The next navigation restores your settings.".into(),
            _ => "Requires an eligible page with ad and tracker blocking on.".into(),
        });
        let open = open_settings.clone();
        let back = return_view.clone();
        let focus = returning.clone();
        ui.button("Change site settings", move || {
            focus.set(View::Controls);
            open.set(true);
            back.set(View::Overview);
        })
            .style(||style!{button_variant:ButtonVariant::Plain});
    });
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 255
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_[]:".contains(&b))
}

fn valid_counts(ads: u64, trackers: u64, unique: u64) -> bool {
    unique >= ads.max(trackers) && unique <= ads.saturating_add(trackers)
}

fn valid_site(p: &Site) -> bool {
    if !valid_host(&p.host)
        || p.destinations.len() > 12
        || p.repair
            .as_ref()
            .and_then(|r| r.original_host.as_deref())
            .is_some_and(|host| !valid_host(host))
    {
        return false;
    }
    let (mut ads, mut trackers, mut unique) =
        (p.blocked_ads, p.blocked_trackers, p.blocked_requests);
    for (index, d) in p.destinations.iter().enumerate() {
        if !valid_host(&d.host)
            || d.requests == 0
            || !valid_counts(d.ads, d.trackers, d.requests)
            || p.destinations[..index]
                .iter()
                .any(|other| other.host.eq_ignore_ascii_case(&d.host))
            || d.ads > ads
            || d.trackers > trackers
            || unique.is_some_and(|n| d.requests > n)
        {
            return false;
        }
        ads -= d.ads;
        trackers -= d.trackers;
        unique = unique.map(|n| n - d.requests);
    }
    unique.is_none_or(|n| valid_counts(ads, trackers, n))
}

fn surface(site: bool) -> Ui {
    let mut ui = Ui::new(
        "Site protection",
        "dev.quiddance.lorica",
        if site { 252. } else { 420. },
        180.,
    );
    let ready = signal(false);
    let view = signal(View::Overview);
    let nav = Navigation {
        view,
        returning: signal(View::Overview),
    };
    let model = Rc::new(std::cell::OnceCell::<Model>::new());
    let current = model.clone();
    let received = ready.clone();
    let active = nav.view.clone();
    ui.on_snapshot(move |bytes| {
        let next: Snapshot =
            serde_json::from_slice(bytes).map_err(|_| "Invalid protection snapshot".to_string())?;
        // Eidos labels cannot contain NUL. Check collapsed details too, before
        // any signal writes, so rejection leaves the mounted surface usable.
        if next.error.as_ref().is_some_and(|v| v.contains('\0'))
            || next
                .lists
                .as_ref()
                .is_some_and(|l| l.summary.contains('\0') || l.details.contains('\0'))
            || next.site.is_some() != site
            || next.site.as_ref().is_some_and(|p| !valid_site(p))
        {
            return Err("Wrong surface or invalid page summary".into());
        }
        if let Some(existing) = current.get() {
            if existing.get().site.as_ref().map(|p| &p.host) != next.site.as_ref().map(|p| &p.host)
            {
                return Err("Remount for a new document".into());
            }
            if active.get() == View::Repair
                && !next
                    .site
                    .as_ref()
                    .is_some_and(|p| p.can_repair && p.repair.is_some())
            {
                active.set(View::Overview);
            }
            existing.set(Rc::new(next));
        } else {
            let _ = current.set(signal(Rc::new(next)));
            received.set(true);
        }
        Ok(())
    });
    ui.show_when(
        move || ready.get(),
        move |ui| {
            let state = model.get().unwrap().clone();
            ui.column(style! {gap:if site { 6 } else { 0 }}, |ui| {
                if site {
                    site_controls(ui, state.clone(), nav.clone());
                } else {
                    privacy_controls(ui, state.clone(), nav.clone());
                }
                let error = state.clone();
                ui.show_when(
                    move || error.get().error.is_some(),
                    move |ui| {
                        let s = state.clone();
                        ui.text(move || s.get().error.clone().unwrap_or_default())
                            .style(|| style! {error_text:true,font_size:12});
                    },
                );
            });
        },
    );
    ui
}

/// Mount in the host's Privacy group. The host supplies its exception editor.
pub fn privacy() -> Ui {
    surface(false)
}
/// Mount under the host's current document title and dispose on navigation.
pub fn page() -> Ui {
    surface(true)
}
