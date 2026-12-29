# Filter lists

The default build evaluates the network subset of Adblock Plus style lists. Choose the same set of source IDs for the publisher and the host. A custom source can use its own unique alphanumeric or hyphenated ID, category and minimum accepted line count.

| Source ID | Upstream | Category | Suggested use |
| --- | --- | --- | --- |
| easylist | [EasyList](https://easylist.to/easylist/easylist.txt) | Ads | Base |
| easyprivacy | [EasyPrivacy](https://easylist.to/easylist/easyprivacy.txt) | Trackers | Base |
| easylist-germany | [EasyList Germany](https://easylist.to/easylistgermany/easylistgermany.txt) | Ads | Optional regional supplement |
| easylist-italy | [EasyList Italy](https://github.com/easylist/easylistitaly) | Ads | Optional regional supplement |
| easylist-cookie | [EasyList Cookie](https://secure.fanboy.co.nz/fanboy-cookiemonster.txt) | Ads | Optional notice filtering |
| fanboy-annoyance | [Fanboy’s Annoyance List](https://secure.fanboy.co.nz/fanboy-annoyance.txt) | Ads | Optional broader cleanup, already includes cookie rules |

The optional sources have a minimal parser sanity check. Set a representative floor and run task-specific fixtures before enabling any pack. A network match cannot guarantee that a banner disappears or that the page remains usable. Enabling a list never signals consent.

## Site-specific hiding

With the `cosmetic` feature, Lorica parses bundled lists and verified updates with the same adblock 0.13.10 CSS validation support. Network minimums remain mandatory. Site rules use `##` and exceptions use `#@#`. At least one positive ASCII hostname (including punycode) or entity is required. Lorica keeps literal hostnames separate from wildcard entities. For example, `news.example.*` matches `news.example.co.uk` using the public suffix list from addr. A literal `news.example` does not. Negated names exclude matching hosts from that rule alone. Explicit unhide exceptions are shared within a category. An enabled category can still hide an element that another category allows.

Selectors are limited to 1,024 bytes before and after parsing. The initial subset skips functions, escapes, comments, declarations, scriptlets, procedural actions and unsupported scopes. The site-only API defers generic selectors. The per-category `generic_allowed` result reflects enabled categories and `$generichide` exceptions for eligible documents. It does not apply generic selectors.

### Native dynamic matching

`Snapshot::stylesheet` adds generic class and ID selectors to site rules and returns a complete user sheet for the current document. The browser indexes these selectors and automatically handles later insertions, removals and attribute edits. No element identifiers or mutation records leave the renderer. Explicit unhide rules and generic permissions are applied independently per category.

The generic subset accepts a single class or ID up to 256 bytes with an ASCII letter or underscore first and letters, digits, underscores or hyphens thereafter. Keep up to 16,384 distinct names in input order within 256 KiB, deduplicate across sources, and emit sorted groups of at most 64. One combined output budget covers the base, selected regions and then Cookie. Prefer common notice selectors present in the signed Cookie list before its long tail. A selector that is absent or excepted is never added by this ordering. Site rules have a separate 64 KiB output budget. Excess rules are omitted. List-derived declarations only hide the matched elements. Install through a native stylesheet API and retire the old sheet on changes. Do not interpolate the result into HTML.

Count input lines before deduplication with `cargo run --locked --features cosmetic --example count_selectors < list.txt`. Use a list containing at least one network rule. Counts cover cosmetic markers, including unsupported forms. Deferred counts include all generic lines before the separate stylesheet pass. They do not measure page elements.

| Local snapshot, version 202611081056 | Hide | Unhide | Deferred | Skipped |
| --- | ---: | ---: | ---: | ---: |
| EasyList | 9,413 | 329 | 13,635 | 1,389 |
| EasyPrivacy | 0 | 0 | 2 | 35 |

Measured 28 December 2026 with Rust 1.96.0 on macOS arm64 and the lockfile in this repository. Both list headers identify upstream revision `d166e4a165963d4b49e9efaee2b4e7b2c852451f`. [Synthetic tests](tests/cosmetic.rs) cover document policy and selector decisions. The optional build adds MPL 2.0 components including cssparser and selectors. Preserve upstream notices and check distribution requirements when embedding.

## Prepare a revision

From a directory containing reviewed inputs, supply a monotonically increasing revision and one file for every selected source. For example, from the repository root with the files in the current directory run

```sh
cargo run --locked --example prepare -- 1 easylist=easylist.txt easyprivacy=easyprivacy.txt > bundle.json
```

The example checks list headers, unique IDs, minimum parseable rule counts and encoded size. Verify upstream provenance, attribution, input hashes, regressions and compatibility separately. Do not sign an unchecked download.

Use a dedicated Ed25519 signer outside the client. Sign the exact UTF-8 bytes of the resulting JSON and prepend the raw 64-byte signature to those unchanged bytes. The signature covers the entire schema-1 bundle, including revision, issuance time in Unix seconds and all source IDs and list text. The wire limit is 16 MiB including the signature. Use `read_limited` when streaming the response.

New downloads can be at most 14 days old or five minutes ahead of the local clock. Repeated identical updates are harmless. To revert a bad rule set, reissue the previous inputs with a higher revision. The cache keeps two signed revisions. Its local rollback protection is limited by the highest recoverable revision. A deleted cache resets that history. Treat the cache as private application storage. Use a distinct filter, key and directory for a different feed.

## Attribution

Reviewed 28 December 2026. The EasyList authors publish [list descriptions](https://easylist.to/), [regional variants](https://easylist.to/pages/other-supplementary-filter-lists-and-easylist-variants.html) and [repository terms](https://easylist.to/pages/licence.html). The two linked Fanboy files identified CC BY 3.0 in their headers at review. Verify each upstream revision and any external inputs before redistribution. The source links do not grant distribution rights.

The network engine is [adblock 0.13.10](https://github.com/brave/adblock-rust). The catalog and update format are independent Lorica interfaces. The logo is original vector artwork for this project.

## Production base channel

[Publish lists](.github/workflows/lists.yml) checks EasyList and EasyPrivacy daily at 05:23 UTC and on manual dispatch. Both unmodified sources are attributed to The EasyList authors and distributed under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/). Release notes give the upstream version, commit, byte count and SHA-256 of each extracted UTF-8 source. The base feed contains only these two sources. Optional channels are separate.

Read at most 4096 bytes from [the signed index](https://raw.githubusercontent.com/quiddance/lorica/refs/heads/list-channel/v1.bin) and call `Updater::refresh`. Supply a callback that downloads `https://github.com/quiddance/lorica/releases/download/lists-v1-{revision}/lorica.bin` with the supplied decimal revision. Pin [the public key](feed/public.hex) in the client. Never retrieve a replacement key from the channel. Both objects have a raw 64-byte signature prefix. The index covers the schema, issuance time, revision, complete wire length and SHA-256 byte array of the bundle JSON. The bundle independently authenticates all list bytes. Their strict schemas are disjoint. Release tags are prereleases to keep code releases separate.

The job rejects unfamiliar headers, missing end sections, source ages over four days, size changes over 15% from the reviewed baseline, insufficient network rules and mismatched identity or digest. Synthetic checks cover category exceptions, advertising, analytics, first-party scripts and video requests. A rejected candidate leaves the last pointer in place. Investigate failed runs and review changed upstream format or thresholds before retrying. Monitor scheduled runs and index age, especially if repository activity lapses. GitHub may disable scheduled public workflows after 60 days of inactivity. Re-enable scheduling and dispatch manually if needed.

### Correction and key custody

Set the repository variable `LORICA_PAUSED` to `true` to pause scheduled publication during an incident. Wait for any active run to finish or cancel it. Manual dispatch stays available. Review a known-good release and dispatch the workflow on main with its decimal revision in `correction`. This rechecks the original signature, preserves the exact source texts, bypasses only the upstream age gate and issues a new sequence. Verify the public pair with `target/release/examples/verify_feed public.raw` in a scratch directory containing both downloads and the decoded 32-byte public key. Resolve the upstream issue before removing the pause variable. Never move the pointer backwards or overwrite assets.

Only the main branch may deploy through the list-production environment. Its dedicated Ed25519 PEM secret LORICA_FEED_SIGNER is supplied to the signing step alone. Protect write access to main, the environment and workflow changes. The workflow has no application signing material. For rotation, provision a fresh dedicated key, introduce a separate channel path and cache namespace, ship a reviewed client pin and retire the old channel after migration. On compromise disable publication immediately, revoke access and distribute a client update that drops the affected pin and cache. A lost private key requires rotation.


## Optional production channels

Use a dedicated `Filter::empty()` and a private cache for each selected [Pack](src/packs.rs). Pin the same publisher key. Replace `list-channel` in the base index URL with `list-{id}` and use release tags `{id}-v1-{revision}`. Require exactly one source from `Pack::source()`. Never accept a base bundle in a supplement cache. Select the specific channel for manual publication and correction. Scheduled checks run daily with independent pass or fail results.

| ID | Attribution and terms | Source format and freshness at publication | Sample wire size and verifier peak |
| --- | --- | --- | --- |
| easylist-germany | The EasyList authors, [CC BY-SA 3.0](https://easylist.to/pages/licence.html) | Unchanged ABP 1.1, daily, four days maximum | 293 kB, 7.8 MB |
| easylist-italy | The EasyList authors, [CC BY-SA 3.0](https://easylist.to/pages/licence.html) | Daily ABP 1.1 assembly of 14 sections from one Git revision. Lorica adds headers and separators. The build time is distinct from the latest rule edit. | 195 kB, 7.3 MB |
| easylist-china | [John and Li](https://github.com/easylist/easylistchina), [CC BY-SA 3.0](https://easylist.to/pages/licence.html) | Daily assembly of one source file with the format header replaced | 516 kB, 11.1 MB |
| easylist-dutch | [Famlam](https://github.com/easylist/easylistdutch), [CC BY-SA 3.0](https://easylist.to/pages/licence.html) | Daily assembly of 12 sections | 71 kB, 5.8 MB |
| easylist-portuguese | [Felippe Santos](https://github.com/easylist/easylistportuguese), [CC BY-SA 3.0](https://easylist.to/pages/licence.html) | Daily assembly of 24 sections | 77 kB, 5.8 MB |
| easylist-spanish | [Felippe Santos](https://github.com/easylist/easylistspanish), [CC BY-SA 3.0](https://easylist.to/pages/licence.html) | Daily assembly of 24 sections | 132 kB, 6.2 MB |
| easylist-cookie | [The EasyList authors and Fanboy](https://github.com/easylist/easylist), [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) per list header | Unchanged ABP 2.0, upstream expiry nine days, fourteen days maximum | 943 kB, 15.1 MB |

Samples from 29 December 2026 include the signature and the peak resident size of a separate arm64 macOS release verifier with cosmetic support. These are whole process measurements. Recheck costs when adding sources. See the [publisher](feed/publish.py) for exact source paths and validation. A failure leaves the last verified revision active. If a source is withdrawn, pause publication and remove the selection in the host. Offline caches remain usable until explicitly deselected.

Language suggestions are local. Only fetch selected lists. Distribution hosts can observe the requested list and request metadata. List text is data, separate from the Apache-licensed code. The broader annoyance list remains a custom input only.

The [affiliated catalog](https://easylist.to/pages/other-supplementary-filter-lists-and-easylist-variants.html) and [source terms](https://easylist.to/pages/licence.html) were reviewed on 29 December 2026. For the four additional assemblies, the publisher reads only named text files from a single upstream revision, verifies each against its Git tree, adds a Lorica header and section separators, and records the commit and digest. The four-day freshness check applies to assembly time. A release can contain unchanged rules. Never execute the inputs or follow include directives.

## Cookie scroll recovery

The first-party [cookie-scroll-v1](src/cosmetic/repairs.rs) replacement is a bundled Apache-2.0 stylesheet fragment owned by Lorica. Only a host-selected Cookie source and a matching, emitted notice selector can enable it. The ruleset cannot supply a declaration, URL, script or replacement ID. Only a top-level stylesheet request can resolve this ID. The optional suffix begins with `/*cookie-scroll-v1*/`. Exclude it from hidden element counts.

The browser evaluates the notice and lock conditions as the DOM changes. Release vertical overflow locks on the root or body and fixed-body locks while a supported notice is present. Leave unrelated dialogs alone. Removing the notice, pausing hiding or replacing the sheet withdraws the repair. Retire the entry if the recognized locks disappear or conflict with ordinary dialogs. No remote resource, script, click or storage write is involved. Script-driven wheel cancellation, native modal inertness and unrecognized page structures can still require disabling banner blocking and reloading.
