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

## Local scriptlets

The Rust SDK exports [`scriptlets`](../src/scriptlets.rs). The default catalog is empty. A host may register up to 128 static rules for exact canonical HTTPS DNS origins, including the trailing slash and any non-default port. A malformed origin rejects the entire catalog. Exclusions override every matching permission, independent of order. Duplicate rules coalesce. No remote rules, page text, selectors, URLs or user scripts enter executable source.

```rust
use lorica_sdk::scriptlets::{Action, Catalog, Rule, Target};

let catalog = Catalog::new(&[Rule {
    origin: "https://news.test/",
    action: Action::SuppressPings(Target::Anchor),
}]).expect("reviewed local rules");
```

1. Own a `Binding` per committed document. Supply the engine’s unique nonzero document token, not a tab or frame ID. After commit and on activation, read the current token, effective security origin and tracker policy from the engine. Reject opaque, speculative, sandboxed or error contexts. Set `active_top_level` only for the active primary top-level HTTPS document and `trackers` only if protection is effective after exceptions and temporary repairs.
2. Call `binding.apply(&catalog, live, run_isolated)` on the document sequence. Run the supplied static source immediately in a dedicated, unprivileged isolated world associated with that exact document. Return true only after successful execution. Never queue the source for a different document, relax page CSP or use a page or extension world. A host without isolation must leave the feature disabled.
3. Reapply on policy change or restoration from history. To disable, apply the empty catalog while the world is still available. A failed removal can be retried. Drop the binding on document replacement. A clean document with no matching grants receives no code.

### Link pings v1

[Local source](../src/link_pings.js) · [Rust host tests](tests/scriptlets.rs) · [Chromium fixture](tests/link_pings.cjs)

On a trusted primary click or middle-button auxiliary click, the listener temporarily removes the HTML `ping` attribute from a permitted anchor or image-map area. It leaves the destination and default click action intact. It restores the attribute on the next timer task if still absent on the same document. It removes listeners on trusted page hide or explicit rollback. Reapplying the same selection is idempotent.

The handler checks up to 32 elements in the ancestor chain, skips values over 4,096 UTF-16 code units and holds at most one pending restoration. It never scans the page. Concurrent activations, shadow boundaries, browser menu actions, script requests, page handlers that replace attributes, and other tracking mechanisms may still send traffic. The temporary attribute change is observable. An absent attribute cannot distinguish an intentional removal by page code during this interval. Treat this as a limited compatibility aid.

**Provenance and rollback.** Quiddance authored the registry, link-pings v1 and synthetic fixture under Apache-2.0 on 2 January 2027 for QUI-714, based on the maintainer’s SDK-only request and Lorica `01dc51f`. No external executable sources or new runtime dependencies. Remove the grant if the change interferes with navigation or page state. The test uses only intercepted test origins. It checks actual audit POSTs, destination fragments, disable, replacement links, frame isolation, script restrictions and reload. It does not qualify a consumer browser or enable protection for any site.

Run the optional browser test with Node, `playwright-core` available to Node and a matching disposable Chromium Headless Shell. Set `CHROMIUM_HEADLESS_SHELL` to select an explicit executable.

```sh
cargo test --manifest-path sdk/Cargo.toml --locked --test scriptlets
cargo test --manifest-path sdk/Cargo.toml --locked --test scriptlets local_chromium -- --ignored --nocapture
```

## Fingerprint protection

Call `lorica_webgl_startup` before launching any renderer. Report document, frame and worker coverage honestly. The first result is frozen for the process lifetime. Enforce it consistently for extension enumeration and lookup, including OffscreenCanvas. This browser-wide omission of WebGL debug information needs no site identifier.

For site-scoped surfaces, create one [Session](src/fingerprint.rs) per live browser profile and a separate session for each private lifetime. Drop it on close and create a fresh one on restart. If fresh entropy is unavailable, report the scoped protection as unavailable. Never persist or log key material.

Pass a trusted storage partition identity and the canonical top-level origin with a trailing slash. Subframes and workers inherit their owner's context. Decline an ambiguous or shared owner. The SDK scopes by session, mode, partition, scheme, registrable site and surface. It returns no scope when off, exempt or incompletely supported. Canvas and media readbacks can share a live graphics binding. The SDK derives independent audio and pixel decisions. Actual GPU capabilities and raw GPU buffers stay intact.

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

## GPU and audio readbacks

Use the [Rust media API](src/media.rs) directly or the [C ABI](chromium/lorica_sdk.h). The following hooks were developed against [Chromium 159](https://chromium.googlesource.com/chromium/src/+/d5259508ce2741a8a95a777bc5322901f84ffbf2/third_party/blink/renderer/modules/) on 2 January 2027. Build the matching headers, broker and Mojo interface together. The synchronous method now takes an audio selector. The browser resolves the owner from the caller as for canvas. No sample or adapter identifier travels over this pipe.

| Surface | Integration | Coverage |
| --- | --- | --- |
| WebGL 1 and 2 | Use `media::DiscloseRenderer` in the debug extension tracker. Call `media::ReadPixels` after native validation and the read, with the view, byte offset, framebuffer facts, dimensions and pixel-store parameters. | The optional renderer extension follows the process decision. Other extensions, masked strings, precision and limits remain native. In-bounds RGBA8 reads of the default buffer use the canvas pattern in documents and dedicated workers. Padding, skipped rows and destination offsets are respected. |
| WebGPU | Use [media::AdapterInfo](chromium/lorica_webgpu.h) for both adapter and device info construction. A null result requests native behavior. Append real subgroup configurations to either result. | When enabled, omit vendor, architecture, device, description and optional developer identity and heap details in all contexts. Preserve actual subgroup sizes, fallback status, features and limits. Do not rewrite shaders, textures, mapped buffers or compute output. |
| Offline audio | Call `media::Offline` once per completed render or chunk before resolving the promise or dispatching the event. | A single decision covers all channels. Direct and copied reads see the same samples. Later edits stay exact. Replaying or saving a processed result includes its small changes. |
| Analyser | Call `media::Analyse` after writing each float or byte result. Supply the FFT size for time data or frequency bin count for spectra. | Only the written prefix changes. Leave the live graph, user-authored buffers, microphone, permissions, routing, worklets and direct playback alone. |

Include [the transfer receipt](chromium/lorica_gl_transfer.h) in the WebGL and GLES2 client implementation translation units. Scope a receipt around the synchronous typed-array read. Report each successful copy through `Transfer::Copied` after the native copy. Supply the receipt's completion result and native storage format to the adapter. A failed, incomplete or uninstrumented backend gets no adjustment. This does not consume GL errors.

Do not pass shared, uninitialized or concurrently mutable memory into the FFI. The Blink adapter copies one active pixel row or the written analyser prefix into private storage for Rust, since even non-shared JavaScript views can alias live audio data. Reject unsupported or failed reads at the engine boundary. The WebGL hook skips user framebuffers, out-of-bounds rectangles, shared views, non-RGBA8 formats and pixel-pack buffer transfers. General GPU memory can represent arbitrary application data. These other paths, real capability differences, timing and direct worklet samples can still distinguish devices. There is no scoped adjustment for shared or service workers or unavailable bindings.

Use `BrowserSession::audio_pattern` with one consistent binding type across equivalent audio APIs. The Chromium adapter uses the live graphics binding. Zero choices preserve native output. Never log or persist choices. Float rounding changes at most 12 representable steps within a 16-value group, preserving zero, ±1, subnormals and non-finite values. Byte pairs differ by at most one, with silence and endpoints preserved. Identical samples round identically independent of offset. As with canvas, known inputs can reveal a repeatable per-site pattern within the session. The synchronous lookup adds a browser round trip to each eligible call, including frequent analyser reads.

Compile [the transfer test](tests/transfer.cc) with C++20, threading support and include paths to the Chromium source root and `third_party/angle/include`. Run `cargo test --locked --test media` and `cargo run --locked --release --example media` in this directory. The example measures only local processing and signal error. Run [the synthetic browser fixture](tests/media.js) on a trustworthy loopback origin for WebGPU and on a bound test site for GL and audio. Compare results in memory across frames and workers. Record unsupported WebGPU separately. Use an isolated browser with no user data.

## Browser signals

[Signals](src/signals.rs) takes the process-wide startup choice and engine facts. It needs no profile key or inventory. Freeze the choice before creating network contexts or renderers. Browser callbacks on other sequences can read `lorica_browser_signals_active`. Pass the same choice to every document and worker process. Disabling the feature restores native results after restart. Changing a site filtering exception has no effect on process-wide surfaces.

Use the [C ABI](chromium/lorica_sdk.h) directly or the [Chromium helpers](chromium/lorica_signals.h). Hosts retain OS permissions, layout, network transport and device selection.

- Check named **installed** fonts on lookup, prewarming, availability, metrics and CSS local sources. Allow only common names that actually exist. Resolve author-supplied web fonts first. Preserve generic families, script fallback, user defaults and explicitly authorized local font enumeration. Different fallback fonts can still produce different metrics.
- Apply `Languages` to the engine’s comma-separated preference list after private-mode restrictions and before adding quality weights. Use it for ordinary and speculative requests, variant selection and renderer preferences including workers. Retain the complete first tag. Saved preferences, the formatting locale and explicit Intl arguments stay native. A formatting locale can differ from the preferred content language.
- Reduce logical processors to at most eight and cap the engine's approximate memory at 8 GiB, including client hints. For ordinary screens expose the full display as available space at zero origin and use 8 bits per color component for RGB. Compare the exposed values for change events. Preserve monochrome, actual size, scale, zoom, HDR, accessibility and detailed displays behind permission. These remaining properties can still distinguish machines.
- Filter translated device lists and change notifications after permission and output selection. Hide anonymous placeholders. Never use this filter to authorize a device. Keep the browser's grants, selected sinks and routing. Expose only its default speech voice. A site that depends on a specific local voice or on detecting a device before requesting access may need protection switched off.

Run `cargo test --locked` here. Compile [signals.cc](tests/signals.cc) as C++20 against the matching SDK and run once with no arguments and once with `enabled`. Load [signals.js](tests/signals.js) from a local test server in isolated profiles. Echo primary language, single-tag status and the optional memory hint only in memory. Use fake capture mode only with synthetic inputs, synthetic grants and a disposable loopback origin. A missing voice or memory hint is a coverage gap. The [test font](tests/square.ttf) is an original Apache-2.0 fixture built with fontTools 4.60.1. It maps A and U+E000 to one square with an 800-unit advance on a 1000-unit em. It contains no third-party glyphs.

## Other host bindings

Include [lorica_loader.inc](chromium/lorica_loader.inc) once per browser integration. Provide the matching and policy functions to `lorica::loader::Attach`. Register the factory only for managed content. Omit both DNS callbacks on engines without trusted response metadata. The same loader handles redirects, attribution, stale generations and counting on both statically and dynamically linked hosts.

The optional [Swift package](../Package.swift) provides `LoricaPreferences` for hosts with or without the native filtering engine. It owns encoding compatibility, exact-host exceptions, pack selection, Eidos list status and conservative manual clean-link behavior. The host owns storage, action dispatch and platform terminology. Run `swift test` from the repository root. The Rust SDK tests check the offline binding against the protected query parameter catalogue.

## Source and license

The integration package adapts Quiddance's Apache-2.0 browser integration into reusable components. See [NOTICE](NOTICE). Browser APIs, filter data and their terms remain separate. The SDK contains no bundled filter lists, private signing keys or browser profile data.

## Opt-in local replacements

`lorica_sdk::replacements::Catalog` starts empty. A trusted host may grant a
reviewed asset for a specific canonical HTTPS initiator origin (with trailing
slash), exact canonical HTTPS resource URL (no query or fragment) and one
blocking category. A maximum of 128 grants is accepted. Duplicate pairs,
invalid URLs, unknown versions and failed embedded payload checks reject the
whole configuration. Never derive a grant from a downloaded list or page.

Call `resolve` synchronously for the active top document, after network rules,
site exceptions and temporary repairs. Use the engine's effective initiator
and original URL, not the address bar. Set `permitted` only for eligible
no-CORS classic scripts or styles whose ordinary security checks pass.
Exclude downloads, prerenders, modules, workers, service-worker interception,
range requests and unknown facts. Preserve the original response origin, CSP,
MIME checks, mixed-content and cross-origin isolation policies. Never invent
CORS permission. Redirects, integrity metadata, non-GETs, unrelated categories
and overlapping blocks are ineligible.

For a match, fulfill locally with status 200, the supplied content type and
bytes, no-store and nosniff. Never redirect, fetch a fallback or replay this
decision on another request. A miss or delivery failure keeps the original
decision. Recheck on document or policy changes. Discard previous results and
call `revoke(id)` for a broken version, or replace the catalog with its default.
Reload to undo effects of an earlier load event.

Quiddance authored `empty-script-v1` and `empty-style-v1` (Apache-2.0) for
QUI-715 on 2 January 2027, extending Lorica 7cd8eb8. Both contain only comments.
They allow a page waiting for an optional dependency's load event to continue.
They cannot provide a missing API. Fixed SHA-256 values in
[the registry](../src/replacements.rs) detect accidental asset changes.
Retire a grant if the dependency becomes required or its load changes site
behavior. The cookie scroll and local player repairs are unchanged.

The [SDK tests](tests/replacements.rs) check matching, integrity and revocation.
Run the ignored `local_chromium` test in the replacements suite with Node,
playwright-core and CHROMIUM_HEADLESS_SHELL for intercepted loading, synthetic
sign-in navigation and audio playback. No real sign-in, streaming provider or
embedding browser is exercised.

## Opt-in procedural hiding

`lorica_sdk::procedural` is separate from the automatic stylesheets and
manual hiding layers. A trusted host compiles up to 32 category-tagged rules
per exact canonical HTTPS origin. `.card:has-text(Sponsored)` matches a literal,
case-sensitive substring of direct text. `.card:has(> .promotion)` requires an
immediate element child with that class. No regex, script, arbitrary CSS,
recursive traversal or remote action is supported. Empty and missing programs
clear the layer. On an invalid update pass None to withdraw the old program.

Keep a single Binding per committed document. Reapply with the current trusted
document token, effective origin, active top-level state, automatic hiding
preference and effective categories after exceptions. Refresh on history
restoration, SPA navigation, relevant light-DOM changes and rule replacement.
Coalesce page changes and exclude our own writes. Disable with None before
teardown. Stale callbacks must never touch the new document.

Implement Adapter on the document sequence. Supply a complete, bounded view of
eligible candidates, including already hidden matches. Do not collect an
unbounded DOM snapshot before calling Lorica. Cap the host's traversal and
candidate discovery as well as its queue. Report overflow instead of truncating
or scanning additional batches. Exclude document roots, modal elements and
their ancestors, shadow trees and hosts, frames and privileged content. Skip
incomplete facts. Limit direct text to 512 UTF-8 bytes, class attributes to
128 bytes and immediate child classes to 16 entries. Keep indices stable during
one call. Atomically replace the dedicated layer with exactly the returned set
or clear on failure. Do not alter page styles, focus, modal scrolling or
consent state. Discard temporary node references on every return. Clear the
layer independently on document destruction.

At most 256 candidates and 64 hidden elements per pass. Each one-second
monotonic window permits 20 passes, 512 coalesced mutations and 8,192 rule
evaluations. Exhaustion drops partial results, clears the layer and blocks
further scans in that window. Schedule a fresh pass after a quiet second.
These are work bounds, not a wall-time guarantee for an engine adapter.

Quiddance, Apache-2.0, QUI-716, 2 January 2027. Built from Lorica 9299031's
simple class grammar and the SDK-only requirements. The optional
[Chromium fixture](tests/procedural.cjs) passes synthetic DOM facts to
[the Rust binding](tests/procedural.rs) and checks layer replacement, scrolling
appends, history, modal and shadow exclusions and exhaustion. Its positional
selectors are for that controlled fixture only.

## User filters

The Rust SDK exports [subscriptions](../src/subscriptions.rs). Keep one empty-by-default
`Filters` per profile. Only explicit user actions may add or change a source. Keep these
records out of the signed feed, bundled snapshots, pack selection, cosmetics, response
replacements and scriptlet registry. A user subscription is unverified even over HTTPS.

* Use `local` or `subscribe` with a slot from 1 through 8 and a user-selected category.
  Reusing a slot edits it and preserves its switch. A new endpoint or subscription category
  starts pending without the old rules. Duplicate URLs and identical domain sets in
  the same category are rejected. Use `enable` to pause or resume and `remove` to forget.
* Accept only UTF-8 lines like `||ads.example.com^` (that DNS name and its subdomains),
  blank lines and comments starting with `!`. Require at least one rule and a registrable
  domain. No flags, allow rules, regular expressions, includes or executable actions.
  The limits per source are 128 KiB, 4,096 lines, 512 bytes per line and 2,048 distinct
  names. Invalid edits or updates leave the previous rules intact.
* Call `refresh` only on explicit request, on a worker serialized with source changes.
  Clone the current filters on that worker and publish the updated snapshot after
  the operation. Never hold the request path lock over network I/O or publish a stale
  result after disabling or removing a source. Registration, startup, official checks
  and page loads never trigger a refresh. Pass a streaming
  transport for one direct HTTPS GET. The SDK requires an exact canonical URL of up to
  1,024 bytes, a DNS host, standard port and a simple ASCII path without credentials,
  query or fragment. It rejects redirects, changed destinations, non-200 status and
  reads at most 128 KiB plus one byte from the returned body.
* The **host transport** must enforce certificate and hostname validation, reject
  redirects before following them, restrict DNS results and the actual connected peer
  to public unicast addresses before sending, and prevent rebinding. Omit cookies,
  credentials, referrers, service workers and ambient profile state. Require an
  uncompressed plain-text response, cap wire bytes and headers, enforce a short total
  timeout and report incomplete bodies as I/O errors. Leave downloads unavailable
  without these capabilities. The SDK cannot undo a request already sent by a host.
* Atomically persist `save` results in private storage, separate from verified caches.
  Delete the corresponding record on removal. On startup read at most `MAX_RECORD`
  bytes per slot (reject larger files) and call `restore` to revalidate offline.
  Protect records from changes by other origins or profiles. They contain private
  rules and subscription paths and are not authenticated by Lorica.
* After the normal network check, use `matches` only for otherwise allowed ordinary
  subresources. Pass engine-supplied canonical URLs, the live top-level policy after
  site exceptions and temporary repairs, and the same base and regional snapshots.
  Apply additional blocks only. Never use a match to grant a replacement. Only
  third-party GET images, stylesheets, scripts, fonts, media and XMLHttpRequests from
  a first-party initiator qualify. Official category exceptions still win.
* For the optional Eidos control, set `lists.details = filters.details(&official_details)`
  on each fresh snapshot. **Filter lists → List details** adds the slot, local or
  user-subscription provenance, hostname only, category, switch and update outcome.
  Keep the official summary and Update now action scoped to official lists. Source
  management and user-initiated refresh belong to the embedder.

Quiddance, Apache-2.0, QUI-717, 2 January 2027. Independent implementation using the
ticket requirements and Lorica d8ef4d5 network policy and list control. The
[SDK fixtures](tests/subscriptions.rs) exercise synthetic streams and private record
round trips. The [Eidos test](../ui/tests/controls.rs) uses the same status fixture.
Live transport, profile storage, native rendering and Aven integration remain separate.

## Third-party storage

[storage::Session](src/storage.rs) is opt-in. Own one per live profile, native
partition and regular or private session. Never reuse a session on restart.
Only call access for live cross-site embeds whose entire ancestor chain the
engine can classify. Supply canonical origins and a unique non-recycled
top-document token. The key combines the schemeful top site and exact embedded
origin. Same-site or unknown inputs are rejected. Leave first parties on their
normal engine path.

Recheck native permissions separately for each cookie, DOM store, worker and
cache operation. A block wins. Granted delegates to the native grant for that
exact context and API. Never create a grant or copy data between stores.
Partition requires a fresh memory-only native handle covering all channels,
including network and worker access. Deny if creation fails or either limit
(256 stores, 256 owners per store) is reached. Hosts without complete isolation
must keep this feature unavailable.

Validate event liveness and generation before acting. On owner logout call
forget. On trusted profile-level revocation call revoke on the affected session.
Invalidate outstanding access and revoke native grants where appropriate.
On document destruction or renderer loss
call close. Drop must invalidate all derived handles and release only the
temporary store. Never clear an origin or profile broadly. After a crash abandon
all handles and start empty.

Quiddance, 2 January 2027. QUI-718 and the QUI-423 cookie assessment informed
the policy. [Synthetic tests](tests/storage.rs) use owned Rust handles. Native
storage isolation, crash behavior and real payment and login flows remain
unverified.

## Temporary redirect storage

Use [hops::Chain](../src/hops.rs) only with complete native isolation and a
trusted classification of an unavoidable automatic tracking intermediary.
Keep this experiment off by default. A fresh partition can disrupt stateful
redirects. Leave known authentication, checkout, download, history, retry,
body-bearing and user-directed flows on the native path throughout the chain.

Create one chain per live navigation with its globally unique token and original
source. Never carry a chain to a new tab or profile. Before each outgoing hop,
supply the real method, consecutive ordinal starting at one and canonical URL.
Set automatic_tracker only for a confirmed eligible top-level hop after all
site exceptions. Use a new memory-only native store for every temporary route.
Keep ordinary destination sessions intact. Native ends the experiment for the
rest of that navigation. Ignore stale callbacks without initiating a request.
The SDK holds at most one handle and accepts at most eight temporary hops.

Before advancing, quiesce previous access. On deliberate interaction or an
unexpected authentication transition call retain for the active token and
ordinal. Hand the isolated handle to that document for its remaining lifetime.
Never copy it into a regular store or replay the request. Drop the chain on
completion, timeout, tab destruction or cancellation. Dropping a temporary
handle must invalidate derived access and release only its memory. Do not
restore this state after a crash.

Quiddance, 2 January 2027. LOR-40 (QUI-719), QUI-424 and Lorica 62e35a5
navigation policy. [Synthetic chains](tests/hops.rs) exercise ownership and
routing. Native browser storage, cross-window navigation and live authentication
remain unverified.

## Signed link rules

[link_rules::Catalog](../src/link_rules.rs) is a separate opt-in Rust catalog.
Existing navigation and native bindings keep their packaged behavior. Pin a
dedicated Ed25519 key. Accept at most 4,096 bytes including a 64-byte detached
signature over exact JSON bytes. Example unsigned payload

```json
{"schema":"lorica-links-v1","revision":1,"issued_at":1800000000,"clicks":["wbraid","gbraid"],"depth":2}
```

Use trusted Unix seconds. The list updater's age and future-skew limits apply.
Only reviewed literal identifiers are selectable. Rules can enable one or two
levels of the existing HTTPS wrappers, with one decode per level. They cannot
add hosts, executable rules or new destinations. Invalid, stale or conflicting
updates leave active rules intact. Keep the highest accepted revision in private
storage across restarts. Rollback restores the preceding in-memory catalog once.
Restart uses the built-in baseline until a newer signed revision arrives.

Call plan only on eligible new user GET links with no body. Check source, every
wrapper and destination against live host policy locally. Keep the original
bytes when no plan is returned. Skip links known to be signed by the application
even if their field names are unfamiliar. The SDK performs no network probes.
Keep one plan per navigation and never log it. On a trusted retry pass the live
token, committed URL and landing state. Require a successful direct main-frame
commit with no further redirects, loading or pending entry. Invalidate on redirects,
errors or replacement. Recheck normal navigation security and open the returned
original once with cleanup disabled. Drop on navigation away or tab close.

Quiddance, 2 January 2027. LOR-41, Lorica 507e37b navigation and update policy.
[Offline tests](tests/link_rules.rs) use a synthetic signing key and synthetic
URLs. Distribution, production signing and browser retry integration remain
outside this SDK change.

## Early DNS alias decisions

[aliases::Request](src/aliases.rs) is an opt-in Rust hook. Keep the existing
response-only bindings classified separately. Run ordinary filtering first.
Pass the same base and regional snapshots and effective ad and tracker policy
after site exceptions and pauses. Cookie-banner eligibility alone must never
enable ad matches. Use the ad gate for network blocking, excluding notices.
Only use BeforeSend at a synchronous enforcement point that can still cancel
the original hop before any request bytes leave. If the engine already sent
the request, use ResponseOnly. Suppressing delivery cannot prevent contact.

Supply fresh browser-owned scope generations at resolution and at enforcement.
Rotate the hop on every retry and redirect. Scope includes profile, private
session, network partition, effective route, resolver and policy. Rotate policy
on document replacement, list or preference changes. Rotate the effective route
on proxy or Space VPN changes, including reconnects. Never infer aliases from
headers, a page, another connection or a separate lookup. Only pass the exact
hop's canonical URL and engine-supplied DNS names including the requested host.
Use a monotonic expiry no later than the resolver's validity deadline.

DNS cache hits require validated provenance for the same current network
context. A cached HTTP response, worker response or prefetch is ineligible.
Supply no answer if a route hides the target's resolution or metadata is absent.
Unavailable and NoBlock leave ordinary policy intact. Enforce only the returned
categories for this hop and never persist, replay or log alias data.

Quiddance, 2 January 2027. LOR-42 builds on LOR-21 and Lorica de4738b's
AliasRequest and response provenance checks. The [fixture](tests/aliases.rs)
counts contacts to an isolated loopback TCP listener under simulated regular,
private, DNS-cache, redirect, proxy and Space VPN contexts. It does not establish
native hook timing, actual proxy or tunnel routing, or resolver behavior.

See [browser qualification](QUALIFICATION.md) for reproducible checks and measured limits.
