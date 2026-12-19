//! Zcash Names checked against the chain.
//!
//! The answer comes from a registry the wallet rebuilds from the chain with
//! the pinned ZNS registry viewing key (`zns-verifier`). A resolver is only a
//! cross-check: its whole list is fetched through a Nym exit, so it learns
//! neither the wallet's IP nor the name looked up, and any disagreement
//! refuses the name.

use std::path::PathBuf;
use std::time::Duration;

use crate::config::ChainType;
use http::header::HeaderValue;
use hyper::body::Bytes;
use zl_netutils::NetworkAccess;
use zns_verifier::remote::{RemoteError, RemoteSnapshot, snapshot_with};
use zns_verifier::{LocalRegistry, Record, ResolveError, ZnsNetwork};

use crate::lightclient::LightClient;

const REGISTRY_SYNC_LIMIT: Duration = Duration::from_secs(900);
const OFFLINE_CACHE_LIMIT: Duration = Duration::from_secs(24 * 60 * 60);
const JSON: &str = "application/json";

/// Why the resolver was not compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolverCheck {
    /// The resolver's list matched the chain on this name.
    Agrees,
    /// Mixnet off: a resolver request would expose the wallet's IP.
    MixnetOff,
    /// The wallet is offline.
    Offline,
    /// The resolver did not answer.
    Unreachable(String),
}

/// How current the registry behind an answer is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Freshness {
    /// Synced to the chain tip for this answer.
    Live,
    /// The sync failed; the answer comes from the cache of an earlier sync.
    Cached {
        height: u32,
        age_secs: u64,
        sync_error: String,
    },
}

/// A name the chain backs.
#[derive(Debug, Clone)]
pub struct VerifiedName {
    pub record: Record,
    pub verified_at_height: u32,
    pub resolver: ResolverCheck,
    pub freshness: Freshness,
    /// Registered names confusable with this one, bound elsewhere.
    pub lookalikes: Vec<zns_verifier::similar::Lookalike>,
    /// The subset claimed before this name: a squat pattern.
    pub shadowed_by: Vec<zns_verifier::similar::Lookalike>,
}

/// Names bound to one address, each confirmed by a forward lookup.
#[derive(Debug, Clone, Default)]
pub struct ReverseLookup {
    /// Bound on chain, and the forward lookup returns this address.
    pub verified: Vec<String>,
    /// Served by the resolver for this address, without chain backing.
    pub resolver_only: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum NameError {
    #[error("Zcash Names exist on mainnet and testnet only")]
    UnsupportedChain,
    #[error("wallet directory: {0}")]
    WalletDir(String),
    #[error(transparent)]
    Registry(#[from] zns_verifier::local::LocalError),
    #[error(transparent)]
    Refused(Box<ResolveError>),
}

impl From<ResolveError> for NameError {
    fn from(refusal: ResolveError) -> Self {
        Self::Refused(Box::new(refusal))
    }
}

pub fn is_zcash_name(input: &str) -> bool {
    zns_verifier::name::normalize(input).is_ok()
}

fn deployment(chain: ChainType) -> Result<ZnsNetwork, NameError> {
    match chain {
        ChainType::Mainnet => Ok(zns_verifier::MAINNET),
        ChainType::Testnet => Ok(zns_verifier::TESTNET),
        ChainType::Regtest(_) => Err(NameError::UnsupportedChain),
    }
}

fn registry_path(dir: PathBuf, net: ZnsNetwork) -> PathBuf {
    dir.join(format!("zns-{}.sqlite", net.name))
}

/// - network call: one POST per page through a fresh Nym exit
async fn snapshot_over(access: &NetworkAccess, url: &str) -> Result<RemoteSnapshot, RemoteError> {
    let uri: http::Uri = url
        .parse()
        .map_err(|e: http::uri::InvalidUri| RemoteError::Unreachable(e.to_string()))?;
    snapshot_with(url, |body| {
        let uri = uri.clone();
        async move {
            let answer = access
                .post(uri, HeaderValue::from_static(JSON), Bytes::from(body))
                .await
                .map_err(|e| RemoteError::Unreachable(e.to_string()))?;
            if answer.status.is_success() {
                Ok(answer.body.to_vec())
            } else {
                Err(RemoteError::Unreachable(answer.status.to_string()))
            }
        }
    })
    .await
}

impl LightClient {
    /// - opens or creates `zns-<network>.sqlite` in the wallet directory
    fn name_registry(&self) -> Result<LocalRegistry, NameError> {
        let net = deployment(self.chain_type())?;
        let dir = self
            .wallet_dir()
            .map_err(|e| NameError::WalletDir(e.to_string()))?;
        Ok(LocalRegistry::open(net, registry_path(dir, net))?)
    }

    /// - network call: lightwalletd, from the registry's last height to the tip
    /// - writes the name registry
    pub async fn sync_names(&self) -> Result<zns_verifier::SyncOutcome, NameError> {
        Ok(self
            .name_registry()?
            .sync_to_tip(REGISTRY_SYNC_LIMIT)
            .await?)
    }

    /// - network call: the resolver's list through Nym, when the mixnet is on
    async fn resolver_snapshot(&self, net: ZnsNetwork) -> Result<RemoteSnapshot, ResolverCheck> {
        let access = self.network.access().ok_or(ResolverCheck::Offline)?;
        if self.nym().is_none() {
            return Err(ResolverCheck::MixnetOff);
        }
        let url = net.default_resolvers.first().copied().unwrap_or_default();
        snapshot_over(access, url)
            .await
            .map_err(|e| ResolverCheck::Unreachable(e.to_string()))
    }

    /// - network call: registry sync, and the resolver's list through Nym
    /// - writes the name registry
    pub async fn resolve_name(&self, input: &str) -> Result<VerifiedName, NameError> {
        let registry = self.name_registry()?;
        let freshness = match registry.sync_to_tip(REGISTRY_SYNC_LIMIT).await {
            Ok(_) => Freshness::Live,
            Err(sync_error) => {
                let (height, age_secs) = registry.fresh_enough(OFFLINE_CACHE_LIMIT)?;
                Freshness::Cached {
                    height,
                    age_secs,
                    sync_error: sync_error.to_string(),
                }
            }
        };
        let snapshot = match freshness {
            Freshness::Live => self.resolver_snapshot(registry.network()).await,
            Freshness::Cached { .. } => Err(ResolverCheck::Offline),
        };
        let resolution = zns_verifier::resolve(&registry, input, snapshot.as_ref().ok())?;
        let shadowed_by = resolution
            .shadowed_by_older()
            .into_iter()
            .cloned()
            .collect();
        Ok(VerifiedName {
            verified_at_height: resolution.verified_at_height,
            resolver: snapshot.map_or_else(|why| why, |_| ResolverCheck::Agrees),
            freshness,
            shadowed_by,
            lookalikes: resolution.lookalikes,
            record: resolution.record,
        })
    }

    /// - network call: registry sync, and the resolver's list through Nym
    /// - writes the name registry
    pub async fn names_for_addresses(
        &self,
        addresses: &[String],
    ) -> Result<Vec<(String, ReverseLookup)>, NameError> {
        self.sync_names().await?;
        let registry = self.name_registry()?;
        let snapshot = self.resolver_snapshot(registry.network()).await.ok();
        addresses
            .iter()
            .map(|address| {
                reverse_lookup(&registry, address, snapshot.as_ref())
                    .map(|lookup| (address.clone(), lookup))
            })
            .collect()
    }
}

/// Every candidate is confirmed forward: the name must resolve, undisputed,
/// to `address` on chain.
fn reverse_lookup(
    registry: &LocalRegistry,
    address: &str,
    snapshot: Option<&RemoteSnapshot>,
) -> Result<ReverseLookup, NameError> {
    let mut lookup = ReverseLookup::default();
    let on_chain = registry.by_address(address)?;
    for record in &on_chain {
        if zns_verifier::resolve(registry, &record.name, snapshot)
            .is_ok_and(|r| r.record.address == address)
        {
            lookup.verified.push(record.name.clone());
        }
    }
    lookup.resolver_only = snapshot
        .into_iter()
        .flat_map(|s| s.records.iter())
        .filter(|r| r.address == address && !lookup.verified.contains(&r.name))
        .map(|r| r.name.clone())
        .collect();
    Ok(lookup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zns_verifier::remote::RemoteStatus;

    const HEIGHT: u32 = 4_762_740;
    const ALMATY: &str = "utest1ht8rwfa5jrac5j3yth40n64wlfhm45xnyxhnfgtxv2a6cz2yd3k0cpsupj83qael3zhm7avqtjcrrxkcm378p6xfd5jqav2hzs9d67sc";
    const OTHER: &str = "utest13f9c2252m6mjqc0yc4m4vhtrqupnp2edy9qj37crawasjnwyfumpajup7khnf6ycctqyhfd94vnfwwuht2l2g9hc03wr3l4d8gt3d6nx";

    fn record(name: &str, address: &str, txid_byte: &str) -> Record {
        Record {
            name: name.to_string(),
            address: address.to_string(),
            txid: txid_byte.repeat(32),
            height: HEIGHT - 1,
            last_action: "claim".to_string(),
            expires_at: "none".to_string(),
        }
    }

    fn snapshot(records: Vec<Record>) -> RemoteSnapshot {
        RemoteSnapshot {
            url: "mem://resolver".to_string(),
            status: RemoteStatus {
                synced_height: Some(u64::from(HEIGHT)),
                synced: Some(true),
                viewing_key: Some(zns_verifier::TESTNET.registry_ufvk.to_string()),
            },
            records,
        }
    }

    #[test]
    fn reverse_lookup_keeps_only_names_the_chain_confirms_forward() {
        let dir = tempfile::tempdir().expect("temp dir");
        let chain = vec![
            record("almatymeetup", ALMATY, "aa"),
            record("almatyvoter", ALMATY, "bb"),
        ];
        let registry = LocalRegistry::with_records_for_test(
            zns_verifier::TESTNET,
            &dir.path().join("r.sqlite"),
            &chain,
            HEIGHT,
        );
        let mut served = chain.clone();
        // The resolver adds a name for this address that the chain never wrote,
        // and rebinds a real one elsewhere.
        served.push(record("almatybank", ALMATY, "cc"));
        served[1].address = OTHER.to_string();
        let lookup = reverse_lookup(&registry, ALMATY, Some(&snapshot(served))).expect("lookup");
        assert_eq!(lookup.verified, vec!["almatymeetup".to_string()]);
        assert_eq!(lookup.resolver_only, vec!["almatybank".to_string()]);

        let chain_only = reverse_lookup(&registry, ALMATY, None).expect("lookup");
        assert_eq!(chain_only.verified.len(), 2);
    }

    #[test]
    fn names_and_addresses_are_told_apart() {
        assert!(is_zcash_name("alice.zec"));
        assert!(is_zcash_name("Alice"));
        assert!(!is_zcash_name("al-ice"));
    }

    #[test]
    fn mainnet_and_testnet_have_pinned_registries() {
        assert_eq!(
            deployment(ChainType::Mainnet).map(|n| n.name).ok(),
            Some("mainnet")
        );
        assert_eq!(
            deployment(ChainType::Testnet).map(|n| n.name).ok(),
            Some("testnet")
        );
    }
}
