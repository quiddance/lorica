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
