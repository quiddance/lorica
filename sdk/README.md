# Lorica browser SDK

Depend on the `lorica-sdk` package from a reviewed Git revision. It re-exports the matching `lorica` core. It has no UI or Chromium dependency. To try an independent embedding, run the [host tests](tests/host.rs) from the repository root.

```sh
cargo test --manifest-path sdk/Cargo.toml --locked --test host
cargo test --manifest-path sdk/Cargo.toml --locked --no-default-features
```

## Startup and list updates

Call `install` once in the browser process. Supply a closure producing a trusted offline `Snapshot` and a `Config`. The first call owns the process configuration. Keep the library and any change callback loaded until exit. A process shares one list catalog, selection and update preference. Use the core directly if separate concurrent catalogs are required.

For the production feed, package EasyList and EasyPrivacy in that order and supply an absolute, application-owned cache directory. Leave feed overrides unset. Without a cache or with default features disabled the runtime stays offline. A custom HTTPS feed requires a separate verification key and disables production subscriptions. Never take feed configuration from web content.

The worker restores verified caches, even with polling off. Call `lorica_select_packs` with the saved selection and ad preference after installation, before resolving site policy. Reapply both together on the same browser sequence after edits. Pass the automatic update preference separately. Polling starts disabled. A manual check runs once and leaves the preference alone. Route notifications from the worker back to the browser thread. Inspect readiness and active revisions before reporting downloaded sources as active.

## Browser hooks

Build a Rust library that calls `install` and links the SDK. Native callers can use [the matching header](chromium/lorica_sdk.h). Pin the header and runtime together. Inputs are borrowed NUL-terminated UTF-8 strings. Copy callback data synchronously. Supply a writable, disjoint output buffer for navigation. Check symbol availability when loading dynamically, including the optional Windows update hook.

* Resolve exceptions against the committed top-level host. Pass the effective site policy into ordinary requests (`check` in Rust or `lorica_matches` in C) and document styles. The two count bits represent advertising and tracking. A cookie notice contributes once to advertising.
* Check response provenance with `lorica_accept_aliases` before calling `lorica_aliases`. Use only the same hop's engine-supplied resolution and the original request policy. Never trigger another lookup.
* The optional [Chromium files](chromium) provide request classification, page and renderer adapters, the local player repair, navigation retry handling and profile-backed site permissions and data removal. Compile the selected files against the matching engine. The browser owns interface registration, application lifetime and platform integration. For site privacy, provide `lorica_config.h` declaring `inline constexpr char kSettings[]` in `lorica::privacy` with the registered profile dictionary name. Keep that name stable across upgrades.

## Fingerprint protection

Call `lorica_webgl_startup` before launching any renderer. Report document, frame and worker coverage honestly. The first result is frozen for the process lifetime. Enforce it consistently for extension enumeration and lookup, including OffscreenCanvas. This browser-wide omission of WebGL debug information needs no site identifier.

For site-scoped surfaces, create one [Session](src/fingerprint.rs) per live browser profile and a separate session for each private lifetime. Drop it on close and create a fresh one on restart. If fresh entropy is unavailable, report the scoped protection as unavailable. Never persist or log key material.

Pass a trusted storage partition identity and the canonical top-level origin with a trailing slash. Subframes and workers inherit their owner's context. Decline an ambiguous or shared owner. The SDK scopes by session, mode, partition, scheme, registrable site and surface. It returns no scope when off, exempt or incompletely supported. The opaque scope is the foundation for future transforms. This version does not change pixels, audio samples or GPU values.

## Source and license

The integration package adapts Quiddance's Apache-2.0 browser integration into reusable components. See [NOTICE](NOTICE). Browser APIs, filter data and their terms remain separate. The SDK contains no bundled filter lists, private signing keys or browser profile data.
