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
