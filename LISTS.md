# Filter lists

Only the network subset of Adblock Plus style lists is evaluated. Choose the same set of source IDs for the publisher and the host. A custom source can use its own unique alphanumeric or hyphenated ID, category and minimum accepted line count.

| Source ID | Upstream | Category | Suggested use |
| --- | --- | --- | --- |
| easylist | [EasyList](https://easylist.to/easylist/easylist.txt) | Ads | Base |
| easyprivacy | [EasyPrivacy](https://easylist.to/easylist/easyprivacy.txt) | Trackers | Base |
| easylist-germany | [EasyList Germany](https://easylist.to/easylistgermany/easylistgermany.txt) | Ads | Optional regional supplement |
| easylist-cookie | [EasyList Cookie](https://secure.fanboy.co.nz/fanboy-cookiemonster.txt) | Ads | Optional notice filtering |
| fanboy-annoyance | [Fanboy’s Annoyance List](https://secure.fanboy.co.nz/fanboy-annoyance.txt) | Ads | Optional broader cleanup, already includes cookie rules |

The optional sources have a minimal parser sanity check. Set a representative floor and run task-specific fixtures before enabling any pack. A network match cannot guarantee that a banner disappears or that the page remains usable. Enabling a list never signals consent.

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
