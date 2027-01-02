<p align="center">
  <a href="https://github.com/quiddance/lorica"><img src=".github/logo.svg" alt="Lorica logo" width="112" height="112"></a>
</p>

<h1 align="center">Lorica</h1>

<p align="center">
  <strong>Filter browser requests and update lists in Rust</strong>
</p>

<p align="center">
  <a href="https://github.com/quiddance/lorica/actions/workflows/ci.yml"><img src="https://github.com/quiddance/lorica/actions/workflows/ci.yml/badge.svg?branch=main" alt="Lorica CI"></a>
  <a href="#embed-controls">Controls</a> &nbsp;·&nbsp;
  <a href="#build-and-test"><img src="https://img.shields.io/badge/Rust-1.96-baa4ff" alt="Rust 1.96"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-76e0c9" alt="Apache 2.0"></a>
</p>

<p align="center">
  <a href="#check-a-request">Quick start</a> &nbsp;·&nbsp;
  <a href="sdk">Browser SDK</a> &nbsp;·&nbsp;
  <a href="LISTS.md">Filter lists</a> &nbsp;·&nbsp;
  <a href="#resolve-site-selectors">Selectors</a> &nbsp;·&nbsp;
  <a href="#update-lists">Updates</a> &nbsp;·&nbsp;
  <a href="#embed-controls">Controls</a> &nbsp;·&nbsp;
  <a href="#build-and-test">Build</a>
</p>

---

Lorica tells a browser whether a request matches an ad rule, a tracker rule or both. A browser can allow ads on a site while continuing to block trackers. Requests stay on the device.

The browser supplies its own lists and decides when to check a request. Lorica groups rules by category, verifies signed updates and switches readers to a complete revision. Existing readers can finish with the rules they started with.

Use the [Rust browser SDK](sdk) to integrate the list worker, native bindings and fingerprint protections. A standalone [test host](sdk/tests/host.rs) exercises the SDK without a browser, UI framework or network. The [Chromium adapters](sdk/chromium) are optional.

## Check a request

Run `cargo run --locked --example filter` to try an advertising rule against a synthetic script URL. The [example](examples/filter.rs) needs no browser or list download.

```rust
use lorica::{Categories, Category, Snapshot, Source};

let ads = Source { id: "example", category: Category::Ads, minimum: 1 };
let rules = Snapshot::bundled([(ads, "||ads.example^$script")])?;
let result = rules.check(
    "https://ads.example/banner.js",
    "https://news.example/",
    "script",
    "GET",
    Categories::ALL,
);
assert!(result.ads && !result.trackers);
Ok::<(), lorica::Error>(())
```

Pass the initiating document, resource type and HTTP method on every check, including redirects. The application decides which categories are enabled. A matching exception in one source can undo an ordinary block in another source of the same category. Important rules retain priority.

## Optional lists

[China, Dutch, Germany, Italy, Portuguese, Spanish and cookie notices](LISTS.md#optional-production-channels) have independent signed feeds. Start each with an empty filter. Pass the selected snapshots to [`Selection`](src/packs.rs) for each network and stylesheet decision. Removing a selection takes effect on the next decision. Reapply the stylesheet to update open pages. Regional lists share ad exceptions. For site exceptions and a temporary ad pause, omit the cookie snapshot on both request and stylesheet calls. Disabling ads globally leaves cookie filtering independent. Cookie filtering has its own result and never submits a consent decision. [Scroll recovery](LISTS.md#cookie-scroll-recovery) is local to the automatic stylesheet.

The Eidos component accepts an optional `packs` object with `germany`, `italy`, `cookie` and an optional `suggested` region. Only send a suggestion derived locally. Provide optional booleans for `china`, `dutch`, `portuguese` and `spanish` when supported. Handle each operation of the same name. Regional choices expand in place. The list count excludes pending downloads. Both cookie switches display one confirmed value. Hosts supply list health and update timing. Keep `lists.summary` short enough for a status row next to **Update now**. The row expands to reveal `lists.details` and stays open as the host delivers updates.

## Protect a link

Enable the optional `navigation` feature. Supply facts from the browser before a user follows a link. A result of `None` leaves the navigation alone.

```rust
use lorica::navigation::{Navigation, protect};

let result = protect(Navigation {
    source: "https://news.example.com/",
    target: "https://shop.example.net/book?id=7&gclid=abc#reviews",
    method: "GET",
    top_level: true,
    user_link: true,
    trackers: true,
});
assert_eq!(result.as_deref(), Some("https://shop.example.net/book?id=7#reviews"));
```

The policy removes `fbclid`, `gclid`, `dclid`, `msclkid`, `ttclid` and `twclid` on eligible cross-site links. It keeps campaign fields, repeated unrelated fields, ordering and escapes. Opaque origins, ambiguous keys, protected parameters and sensitive routes leave the original intact. Hosts can share the [protected name catalog](src/protected.txt) with copy commands.

The first redirect catalog recognizes only the HTTPS root of `out.reddit.com` with one `url` field and `t.umblr.com/redirect` with one `z` field. It accepts one encoded HTTPS destination. Extra fields, nested catalog entries and ambiguous destinations or IP literals are ineligible. These URL shapes were checked against [public documentation](https://github.com/Coreho/nudl/blob/master/docs/RULES.md) on 30 December 2026. Tests use synthetic links. Remote behavior can change.

Always recheck site permissions for the source, wrapper and proposed destination. Keep browser security checks, referrer policy and profile routing in force. Exclude forms, downloads, history, retries and server redirects from `user_link`. Never send a URL to the component. Set `repair.originalHost` to the original hostname only when the current document supports a one-shot retry. Consume `OpenOriginal` after validating the document again. Discard the original on navigation and keep it out of telemetry.

## Evaluate advanced protections

Enable the optional `advanced` feature for two independent, off-by-default experiments.

- After ordinary matching allows a request, pass the visited page, initiator and the current hop’s trusted DNS names to [AliasRequest](src/advanced.rs). Lorica considers up to eight names including the requested host. Only same-site requests with a cross-site alias qualify. Keep the original request’s category gates and selected regional lists. Skip the recheck if host settings change in flight. An ad engine that mixes EasyList Cookie into its rules is ineligible for alias ad checks. Use the result once for that hop. Never follow an alias as a URL or start another lookup. Response-time checks can stop delivery, but the server may already have received data.
- [GraphicsCapabilities](src/advanced.rs) permits withholding `WEBGL_debug_renderer_info` only when explicitly requested and supported for both documents and worker canvases. The engine must enforce this during enumeration and lookup in every context. This reduces one source of hardware information and makes no determination about tracking intent.

Run `cargo test --locked --features advanced --test advanced` for synthetic chains, exceptions, context boundaries and partial capabilities.

## Resolve site selectors

Enable the optional `cosmetic` feature to ask the same snapshot which elements to hide. The default build only checks network requests.

```rust
use lorica::Categories;
use lorica::cosmetic::{Document, Frame};

let css = rules.stylesheet(Document {
    url: "https://news.example/article",
    frame: Frame::TopLevel,
    enabled: Categories::ALL,
    auto_hide: true,
});
```

Pass the effective categories for the top-level site, including any exceptions. For a child document, use `Frame::SameOriginChild` only after the browser confirms its origin matches the top-level document. Supply the top-level URL for a second check. Use `Frame::Excluded` for cross-origin, opaque, sandboxed unique-origin or protected contexts.

The browser owns a separate automatic stylesheet. Apply the returned CSS through the browser’s native stylesheet API. The browser matches newly inserted elements and class or ID changes. Use `rules.hiding` for site-specific selectors alone. Replace the layer when the document, policy or revision changes. An empty result clears it. Keep manual choices separate. See [supported syntax and counts](LISTS.md#site-specific-hiding).

## Update lists

1. Create a `Filter` from a bundled snapshot so the first request works offline.
2. On a background thread, open an [Updater](src/update.rs) with the filter, expected sources, a dedicated Ed25519 verification key and a private cache directory. Opening it checks both cache slots and restores the newest usable revision.
3. Call `run` with your download and wait callbacks. The first check runs immediately. The callback receives a six-hour delay after success or 30 minutes after failure. Returning false stops the loop. Use an interruptible wait if the host can unload the library.
4. Call `filter.current()` for each request. A rejected update leaves the previous rules in use.

The host owns HTTPS, timeouts, cancellation and signing infrastructure. Use a fixed endpoint without cookies or browsing context. Apply [the input limits and signing procedure](LISTS.md#prepare-a-revision) before distribution. The [update tests](tests/updates.rs) exercise the full cycle in a temporary directory.

## Embed controls

The separate [lorica-ui](ui) crate provides native [Eidos](https://github.com/quiddance/eidos) controls for settings and individual pages. The filter engine has no UI dependency. The pinned Eidos revision has no declared license. Confirm your rights to distribute Eidos separately.

* Hosts can supply a short static product name with `privacy_with_title` and `page_panel_with_title`. The panel uses it in the visible heading and accessible Back label. The default factories retain **Site protection**.
* Mount `lorica_ui::privacy()` once inside an existing settings group. Lorica draws the overview rows and each detail’s leading Back icon and title. Provide an exception editor when the user selects **Site exceptions**.
* For a dedicated view, mount `lorica_ui::page_panel()` when someone opens **Site protection**. The component draws its own Back control, title and host. **Blocked requests** and **Site not working?** open inside the panel. Back returns to the site overview first. Handle `Action::Back` (`{"op":"back"}`) by returning to the calling menu.
* If your host already displays the site name and handles navigation, keep using `lorica_ui::page()`. This version never sends `Back`.

Dispose either page view on dismissal or a change of document, even on the same host. Hosts that match every `Action` variant must add a case for `Back`.

Use the same Eidos runtime for the view and its host. Send a JSON [Snapshot](ui/src/lib.rs) after mounting and after every accepted or rejected action. Handle the tagged `Action` on the UI thread against the original document. Keep addresses, history, persistence and network access in the browser. Omit the unique total if the engine reports only category counts. Set optional capabilities only when implemented.

### Site permissions

Supply `advanced` only when the host supports both browser-wide controls. The same **Advanced protection** detail appears in settings and the page panel. Send `dnsAliases`, `dnsForced`, `reduceWebgl`, `webglActive` and `webglForced` as booleans. The host confirms the saved choices via snapshots and disables locked controls. Handle `dnsAliases` and `reduceWebgl` actions with boolean values. Compare the saved graphics choice with the running session to show a pending restart in either direction. Apply changes across profiles and private windows, validate the document before accepting page actions and omit controls on read-only surfaces. DNS checks depend on response metadata. The switch covers WebGL debug information. Hosts can connect [canvas](sdk/README.md#canvas-readbacks), [GPU and audio](sdk/README.md#gpu-and-audio-readbacks) through the same SDK decision. Enable the `lorica-ui` feature `audio-readbacks` only when the host has wired both offline output and analyser reads. Hosts that also integrate [font, language, display and device signals](sdk/README.md#browser-signals) can enable `extended-fingerprint`, which includes `audio-readbacks`. Both features update the caption and keep the same preference and restart behavior.

Supply an optional `permissions` object to show profile defaults in **Site permissions** or effective values inside **Site controls**. In the page panel, **Site controls** opens a separate view with ad exceptions above the profile controls. Back returns to the site overview. The profile view pairs each supported switch with a short explanation. Omit unavailable fields. Removing the last profile control returns to the overview. Existing JSON hosts can omit the whole object. Rust hosts constructing snapshots add `permissions: None` and handle the new [actions](ui/src/lib.rs).

* `thirdPartyCookies` blocks third-party cookies for a profile. `siteCookies` blocks cookies for the current origin. Both are independent of banner filtering.
* `scripts` blocks page JavaScript. `upgrade` asks for additional HTTPS upgrades. With the `navigation` feature, call `navigation::should_upgrade` on eligible initial requests after resolving the destination’s policy. Change only the scheme in the browser and preserve certificate checks.
* Set `custom` when a site has permission overrides. `Inherit` restores inherited permissions without changing ads or forgetting.
* Send `forget` only for a site with an explicit `domain` and a host that can clear that domain and its subdomains in the correct profile. Wait for the last live page to leave, coordinate concurrent visits and report incomplete removal with `failed`.

The host applies these intents using native browser settings. Validate each against the original profile and document. An ad exception must never weaken a permission.

The request view reports category overlap separately from automatic hiding. Send at most twelve destination host summaries with no paths, queries or credentials. Update the optional hidden count while `Inspect(true)` is active. Stop on Back, dismissal or document replacement. An unavailable count appears as a dash.

For built-in site repairs, set `canRepair` and supply `repair`. The **Show hidden elements** switch reflects the confirmed `revealed` state. Handle `Reveal` only for the current document’s automatic styles and `ReloadOnce` only for a safe, explicit reload with tracker blocking still active. The host must recheck eligibility at execution and expire temporary changes on navigation. Neither action saves a site exception.

Run `cargo test --locked --manifest-path ui/Cargo.toml` to exercise both surfaces with synthetic data.

## Build and test

Use Rust 1.96 or later. This repository is under development. Pin a reviewed Git revision in your application.

```sh
cargo test --locked
cargo test --locked --all-features
cargo run --locked --example filter
cargo clippy --all-targets --locked -- -D warnings
cargo fmt --check
```

## Scope and license

Lorica provides the Rust engine, a browser SDK and optional Chromium and Eidos integrations. The browser supplies trusted context, persists preferences and connects native enforcement hooks.

Lorica is licensed under [Apache 2.0](LICENSE). It uses [Brave’s adblock-rust](https://github.com/brave/adblock-rust) under MPL 2.0. The [source catalog](LISTS.md) describes external filter lists and their attribution. The [signed base channel](LISTS.md#production-base-channel) distributes EasyList and EasyPrivacy separately from the crate.
