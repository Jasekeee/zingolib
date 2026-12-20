# Zcash Names checked against the chain (fork notes)

This branch (`zns-verified-names`) adds Zcash Names to zingolib and
zingo-cli. The wallet does not trust the name server: it rebuilds the ZNS
registry from the chain with the registry's pinned viewing key and refuses
to send when anything disagrees. It is part of
[zns-verified-names](https://github.com/Jasekeee/zns-verified-names), which
holds the `zns-verifier` crate this branch depends on.

## Commits

Each commit is one reviewable change on top of upstream `dev` (`0fe604c`).

| Commit | What |
|---|---|
| `feat(netutils): NetworkAccess::post through a fresh Nym exit` | `NetworkAccess::post` shares the HTTPS-only, mixnet-only routing of `get`. Offline test plus a live test that POSTs a JSON-RPC call through Nym. |
| `feat(zingolib, cli): Zcash Names checked against the chain` | Feature `zns`: `LightClient::resolve_name`, `reverse_lookup`, `names_for_addresses`; CLI `names sync / resolve / whois / history`; `send` and `quicksend` accept a name and refuse on any disagreement. |
| `feat(zingolib, cli): lookalike names and an offline name cache` | Warns on confusable names, refuses a name when a lookalike bound elsewhere was claimed earlier, answers from a cache of at most 24 h when the registry sync fails. |
| `chore(cli, zingolib): changelog lines ...` | CHANGELOG entries; JSON builders reworked so `dupes-gate` passes. |

## What the user sees

```text
$ zingo-cli --chain testnet names resolve amsterdam.zec
{
  "name": "amsterdam",
  "address": "utest15wkva8zqqqhw869u6twg3kkwuqx28q70w3al6zln3unmmnz6t9plxnnphl7h2ypdlyz6xvz7d5y9xqzxvaltczmqajhs6kcstrm9qz50jkt8xf2vsc9th0tzmpmdzg7cy0vggmsxuntjszzvuwjgcdlpgp3r7ey3sg6hhwdp2xtsauzner8gzp69phy53pez5027582adqtpuv3vty7",
  "txid": "aedb4598cdf5323a42c717be19520be57726ee41c24605f4dc2e6872891ce77e",
  "height": 4619166,
  "last_action": "claim",
  "verified_at_height": 4764790,
  "freshness": "live",
  "resolver": "the resolver's list (fetched over Nym) agrees",
  "warnings": []
}

$ zingo-cli --chain testnet send nobodyhere.zec 1000
Error: REFUSED: nobodyhere is not registered (verified up to block 4764794)

$ zingo-cli --chain testnet send wizsimtest9b 1000
WARNING: wizsimtest9b looks like wizsimtest9, a different name bound to utest1w2u5gu5gvmzyx…, claimed earlier
Error: REFUSED: wizsimtest9b looks like wizsimtest9, which was claimed earlier and is bound elsewhere. If you mean wizsimtest9b, send to its address directly.

$ zingo-cli --chain testnet send amsterdarn 1000
Error: REFUSED: amsterdarn is not registered (verified up to block 4764786); did you mean amsterdam?
```

Real payments by name on testnet, both sent through the mixnet (details in
the parent repository's README):
`0c6cc10237798d6ec2bfab260bc505cd307b8c5caf2cc5ad925ff5fe0028a724` to
`amsterdam.zec` and
`fe5e909d0524dc1e9cf7ced1ac444e60cd60491e13359bd0b4d30289b24a5467` to
`almatymeetup.zec`.

## Privacy

- The name being looked up is never sent anywhere. The resolver's whole
  list is fetched with `NetworkAccess::post`, through a fresh Nym exit, only
  when the mixnet is on. With the mixnet off, the resolver is not consulted
  and the chain answer stands alone.
- The registry is synced from lightwalletd directly, like the wallet's own
  sync. Routing that sync through Nym is future work.

## Checks run on this branch

- `cargo test -p zingolib-cli --lib`: 232 passed.
- `cargo test -p zingolib --features zns names`: 3 passed.
- `cargo clippy` for zingolib (features `zns`, `nym`) and zingolib-cli: clean.
- `dupes-gate`: 0 exact groups, 16 near groups (the ceiling).
- `complexity-gate --base 0fe604c`: passes.

## Before this could be a PR upstream

- `zns-verifier` is a path dependency (`../../../zns-verifier`, the parent
  repository). It would need to be published as a crate first.
- AGENTS.md asks for a linked issue per PR; none is open yet.
- The live Nym tests depend on the public mixnet and can time out.

## AI disclosure

Written with Claude Code (Claude Opus 5.5) and reviewed by the author; each
commit says so.
