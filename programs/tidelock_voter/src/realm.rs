//! Minimal reader for an SPL Governance `RealmV2` account: just enough to
//! check the community mint and the realm authority, without depending on
//! the spl-governance crate (and its Solana 2.x dependency tree).
//!
//! Borsh layout (spl-governance 3.x):
//! `account_type u8 | community_mint 32 | config { legacy u8, legacy u8,
//! reserved [u8; 6], min_community_weight_to_create_governance u64,
//! community_mint_max_voter_weight_source { tag u8, value u64 },
//! council_mint Option<Pubkey> } | reserved [u8; 6] | legacy u16 |
//! authority Option<Pubkey> | name String | …`

use anchor_lang::prelude::Pubkey;

/// `GovernanceAccountType::RealmV1` and `RealmV2`.
pub const REALM_V1: u8 = 1;
pub const REALM_V2: u8 = 16;

#[derive(Debug, PartialEq, Eq)]
pub struct RealmInfo {
    pub community_mint: Pubkey,
    pub council_mint: Option<Pubkey>,
    pub authority: Option<Pubkey>,
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let s = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn pubkey(&mut self) -> Option<Pubkey> {
        let b: [u8; 32] = self.take(32)?.try_into().ok()?;
        Some(Pubkey::new_from_array(b))
    }

    fn option_pubkey(&mut self) -> Option<Option<Pubkey>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(self.pubkey()?)),
            _ => None,
        }
    }
}

/// Parses a realm; `None` if the data is not a realm.
pub fn parse_realm(data: &[u8]) -> Option<RealmInfo> {
    let mut r = Reader { data, pos: 0 };
    let kind = r.u8()?;
    if kind != REALM_V1 && kind != REALM_V2 {
        return None;
    }
    let community_mint = r.pubkey()?;
    r.take(1 + 1 + 6 + 8)?; // legacy, legacy, reserved, min weight
    r.take(1 + 8)?; // max voter weight source
    let council_mint = r.option_pubkey()?;
    r.take(6 + 2)?; // reserved, legacy
    let authority = r.option_pubkey()?;
    Some(RealmInfo {
        community_mint,
        council_mint,
        authority,
    })
}

/// Serializes a realm in the same layout (tests and tooling).
pub fn encode_realm(info: &RealmInfo, name: &str) -> Vec<u8> {
    let mut v = vec![REALM_V2];
    v.extend_from_slice(info.community_mint.as_ref());
    v.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0]);
    v.extend_from_slice(&1u64.to_le_bytes());
    v.push(0);
    v.extend_from_slice(&10_000_000_000u64.to_le_bytes());
    match info.council_mint {
        Some(k) => {
            v.push(1);
            v.extend_from_slice(k.as_ref());
        }
        None => v.push(0),
    }
    v.extend_from_slice(&[0; 8]);
    match info.authority {
        Some(k) => {
            v.push(1);
            v.extend_from_slice(k.as_ref());
        }
        None => v.push(0),
    }
    v.extend_from_slice(&(name.len() as u32).to_le_bytes());
    v.extend_from_slice(name.as_bytes());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for council in [None, Some(Pubkey::new_unique())] {
            for authority in [None, Some(Pubkey::new_unique())] {
                let info = RealmInfo {
                    community_mint: Pubkey::new_unique(),
                    council_mint: council,
                    authority,
                };
                let data = encode_realm(&info, "Tidelock DAO");
                assert_eq!(parse_realm(&data), Some(info));
            }
        }
        assert_eq!(parse_realm(&[2; 100]), None);
        assert_eq!(parse_realm(&[16; 20]), None);
    }
}
