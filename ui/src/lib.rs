//! Privacy and document controls. The host owns policy, storage and navigation.
//! Each view consumes JSON snapshots and sends JSON actions through Eidos.

use eidos::{Align, ButtonVariant, Element, HostIntents, Icon, Signal, Ui, effect, signal, style};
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
    /// Omit for hosts without a profile-backed permission store.
    pub permissions: Option<Permissions>,
    /// Omit unless both browser-wide controls are available.
    pub advanced: Option<Advanced>,
    pub error: Option<String>,
}

/// Browser-wide choices. Keep the running session distinct from the saved
/// choice so undoing a pending restart always restores the effective state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Advanced {
    pub dns_aliases: bool,
    pub dns_forced: bool,
    pub reduce_webgl: bool,
    pub webgl_active: bool,
    pub webgl_forced: bool,
}

impl Advanced {
    fn summary(&self) -> &'static str {
        match (self.dns_aliases, self.webgl_active) {
            _ if self.webgl_active != self.reduce_webgl => "Restart pending",
            (false, false) => "Off",
            (true, true) => "Both on",
            _ => "1 on",
        }
    }
}

/// Effective values for the current profile or site. None omits an unsupported
/// or managed control. The host enforces scope and confirms every change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    pub third_party_cookies: Option<bool>,
    pub site_cookies: Option<bool>,
    pub scripts: Option<bool>,
    pub upgrade: Option<bool>,
    /// The domain whose cookies and storage will be cleared, including subdomains.
    pub domain: Option<String>,
    pub forget: Option<bool>,
    #[serde(default)]
    pub custom: bool,
    #[serde(default)]
    pub failed: bool,
}

impl Permissions {
    fn has_defaults(&self) -> bool {
        self.third_party_cookies.is_some() || self.scripts.is_some() || self.upgrade.is_some()
    }

    fn valid(&self, site: Option<&Site>) -> bool {
        self.domain.is_some() == self.forget.is_some()
            && self.domain.as_deref().is_none_or(|domain| {
                valid_host(domain)
                    && domain.split('.').all(|part| !part.is_empty())
                    && site.is_some_and(|page| {
                        page.host
                            .strip_suffix(domain)
                            .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('.'))
                    })
            })
            && if site.is_some() {
                self.third_party_cookies.is_none()
            } else {
                self.forget.is_none() && self.site_cookies.is_none() && !self.custom
            }
    }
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
    DnsAliases(bool),
    ReduceWebgl(bool),
    ThirdPartyCookies(bool),
    SiteCookies(bool),
    Scripts(bool),
    Upgrade(bool),
    Forget(bool),
    Inherit,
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
    /// Return from a page panel to its host.
    Back,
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
    switch_row(ui, title, None, model, read, enabled, intent);
}

fn switch_row(
    ui: &mut Ui,
    title: &'static str,
    help: Option<&'static str>,
    model: &Model,
    read: impl Fn(&Snapshot) -> bool + Copy + 'static,
    enabled: impl Fn(&Snapshot) -> bool + Copy + 'static,
    intent: impl Fn(bool) -> Action + Copy + 'static,
) {
    let confirmed = model.clone();
    let active = model.clone();
    ui.row(style! {align:Align::Center,gap:8}, |ui| {
        ui.column(style! {grow:1,shrink:1,min_width:0,gap:2}, |ui| {
            ui.text(move || title.into())
                .style(|| style! {font_size:13,shrink:1,min_width:0});
            if let Some(hint) = help {
                caption(ui, move || hint.into());
            }
        });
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
        .style(move || style! {width:54,height:24,shrink:0,enabled:enabled(&active.get())});
    });
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Overview,
    Advanced,
    Level,
    Permissions,
    Lists,
    Requests,
    Controls,
    Repair,
}

#[derive(Clone)]
struct Navigation {
    panel: Option<Model>,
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
    navigation_row(&button);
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
                    let back = nav.clone();
                    let sink = ui.host_intents();
                    let leave = move || {
                        if target == View::Requests {
                            send(&sink, Action::Inspect(false));
                        }
                        back.returning.set(target);
                        back.view.set(View::Overview);
                    };
                    if target == View::Permissions {
                        ui.row(style! {align:Align::Center,gap:8}, |ui| {
                            panel_heading(ui, title, None, leave).request_focus();
                            ui.column(style! {grow:1}, |_| {});
                            caption(ui, || "This profile".into());
                        });
                    } else {
                        panel_heading(
                            ui,
                            title,
                            nav.panel.clone().filter(|_| target != View::Advanced),
                            leave,
                        )
                        .request_focus();
                    }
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
                switch_row(
                    ui,
                    "Block cookie banners",
                    Some("Hides notices without accepting or rejecting cookies."),
                    &state,
                    |s| s.packs.is_some_and(|p| p.cookie),
                    |s| s.packs.is_some(),
                    Action::Cookie,
                );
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

fn permissions(ui: &mut Ui, model: &Model, site: bool) {
    let source = model.clone();
    let state = model.clone();
    ui.show_when(move || source.get().permissions.is_some(), move |ui| {
        ui.column(style! {gap:if site {10} else {0},padding_y:if site {5} else {0}}, |ui| {
            let mut toggle = |title, hint: Option<&'static str>, field: fn(&Permissions) -> Option<bool>, intent: fn(bool) -> Action| {
                let model = state.clone();
                let read = move |s: &Snapshot| s.permissions.as_ref().and_then(field);
                let cap = model.clone();
                ui.show_when(move || read(&cap.get()).is_some(), move |ui| {
                    if !site {
                        separator(ui);
                    }
                    ui.column(style! {padding_y:if site {0} else {9}}, |ui| {
                        switch_row(ui, title, hint, &model,
                            move |s| read(s).unwrap_or(false), move |s| read(s).is_some(), intent);
                    });
                });
            };
            if site {
                toggle("Block site cookies", None, |p| p.site_cookies, Action::SiteCookies);
            } else {
                toggle("Block third-party cookies", Some("Limits tracking across sites."), |p| p.third_party_cookies, Action::ThirdPartyCookies);
            }
            toggle("Block JavaScript", (!site).then_some("Some sites need scripts to work."), |p| p.scripts, Action::Scripts);
            toggle("Upgrade to HTTPS", (!site).then_some("Requests a secure connection for HTTP pages."), |p| p.upgrade, Action::Upgrade);
        });
        if site {
            let cap = state.clone();
            ui.show_when(move || cap.get().permissions.as_ref().is_some_and(|p| p.custom), |ui| {
                action(ui, "Reset permissions", Action::Inherit)
                    .style(|| style! {button_variant:ButtonVariant::Plain});
            });
            let cap = state.clone();
            let model = state.clone();
            ui.show_when(move || cap.get().permissions.as_ref().is_some_and(|p| p.forget.is_some()), move |ui| {
                ui.column(style! {gap:7,padding_y:6}, |ui| {
                separator(ui);
                switch(ui, "Forget when closed", &model,
                    |s| s.permissions.as_ref().and_then(|p| p.forget).unwrap_or(false),
                    |s| s.permissions.as_ref().is_some_and(|p| p.forget.is_some()), Action::Forget);
                let note = model.clone();
                caption(ui, move || {
                    let data = note.get();
                    let Some(p) = &data.permissions else { return String::new() };
                    let notice = if p.failed { " Some site data couldn’t be cleared." } else { "" };
                    format!("After the last page leaves, clear cookies and storage for {} and its subdomains. You may be signed out.{notice}", p.domain.as_deref().unwrap_or_default())
                });
                });
            });
        }
    });
}

fn advanced_row(ui: &mut Ui, model: &Model, navigation: &Navigation) {
    let available = model.clone();
    let state = model.clone();
    let nav = navigation.clone();
    ui.show_when(
        move || available.get().advanced.is_some(),
        move |ui| {
            separator(ui);
            let current = state.clone();
            nav.row(ui, View::Advanced, "Advanced protection", move || {
                current
                    .get()
                    .advanced
                    .as_ref()
                    .map_or_else(String::new, |a| format!("{}  ›", a.summary()))
            });
        },
    );
}

fn advanced_controls(ui: &mut Ui, model: &Model) {
    caption(ui, || {
        "All sites and profiles, including private windows".into()
    });
    switch(
        ui,
        "DNS alias filtering",
        model,
        |s| s.advanced.as_ref().is_some_and(|a| a.dns_aliases),
        |s| s.advanced.as_ref().is_some_and(|a| !a.dns_forced),
        Action::DnsAliases,
    );
    let dns = model.clone();
    caption(ui, move || {
        let prefix = if dns.get().advanced.as_ref().is_some_and(|a| a.dns_forced) {
            "Managed. "
        } else {
            ""
        };
        format!("{prefix}Checks available aliases against your filters after the first connection.")
    });
    separator(ui);
    switch(
        ui,
        "Fingerprint protection",
        model,
        |s| s.advanced.as_ref().is_some_and(|a| a.reduce_webgl),
        |s| s.advanced.as_ref().is_some_and(|a| !a.webgl_forced),
        Action::ReduceWebgl,
    );
    let graphics = model.clone();
    caption(ui, move || {
        let state = graphics.get();
        let Some(a) = &state.advanced else {
            return String::new();
        };
        let status = match (a.webgl_forced, a.webgl_active, a.reduce_webgl) {
            (true, true, false) => "Managed. Restart to turn off.",
            (true, false, true) => "Managed. Restart to turn on.",
            (true, _, _) => "Managed.",
            (_, true, false) => "Restart to turn off.",
            (_, false, true) => "Restart to turn on.",
            _ => "Changes require a restart.",
        };
        if cfg!(feature = "extended-fingerprint") {
            format!("Limits what sites learn about your device. {status}")
        } else if cfg!(feature = "audio-readbacks") {
            format!("Limits graphics and audio fingerprinting. {status}")
        } else {
            format!("Limits graphics fingerprinting. {status}")
        }
    });
}

fn privacy_controls(ui: &mut Ui, model: Model, nav: Navigation) {
    let state = model.clone();
    let overview = nav.clone();
    let view = nav.view.clone();
    ui.show_when(
        move || view.get() == View::Overview,
        move |ui| {
            ui.column(style! {gap:0}, |ui| {
                let s = state.clone();
                overview.row(ui, View::Level, "Protection level", move || {
                    format!("{}  ›", level(&s.get()))
                });
                let s = state.clone();
                separator(ui);
                overview.row(ui, View::Lists, "Filter lists", move || {
                    s.get()
                        .lists
                        .as_ref()
                        .map_or_else(|| "Unavailable".into(), |l| format!("{}  ›", l.summary))
                });
                let s = state.clone();
                let controls = overview.clone();
                let cap = state.clone();
                ui.show_when(
                    move || {
                        cap.get()
                            .permissions
                            .as_ref()
                            .is_some_and(Permissions::has_defaults)
                    },
                    move |ui| {
                        separator(ui);
                        controls.row(ui, View::Permissions, "Site permissions", || {
                            "This profile  ›".into()
                        });
                    },
                );
                advanced_row(ui, &state, &overview);
                separator(ui);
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
    nav.detail(ui, View::Permissions, "Site permissions", move |ui| {
        permissions(ui, &state, false);
    });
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
        ui.row(style! {min_height:32,gap:8,align:Align::Center}, |ui| {
            ui.text(|| "Reload open pages to apply changes.".into())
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

fn panel_heading(
    ui: &mut Ui,
    title: &'static str,
    page: Option<Model>,
    leave: impl FnMut() + 'static,
) -> Element {
    let spoken = page.clone();
    let button = ui.button_content("Back", leave, |ui| {
        ui.icon(Icon::Back)
            .style(|| style! {width:18,height:16,opacity:0.8});
        ui.column(style! {grow:1,shrink:1,min_width:0,gap:2}, |ui| {
            ui.text(move || title.into())
                .style(|| style! {font_size:13,font_weight:600});
            if let Some(site) = page {
                caption(ui, move || site.get().page().host.clone());
            }
        });
    });
    button.button_accessible_label(move || match &spoken {
        Some(site) => format!("Back, {title}, {}", site.get().page().host),
        None => format!("Back, {title}"),
    });
    button.style(|| {
        style! {
            button_variant:ButtonVariant::Plain,align:Align::Center,gap:9,
            min_height:28,padding_x:3,padding_y:0
        }
    });
    button
}

fn navigation_row(element: &Element) {
    element.style(|| {
        style! {
            button_variant:ButtonVariant::Plain,align:Align::Center,gap:8,
            min_height:34,padding_x:0,padding_y:3
        }
    });
}

fn group(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.column(
        style! {background:0x8888881c,radius:10,padding_x:10,padding_y:4},
        content,
    );
}

fn caption(ui: &mut Ui, read: impl Fn() -> String + 'static) {
    ui.text(read)
        .style(|| style! {font_size:11,opacity:0.7,shrink:1,min_width:0});
}

fn command(
    ui: &mut Ui,
    title: &'static str,
    icon: Option<Icon>,
    press: impl FnMut() + 'static,
    enabled: impl Fn() -> bool + 'static,
) -> Element {
    let button = ui.button_content(title, press, |ui| {
        if let Some(i) = icon {
            ui.icon(i)
                .style(|| style! {width:16,height:16,opacity:0.76});
        }
        ui.text(move || title.into())
            .style(|| style! {font_size:13,grow:1,shrink:1,min_width:0});
    });
    button.style(move || {
        style! {
            button_variant:ButtonVariant::Plain,align:Align::Center,gap:8,
            min_height:30,padding_x:0,padding_y:3,enabled:enabled()
        }
    });
    button
}

fn allowances(ui: &mut Ui, state: &Model) {
    switch(
        ui,
        "Allow ads",
        state,
        |v| v.page().allow_ads,
        |v| v.ads || v.banners(),
        Action::AllowAds,
    );
    switch(
        ui,
        "Allow trackers",
        state,
        |v| v.page().allow_trackers,
        |v| v.trackers,
        Action::AllowTrackers,
    );
}

fn site_settings(ui: &mut Ui, state: &Model) {
    caption(ui, || "Across profiles".into());
    group(ui, |ui| {
        ui.column(style! {gap:9,padding_y:6}, |ui| {
            allowances(ui, state);
            let cap = state.clone();
            ui.show_when(
                move || cap.get().banners(),
                |ui| {
                    caption(ui, || "Allowing ads also allows cookie banners.".into());
                },
            );
            let source = state.clone();
            ui.show_when(
                move || {
                    let m = source.get();
                    m.page().allow_ads || m.page().allow_trackers
                },
                |ui| {
                    action(ui, "Use defaults", Action::Reset)
                        .style(|| style! {button_variant:ButtonVariant::Plain});
                },
            );
        });
    });
    let cap = state.clone();
    let model = state.clone();
    ui.show_when(
        move || cap.get().permissions.is_some(),
        move |ui| {
            ui.column(style! {gap:8}, |ui| {
                caption(ui, || "This profile".into());
                group(ui, |ui| permissions(ui, &model, true));
            });
        },
    );
    action(ui, "Reload page", Action::Reload);
}

fn options(ui: &mut Ui, expanded: Signal<bool>, state: Model, panel: bool) {
    let cap = state.clone();
    ui.show_when(
        move || expanded.get() && (!panel || cap.get().permissions.is_none()),
        move |ui| {
            separator(ui);
            ui.column(style! {gap:9,padding_y:9}, |ui| {
                allowances(ui, &state);
                let scope = state.clone();
                caption(ui, move || {
                    if scope.get().banners() {
                        "Allowing ads also allows cookie banners. Reload to apply.".into()
                    } else {
                        "Reload to apply network changes.".into()
                    }
                });
                ui.row(style! {gap:8}, |ui| {
                    let read = state.clone();
                    action(ui, "Use defaults", Action::Reset).style(move || {
                        let m = read.get();
                        let custom = m.page().allow_ads || m.page().allow_trackers;
                        style! {button_variant:ButtonVariant::Plain,grow:1,enabled:custom}
                    });
                    action(ui, "Reload page", Action::Reload).style(|| style! {grow:1});
                });
                let cap = state.clone();
                ui.show_when(
                    move || cap.get().permissions.is_some(),
                    |ui| {
                        separator(ui);
                        caption(ui, || "This profile".into());
                    },
                );
                permissions(ui, &state, true);
            });
        },
    );
}

fn site_controls(ui: &mut Ui, model: Model, nav: Navigation, title: &'static str) {
    let expanded = signal(false);
    let open_settings = expanded.clone();
    let state = model.clone();
    let overview = nav.clone();
    let view = nav.view.clone();
    ui.show_when(
        move || view.get() == View::Overview,
        move |ui| {
            ui.column(style! {gap:10}, |ui| {
                if let Some(panel) = overview.panel.clone() {
                    let sink = ui.host_intents();
                    let button =
                        panel_heading(ui, title, Some(panel), move || send(&sink, Action::Back));
                    if overview.returning.get() == View::Overview {
                        button.request_focus();
                    }
                }
                group(ui, |ui| {
                    ui.column(style! {padding_y:6,gap:2}, |ui| {
                        switch(
                            ui,
                            if overview.panel.is_some() {
                                "Protect this site"
                            } else {
                                DEFAULT_TITLE
                            },
                            &state,
                            Snapshot::protecting,
                            |m| m.ads || m.trackers || m.banners(),
                            Action::Protect,
                        );
                        let status = state.clone();
                        caption(ui, move || {
                            let m = status.get();
                            if !(m.ads || m.trackers || m.banners()) {
                                "Off in Privacy settings".into()
                            } else {
                                "Applies across profiles".into()
                            }
                        });
                    });
                });
                group(ui, |ui| {
                    let s = state.clone();
                    overview.row(ui, View::Requests, "Blocked requests", move || {
                        s.get()
                            .page()
                            .blocked_requests
                            .map_or_else(|| "Details  ›".into(), |n| format!("{n}  ›"))
                    });
                    separator(ui);
                    let open = expanded.clone();
                    let caption = expanded.clone();
                    let s = state.clone();
                    let route = overview.view.clone();
                    let panel = overview.panel.is_some();
                    let target = state.clone();
                    let controls = link(
                        ui,
                        "Site controls",
                        move || {
                            if panel && target.get().permissions.is_some() {
                                route.set(View::Controls);
                            } else {
                                open.update(|v| *v = !*v);
                            }
                        },
                        move || {
                            let m = s.get();
                            let p = m.page();
                            let status = if p.allow_ads
                                || p.allow_trackers
                                || m.permissions
                                    .as_ref()
                                    .is_some_and(|v| v.custom || v.forget == Some(true))
                            {
                                "Custom"
                            } else {
                                "Default"
                            };
                            let suffix = if panel && m.permissions.is_some() {
                                "›"
                            } else if caption.get() {
                                "⌃"
                            } else {
                                "⌄"
                            };
                            format!("{status}  {suffix}")
                        },
                    );
                    if overview.returning.get() == View::Controls {
                        controls.request_focus();
                    }
                    options(ui, expanded.clone(), state.clone(), panel);
                    advanced_row(ui, &state, &overview);
                    let cap = state.clone();
                    let nav = overview.clone();
                    let repairs = state.clone();
                    let local = state.clone();
                    ui.show_when(
                        move || {
                            let m = cap.get();
                            m.page().can_repair && m.page().repair.is_some()
                        },
                        move |ui| {
                            separator(ui);
                            let status = repairs.clone();
                            nav.row(ui, View::Repair, "Site not working?", move || {
                                let m = status.get();
                                if m.page()
                                    .repair
                                    .as_ref()
                                    .is_some_and(|r| r.ads_paused || r.revealed)
                                {
                                    "Repair active  ›".into()
                                } else {
                                    "›".into()
                                }
                            });
                        },
                    );
                    ui.show_when(
                        move || {
                            let m = local.get();
                            m.page().can_repair && m.page().repair.is_none()
                        },
                        |ui| {
                            separator(ui);
                            let sink = ui.host_intents();
                            command(
                                ui,
                                "Site not working?",
                                None,
                                move || send(&sink, Action::Repair),
                                || true,
                            );
                        },
                    );
                });
                let sink = ui.host_intents();
                command(
                    ui,
                    "Privacy settings",
                    Some(Icon::Settings),
                    move || send(&sink, Action::Privacy),
                    || true,
                );
            });
        },
    );
    let settings = model.clone();
    nav.detail(ui, View::Controls, "Site controls", move |ui| {
        site_settings(ui, &settings);
    });
    let requests = model.clone();
    nav.detail(ui, View::Requests, "Blocked requests", move |ui| {
        request_detail(ui, &requests)
    });
    let returning = nav.returning.clone();
    let view = nav.view.clone();
    let panel = nav.panel.is_some();
    nav.detail(ui, View::Repair, "Site not working?", move |ui| {
        repairs(ui, &model);
        let focus = returning.clone();
        let open = open_settings.clone();
        let back = view.clone();
        let page = model.clone();
        command(
            ui,
            "Change site settings",
            Some(Icon::Settings),
            move || {
                focus.set(View::Controls);
                if panel && page.get().permissions.is_some() {
                    back.set(View::Controls);
                } else {
                    open.set(true);
                    back.set(View::Overview);
                }
            },
            || true,
        );
    });
}

fn request_detail(ui: &mut Ui, requests: &Model) {
    group(ui, |ui| {
        for (label, read) in [
            (
                "Unique requests",
                (|p: &Site| p.blocked_requests) as fn(&Site) -> Option<u64>,
            ),
            ("Ad requests", |p| Some(p.blocked_ads)),
            ("Tracker requests", |p| Some(p.blocked_trackers)),
            ("Hidden elements", |p| p.hidden_elements),
        ] {
            if label == "Hidden elements" {
                separator(ui);
            }
            let s = requests.clone();
            ui.row(style! {align:Align::Center,gap:8,min_height:29}, |ui| {
                ui.text(move || label.into())
                    .style(|| style! {font_size:13,grow:1});
                ui.text(move || read(s.get().page()).map_or_else(|| "—".into(), |n| n.to_string()))
                    .style(|| style! {font_size:13,font_weight:600});
            });
        }
    });
    let s = requests.clone();
    let has_note = requests.clone();
    ui.show_when(
        move || {
            let m = has_note.get();
            m.banners() || overlap(m.page()) != Some(0)
        },
        move |ui| {
            let s = s.clone();
            caption(ui, move || {
                let m = s.get();
                let mut message = match overlap(m.page()) {
                    Some(0) => String::new(),
                    Some(1) => "1 request matched both categories.".into(),
                    Some(n) => format!("{n} requests matched both categories."),
                    None => "Categories may overlap.".into(),
                };
                if m.banners() {
                    message.push_str(" Ads include cookie banners.");
                }
                message.trim().to_owned()
            });
        },
    );
    let cap = requests.clone();
    let rows = requests.clone();
    ui.show_when(
        move || !cap.get().page().destinations.is_empty(),
        move |ui| {
            ui.column(style! {padding_y:4}, |ui| {
                caption(ui, || "Destinations".into())
            });
            let rows = rows.clone();
            group(ui, |ui| {
                ui.for_each_keyed(
                    move || destination_rows(rows.get().page()),
                    |row| row.0.clone(),
                    |ui, row| {
                        let host = row.clone();
                        let count = row.clone();
                        ui.row(style! {align:Align::Center,gap:8,padding_y:5}, |ui| {
                            ui.column(style! {grow:1,shrink:1,min_width:0,gap:1}, |ui| {
                                ui.text(move || host.get().0)
                                    .style(|| style! {font_size:12});
                                caption(ui, move || row.get().1.into());
                            });
                            ui.text(move || count.get().2.to_string())
                                .style(|| style! {font_size:12,font_weight:600});
                        });
                    },
                );
            });
        },
    );
    let s = requests.clone();
    caption(ui, move || {
        s.get().lists.as_ref().map_or_else(
            || "List information unavailable.".into(),
            |l| l.summary.clone(),
        )
    });
}

fn overlap(p: &Site) -> Option<u64> {
    p.blocked_requests
        .map(|n| p.blocked_ads - (n - p.blocked_trackers))
}

fn destination_rows(p: &Site) -> Vec<(String, &'static str, u64)> {
    let mut total = 0u64;
    let mut rows = Vec::new();
    for d in &p.destinations {
        total = total.saturating_add(d.requests);
        let reason = match (d.ads > 0, d.trackers > 0) {
            (true, true) => "Ads and trackers",
            (true, false) => "Ads",
            _ => "Trackers",
        };
        rows.push((d.host.clone(), reason, d.requests));
    }
    if let Some(n) = p.blocked_requests.filter(|n| *n > total) {
        rows.push(("Other destinations".into(), "", n - total));
    }
    rows
}

fn repairs(ui: &mut Ui, model: &Model) {
    let cap = model.clone();
    let original = model.clone();
    ui.show_when(
        move || {
            cap.get()
                .page()
                .repair
                .as_ref()
                .is_some_and(|r| r.original_host.is_some())
        },
        move |ui| {
            let sink = ui.host_intents();
            let original = original.clone();
            group(ui, |ui| {
                let label = original.clone();
                let open = command(
                    ui,
                    "Open original link",
                    Some(Icon::Link),
                    move || send(&sink, Action::OpenOriginal),
                    || true,
                );
                open.button_accessible_label(move || {
                    let snapshot = label.get();
                    let host = snapshot
                        .page()
                        .repair
                        .as_ref()
                        .and_then(|r| r.original_host.as_deref());
                    host.map_or_else(
                        || "Open original link".into(),
                        |h| format!("Open original link, {h}, with tracking intact"),
                    )
                });
                ui.column(style! {padding_y:3}, |ui| {
                    caption(ui, move || {
                        original
                            .get()
                            .page()
                            .repair
                            .as_ref()
                            .and_then(|r| r.original_host.as_ref())
                            .map_or_else(String::new, |host| {
                                format!("Opens {host} once with tracking intact.")
                            })
                    });
                });
            });
        },
    );
    caption(ui, || "This tab only".into());
    group(ui, |ui| {
        ui.column(style! {padding_y:6,gap:2}, |ui| {
            switch(
                ui,
                "Show hidden elements",
                model,
                |m| m.page().repair.as_ref().is_some_and(|r| r.revealed),
                |m| {
                    m.page()
                        .repair
                        .as_ref()
                        .is_some_and(|r| r.can_reveal || r.revealed)
                },
                Action::Reveal,
            );
            let state = model.clone();
            caption(ui, move || match &state.get().page().repair {
                Some(r) if r.revealed || r.can_reveal => {
                    "Manually hidden elements stay hidden.".into()
                }
                _ => "Automatic hiding is unavailable.".into(),
            });
        });
        separator(ui);
        let paused = model.clone();
        let active = model.clone();
        let state = model.clone();
        ui.show_when(
            move || {
                active
                    .get()
                    .page()
                    .repair
                    .as_ref()
                    .is_some_and(|r| !r.ads_paused)
            },
            move |ui| {
                let sink = ui.host_intents();
                let state = state.clone();
                command(
                    ui,
                    "Allow ads for one reload",
                    None,
                    move || send(&sink, Action::ReloadOnce),
                    move || {
                        state
                            .get()
                            .page()
                            .repair
                            .as_ref()
                            .is_some_and(|r| r.can_reload)
                    },
                );
            },
        );
        ui.show_when(
            move || {
                paused
                    .get()
                    .page()
                    .repair
                    .as_ref()
                    .is_some_and(|r| r.ads_paused)
            },
            |ui| {
                let sink = ui.host_intents();
                command(
                    ui,
                    "Reload with usual settings",
                    None,
                    move || send(&sink, Action::Reload),
                    || true,
                );
            },
        );
        let state = model.clone();
        ui.column(style! {padding_y:3}, |ui| {
            caption(ui, move || match &state.get().page().repair {
                Some(r) if r.ads_paused => "Ads allowed until you leave this page.".into(),
                Some(r) if r.can_reload => "Trackers stay blocked.".into(),
                _ => "Requires an eligible page with ad and tracker blocking on.".into(),
            });
        });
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

#[derive(Clone, Copy, PartialEq)]
enum Surface {
    Privacy,
    Page,
    Panel,
}

const DEFAULT_TITLE: &str = "Site protection";

fn surface(surface: Surface, title: &'static str) -> Ui {
    let site = surface != Surface::Privacy;
    let mut ui = Ui::new(
        title,
        "dev.quiddance.lorica",
        if site { 252. } else { 420. },
        180.,
    );
    let ready = signal(false);
    let view = signal(View::Overview);
    let model = Rc::new(std::cell::OnceCell::<Model>::new());
    let current = model.clone();
    let received = ready.clone();
    let active = view.clone();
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
            || next
                .permissions
                .as_ref()
                .is_some_and(|p| !p.valid(next.site.as_ref()))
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
            let available = match active.get() {
                View::Advanced => next.advanced.is_some(),
                View::Repair => next
                    .site
                    .as_ref()
                    .is_some_and(|p| p.can_repair && p.repair.is_some()),
                View::Permissions => next
                    .permissions
                    .as_ref()
                    .is_some_and(Permissions::has_defaults),
                _ => true,
            };
            if !available {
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
            let nav = Navigation {
                panel: (surface == Surface::Panel).then(|| state.clone()),
                view: view.clone(),
                returning: signal(View::Overview),
            };
            ui.column(style! {gap:if site { 6 } else { 0 }}, |ui| {
                if site {
                    site_controls(ui, state.clone(), nav.clone(), title);
                } else {
                    privacy_controls(ui, state.clone(), nav.clone());
                }
                let advanced = state.clone();
                nav.detail(ui, View::Advanced, "Advanced protection", move |ui| {
                    advanced_controls(ui, &advanced);
                });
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
    privacy_with_title(DEFAULT_TITLE)
}

/// As [`privacy`], with the host's static name for the settings surface.
pub fn privacy_with_title(title: &'static str) -> Ui {
    surface(Surface::Privacy, title)
}

/// Mount under the host's current document title and dispose on navigation.
pub fn page() -> Ui {
    surface(Surface::Page, DEFAULT_TITLE)
}

/// A complete document panel with its own host title and Back control.
/// Handle `Action::Back` by returning to the calling menu. Nested views
/// navigate locally. Dispose the panel when the document changes.
pub fn page_panel() -> Ui {
    page_panel_with_title(DEFAULT_TITLE)
}

/// As [`page_panel`], with the host's static name in the heading and Back label.
/// Use a short interface string, never a value supplied by a page.
pub fn page_panel_with_title(title: &'static str) -> Ui {
    surface(Surface::Panel, title)
}
