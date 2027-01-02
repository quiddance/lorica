# Browser qualification

## Corpus v1

Use Rust 1.96, Node with playwright-core available to require(), and two
local Chromium Headless Shell binaries. Set CHROMIUM_HEADLESS_SHELL and
REFERENCE_CHROMIUM to their absolute paths. Run from the repository root.

```sh
cargo test --locked --manifest-path sdk/Cargo.toml --test qualification
cargo test --locked --manifest-path sdk/Cargo.toml --test qualification -- --ignored --nocapture
```

The [Rust host](tests/qualification.rs) computes tracker decisions and navigation
targets for fixed synthetic inputs. The [browser adapter](tests/qualification.cjs)
runs three fresh headless contexts and intercepts page traffic locally. Require
the keyboard-operated shopping cart, accessible names, editor round trip,
checkout and OAuth link preservation, form input, offline audio, repeated
canvas read consistency, cold cache miss and warm Cache Storage hit in every run.
The protected run must remove only the test click identifier and stop delivery
of the fixture tracker. The reference uses the same disabled adapter as the
control on a second engine version.

| Run on 2 January 2027 | Chromium version | Compatibility | Tracker deliveries | Click ID removed |
|---|---|---|---:|---|
| Off | 160.0.8195.19 | Pass | 1 | No |
| On | 160.0.8195.19 | Pass | 0 | Yes |
| Reference | 158.0.8127.18 | Pass | 1 | No |

Measured on macOS arm64 with 128 GiB RAM. Separately, the Rust synthetic
canvas output was stable within a scope and differed across sites, new
sessions and simulated VPN partitions. Exceptions and missing worker support
preserved baseline output. Only aggregate results leave the fixture.

These checks exercise the SDK and a synthetic adapter. They do not prove
general unlinkability, native canvas coverage, real payment or identity
provider compatibility, screen reader behavior or actual tunnel isolation.
Aven integration owns those checks. Keep them out of release claims until
verified. Never collect raw fingerprints, page histories or screenshots here.

Quiddance, Apache-2.0. LOR-43, independently authored against Lorica 360bb15.

## Upgrade gate v1

Run the same commands as the Linux, Windows and macOS jobs with Rust 1.96.

```sh
cargo build --manifest-path sdk/Cargo.toml --locked --example probe
python3 sdk/tests/upgrade.py
```

The [standalone embedder](examples/probe.rs) installs 512 synthetic rules with
no browser dependencies. The [external caller](tests/upgrade.py) resolves all
functions declared in the reviewed header. It rejects header drift, missing
symbols, mismatched package versions and duplicate core or SDK instances in
Cargo's graph. Review ABI and policy changes before updating the recorded
header digest or versions. The digest is a review trigger, not an ABI proof.
Ad and tracker combinations, disabled operation, malformed buffers, canvas
readback and a signed local update are exercised in the same process. Separate
feature and no-default suites still run. Each probe has a 30-second timeout.

| Debug measurement | macOS arm64 baseline | CI ceiling |
|---|---:|---:|
| First process library load and install | 515 ms | 3,000 ms |
| Load and install | 2.79 ms | 100 ms |
| Per network check including FFI, 2,000 requests | 16.7 µs | 180 µs |
| Peak resident working set including Python | 18.55 MiB | 150 MiB |
| 64 × 64 canvas transform, 21 frames | 0.306 ms | 6 ms |
| CPU for 10,000 disabled calls | 2.73 ms | 80 ms |
| Synthetic signing, verification, cache and activation | 6.99 ms | 180 ms |

Measurements are medians of three fresh processes except the first load.
Baselines were measured on a 128 GiB Mac on 2 January 2027. Ceilings allow
for runner speed, security scanning, filesystem and CPU clock granularity.
They catch gross regressions. Rebaseline with reviewed runs on all three
systems before tightening. The CPU and canvas timings include Python and FFI overhead.
The Aven platform owners must measure physical battery drain, native frame
pacing, production list scale and cold browser startup on target hardware.
Mobile adapters have no CI host here and require separate owner qualification.

Quiddance, Apache-2.0. LOR-44, Lorica fe8a7ad and its public SDK header.

## Opt-in rollout and withdrawal

Keep new capabilities off by default. Enable a capability only on explicit
request, with every required hook present and tested on that engine revision.
The host must report what the current session actually enforces. Never ship
or change defaults based on the SDK checks alone. Require separate approval
and reviewed normal, private, cache, proxy, tunnel and recovery results for
each affected engine. Hold a capability on any unexplained difference.

| Capability | Evidence required before use | User limit and recovery |
|---|---|---|
| Link pings | Isolated document world, trusted activation, approved origin and live tracker policy | Other tracking channels remain. Exempt the site or remove the binding on disable. |
| Local replacements | Confirmed blocked request, matching destination, initiator, type and asset digest | Repairs can change site behavior. Revoke the grant and reload. Never fetch a fallback. |
| Procedural hiding | Eligible light DOM, bounded scan, isolated reversible layer and teardown | Shadow content stays untouched. Reveal, exempt or clear the layer on disable. |
| User sources | Explicit source, private storage, effective site policy and safe direct transport for subscriptions | Only domain blocks. Disable the source or reject a bad update and keep the last valid rules. |
| Embedded storage | Separate memory-only store across cookies, workers, DOM and cache with native grants | Login may need explicit access. Revoke only the affected pair. Never clear first-party storage. |
| Temporary hops | Trusted automatic classification, complete storage isolation and live handoff | Preserve deliberate interaction. Stop creating chains on disable. Never replay a flow. |
| Extended links | Verified GET user link, exact permission checks on every URL, normal browser checks and direct-commit retry | A link may break. Exempt a site or open the original once. The original can restore tracking. |
| Early DNS aliases | Resolver metadata and cancellation before send on the exact route and hop | Without the hook, report only response suppression. Exempt the site or stop alias checks. |

### Browser qualification boundaries

| Browser and engine | Eligible for isolated qualification | Hold |
|---|---|---|
| Aven macOS Chromium | Existing host adapters and explicit extended links with a rebuilt matched pair | Native landing/retry, route timing and all new storage or document hooks pending host verification |
| Aven Windows Chromium | Existing filtering and installed bindings only | Native extended navigation and all capabilities lacking matched adapters |
| Aven Linux Chromium | Only hooks demonstrated by the active Linux client | No inference from Windows, macOS or SDK CI |
| Other embedders including WebKit | Independent Rust host checks only | No browser capability until that embedder supplies evidence |

The optional Chromium Prepare callback selects reviewed packaged click names
and up to two known wrappers. A null entry point preserves legacy behavior.
Pass the extended symbol only after explicit opt-in. Site checks run on the
source, every wrapper and both the original and cleaned destinations.
No feed or signing key is supplied by this switch. Remove the opt-in and
restart to return to the single-wrapper implementation.

### Recovery rehearsal

1. Run the [upgrade probe](tests/upgrade.py) with default features. Run the
   [link tests](tests/link_rules.rs) with and without default SDK features. Check opt-in, intermediate exceptions,
   removal, absent callbacks, one-shot retry and rollback without lowering the
   accepted revision floor.
2. Run the [update tests](../tests/updates.rs) with all core features. Truncation,
   interrupted or corrupt cache writes and conflicting revisions must preserve
   a verified snapshot or the packaged fallback. Reissue withdrawn feed rules at
   a higher revision. Never disable signature checks.
3. Run the SDK tests for replacements, scriptlets, storage and subscriptions.
   Exercise immediate revocation, missing host capabilities, removal and offline
   recovery. Check that no unrelated store is removed or script injected.
4. Stop the candidate and rebuild the previous reviewed SDK, headers and client
   as a matched unit in isolation. Re-run its host, navigation and update tests.
   Keep new caches and user-source records separate. Never swap a live library
   or pair the new client with missing symbols from an older runtime.

Quiddance, Apache-2.0. LOR-45, 2 January 2027. Based on Lorica dea3f3d, the
existing host adapters and [Aven's recorded integration](https://github.com/quiddance/aven/blob/82dc9e35/docs/SITE_FEATURES.md).

The isolated macOS arm64 rehearsal ran the current SDK suites and probe,
then built Aven's previous Lorica revision 144896f and passed five host, six
navigation and five update tests. This was an SDK downgrade with synthetic
caches. It did not roll back an installed app or test native engine behavior.
