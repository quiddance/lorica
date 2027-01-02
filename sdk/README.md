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

Pass a trusted storage partition identity and the canonical top-level origin with a trailing slash. Subframes and workers inherit their owner's context. Decline an ambiguous or shared owner. The SDK scopes by session, mode, partition, scheme, registrable site and surface. It returns no scope when off, exempt or incompletely supported. Canvas readbacks use a live graphics binding. The SDK leaves audio, GPU capabilities and direct GPU buffers alone.

## Browser session integration

[BrowserSession](src/fingerprint.rs) owns all derived graphics keys on the browser sequence. Open one session per browser context. Use a fresh owner when a private group reopens, even if the engine recycles the context. Use the [C ABI](chromium/lorica_sdk.h) from a single sequence. A nonzero binding is a process-local handle. It conveys no secret, cannot be reused across sessions and must stay in the browser. Retire it on document replacement, navigation away, renderer loss or partition change. Close the owner at the end of the private lifetime, before deferred profile destruction. A session close also revokes outstanding bindings.

For Chromium, include [lorica_fingerprint.inc](chromium/lorica_fingerprint.inc) in one browser translation unit with the matching headers. After a positive startup decision, attach `Tab` to each managed WebContents. Supply a callback for a stable nonempty host partition label. Use a constant only if the browser has no extra partitioning. Call `PartitionChanged` after a move. The adapter adds the storage configuration including blob fallback, binds the active outermost HTTP(S) origin and validates live frames against that document. Dedicated workers inherit through their creator chain. The worker observer resolves existing descendants even when they arrive before the parent. Shared workers, service workers, inactive documents, missing owners and ambiguous contexts have no site binding. The process-wide WebGL omission still applies independently.

Call `Owner::BeginPrivate` before creating private tabs and `Owner::Close` at final close. Ordinary context destruction releases the session automatically. Never serialize a binding or return one to script. Optional observation callbacks are for isolated testing only.

## Canvas readbacks

Resolve a live browser-owned graphics binding with [BrowserSession::canvas_pattern](src/fingerprint.rs) or `lorica_canvas_choices`. A zero result means that the host should preserve the original behavior. Never accept a site or partition from page script. The returned rounding choices are observable output decisions. Treat them as transient site data and keep them out of telemetry, storage, logs and script APIs. Session keys and handles stay in the browser.

Use [CanvasPattern::apply](src/canvas.rs) or `lorica_canvas_read` only on a private output buffer after the engine has checked permissions, origin cleanliness and bounds. Supply unpremultiplied RGBA8, BGRA8 or native-endian RGBA F16 or F32 pixels with a byte stride. The transformation groups nearby colors, selects at most one interior color channel and rounds it within a pair. The grouping is independent of position, row layout and crop. Each eligible 8-bit channel moves by at most one step. Repeated reads of the same pixels are stable. Only opaque pixels are eligible. Preserving translucent pixels avoids drift when converting through premultiplied surfaces. Full-range endpoints, negative, extended-range and non-finite colors stay intact. This offers no guarantee that a canvas cannot be identified. A known input can reveal the 64 rounding choices within a site and session, including in a saved image. The pattern changes across sites and sessions.

The optional Chromium integration uses three pieces.

1. Generate the [Mojo interface](chromium/lorica_canvas.mojom) and include [the broker](chromium/lorica_canvas_broker.inc) after its header in the frame and dedicated worker binder translation unit. Bind each request to the calling document or worker. Register `lorica.mojom.CanvasReadback` in Chromium’s `kSyncMethodInterfaces` so that activation never waits for a synchronous read to finish while deferring its binder. In an embedder with these hooks, include `lorica_canvas_broker.h` and call `lorica::fingerprint::InstallCanvasResolver(&lorica::fingerprint::Tab::CanvasChoices)` on the browser sequence before attaching protected tabs. Embedders using only the session adapter can omit the entire broker.
2. Compile [the Blink adapter](chromium/lorica_blink.inc) in core with the generated header, the matching SDK library and the host’s startup capability predicate `lorica::canvas::CanvasEnabled()`. Supply a positive decision only with frame and worker wiring. The broker resolves the active binding synchronously for every protected read, including after a Space or partition move. Pixels stay renderer-local. No transform runs for unavailable contexts, detached documents or absent owners.
3. Call `Read` after a successful 2D pixel read and `Export` on the immutable snapshot before URL or blob encoding, including OffscreenCanvas. Preserve native failures and exceptions. Export uses a separate raster so that an asynchronous encoder never changes a displayed surface. Drawing, printing, direct GPU reads, video frames and raw image decoders are outside this hook.

[SDK tests](tests/canvas.rs) exercise layout, crops, redraws, disabled operation and fidelity. [The reusable browser fixture](tests/canvas.js) exercises regular and worker canvases, asynchronous snapshots, a large photo adjustment, chart and pen drawing, and origin taint. Use only synthetic data and compare outputs locally.

## Other host bindings

Include [lorica_loader.inc](chromium/lorica_loader.inc) once per browser integration. Provide the matching and policy functions to `lorica::loader::Attach`. Register the factory only for managed content. Omit both DNS callbacks on engines without trusted response metadata. The same loader handles redirects, attribution, stale generations and counting on both statically and dynamically linked hosts.

The optional [Swift package](../Package.swift) provides `LoricaPreferences` for hosts with or without the native filtering engine. It owns encoding compatibility, exact-host exceptions, pack selection, Eidos list status and conservative manual clean-link behavior. The host owns storage, action dispatch and platform terminology. Run `swift test` from the repository root. The Rust SDK tests check the offline binding against the protected query parameter catalogue.

## Source and license

The integration package adapts Quiddance's Apache-2.0 browser integration into reusable components. See [NOTICE](NOTICE). Browser APIs, filter data and their terms remain separate. The SDK contains no bundled filter lists, private signing keys or browser profile data.
