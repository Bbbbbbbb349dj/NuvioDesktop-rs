//! Read-only presentation. Never used as an entitlement source for an action or local cache.
use crate::services::{Data, Result, now};
use nuvio_core::release_date::parse_zoned_iso_date_time_to_epoch_ms;
use nuvio_sync::{
    Accounts,
    membership::{CosmeticEntitlement, MemberAccess, MemberTier, MembershipOverview},
};

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) enum Summary {
    #[default]
    Unchecked,
    SignIn,
    Unavailable,
    Inactive,
    Expired,
    Active {
        tier: MemberTier,
        cosmetics: Vec<CosmeticEntitlement>,
        expires_at: Option<i64>,
    },
}

impl Summary {
    pub(crate) fn has_expired(&self, timestamp: i64) -> bool {
        matches!(self, Self::Active {expires_at: Some(end), ..} if *end <= timestamp)
    }

    fn from_remote(access: MemberAccess, overview: &MembershipOverview, timestamp: i64) -> Self {
        if overview.status == "expired" {
            return Self::Expired;
        }
        if !overview.active {
            return Self::Inactive;
        }
        let Some(tier) = overview.tier.filter(|tier| Some(*tier) == access.tier) else {
            return Self::Unavailable;
        };
        let expiry = |value: Option<&str>| {
            value
                .map(|s| parse_zoned_iso_date_time_to_epoch_ms(s.trim()).ok_or(()))
                .transpose()
        };
        let ends = (|| {
            if overview.has_lifetime_grant || overview.has_active_grant && overview.grant_is_lifetime {
                return Ok(None);
            }
            let subscription = if overview.subscription_active {
                expiry(overview.current_period_end.as_deref())?
            } else {
                None
            };
            let grant = if overview.has_active_grant {
                expiry(overview.grant_expires_at.as_deref())?
            } else {
                None
            };
            // For an otherwise active membership with no declared active path, an expired
            // server date must not be interpreted as a continuing entitlement.
            if !overview.subscription_active && !overview.has_active_grant {
                return expiry(
                    overview
                        .current_period_end
                        .as_deref()
                        .or(overview.grant_expires_at.as_deref()),
                );
            }
            let unlimited = (overview.subscription_active && subscription.is_none())
                || (overview.has_active_grant && grant.is_none());
            Ok(if unlimited {
                None
            } else {
                subscription.into_iter().chain(grant).max()
            })
        })();
        let Ok(expires_at) = ends else {
            return Self::Unavailable;
        };
        if expires_at.is_some_and(|end| end <= timestamp) {
            return Self::Expired;
        }
        Self::Active {
            tier,
            cosmetics: access.entitlements,
            expires_at,
        }
    }
}
impl Data {
    /// Confirm the same registered account and selected profile on both sides of the request.
    pub(crate) async fn membership_status(&self, accounts: &Accounts) -> Result<Summary> {
        let Some(user) = accounts.current_user().await.filter(|user| !user.is_anonymous) else {
            return Ok(Summary::SignIn);
        };
        let check = || async {
            let profile = accounts.profile_state().await.ok();
            accounts.current_user().await.as_ref() == Some(&user)
                && profile.is_some_and(|p| p.active_profile_index == self.profile)
                && self.db.get_setting("membership.scope_probe").is_ok()
        };
        if !check().await {
            return Ok(Summary::Unavailable);
        }
        let Ok((access, overview)) = accounts.membership_snapshot_for(&user.id).await else {
            return Ok(Summary::Unavailable);
        };
        if !check().await {
            return Ok(Summary::Unavailable);
        }
        Ok(Summary::from_remote(access, &overview, now()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn membership_presentation_never_lists_cosmetics_for_missing_expired_or_mismatched_response() {
        let access = MemberAccess {
            tier: Some(MemberTier::Supporter),
            entitlements: vec![CosmeticEntitlement::GoldTheme],
        };
        let base = MembershipOverview {
            status: "active".into(),
            active: true,
            tier: Some(MemberTier::Supporter),
            subscription_active: true,
            current_period_end: Some("2026-01-01T00:00:00Z".into()),
            ..Default::default()
        };
        let end = parse_zoned_iso_date_time_to_epoch_ms("2026-01-01T00:00:00Z").unwrap();
        let active = Summary::from_remote(access.clone(), &base, end - 1);
        assert!(
            matches!(active,Summary::Active{ref cosmetics,..} if cosmetics==&[CosmeticEntitlement::GoldTheme])
        );
        assert!(active.has_expired(end));
        assert_eq!(Summary::from_remote(access.clone(), &base, end), Summary::Expired);
        assert_eq!(
            Summary::from_remote(MemberAccess::none(), &base, end - 1),
            Summary::Unavailable
        );
        assert_eq!(
            Summary::from_remote(access, &MembershipOverview::default(), end - 1),
            Summary::Inactive
        );
    }
}
