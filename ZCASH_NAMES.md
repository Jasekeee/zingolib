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
$ zingo-cli --chain testnet names resolve almatymeetup.zec
{
  "name": "almatymeetup",
  "address": "utest1ht8rwfa5jrac5j3yth40n64wlfhm45xnyxhnfgtxv2a6cz2yd3k0cpsupj83qael3zhm7avqtjcrrxkcm378p6xfd5jqav2hzs9d67sc",
  "txid": "97de0167b6a57471a73c8d2330143183e62cd6133d0a29d0d985ebcbb391042a",
  "height": 4756701,
  "last_action": "claim",
  "verified_at_height": 4763159,
  "freshness": "live",
  "resolver": "the resolver's list (fetched over Nym) agrees",
  "warnings": []
}

$ zingo-cli --chain testnet send nobodyhere.zec 1000
Error: REFUSED: nobodyhere is not registered (verified up to block 4763162)

$ zingo-cli --chain testnet send wizsimtest9b 1000
WARNING: wizsimtest9b looks like wizsimtest9, a different name bound to utest1w2u5gu5gvmzyx…, claimed earlier
Error: REFUSED: wizsimtest9b looks like wizsimtest9, which was claimed earlier and is bound elsewhere. If you mean wizsimtest9b, send to its address directly.

$ zingo-cli --chain testnet send a1matymeetup 1000
Error: REFUSED: a1matymeetup is not registered (verified up to block 4763163); did you mean almatymeetup?
```

A real payment by name on testnet: txid
`fe5e909d0524dc1e9cf7ced1ac444e60cd60491e13359bd0b4d30289b24a5467`
(sent through the mixnet; details in the parent repository's README).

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
