use super::*;
use crate::services::membership::Summary;
use nuvio_sync::membership::{CosmeticEntitlement, MemberTier};

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
#[path = "membership_fixture.rs"]
mod fixture;

fn name(feature: CosmeticEntitlement) -> &'static str {
    match feature {
        CosmeticEntitlement::GoldTheme => "Gold theme",
        CosmeticEntitlement::JadeTheme => "Jade theme",
        CosmeticEntitlement::RoseGoldTheme => "Rose gold theme",
        CosmeticEntitlement::ArcticBlueTheme => "Arctic blue theme",
        CosmeticEntitlement::GraphiteTheme => "Graphite theme",
        CosmeticEntitlement::ProfileBackgrounds => "Profile backgrounds",
        CosmeticEntitlement::ProfileAvatars => "Profile avatars",
    }
}

pub(super) fn view(p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    let source = &a.native_settings.membership;
    let mut details = col()
        .px_4()
        .py_3()
        .rounded(px(16.))
        .bg(rgb(0x1b1b1e))
        .child(heading(crate::locale::tr(
            cx,
            "community_membership_title",
            "Supporter Membership",
        )));
    details = if a.loading {
        details.child(muted(crate::locale::tr(
            cx,
            "community_membership_refreshing",
            "Refreshing…",
        )))
    } else if !matches!(a.host, Some(Host::Cloud(_))) {
        details.child(muted("Membership requires a registered account."))
    } else if source.has_expired(crate::services::now()) {
        details.child(muted("This membership has expired."))
    } else {
        match source {
            Summary::Unchecked => details.child(muted(
                "Refresh to check this account’s membership and profile personalization.",
            )),
            Summary::SignIn => details.child(muted("Membership requires a registered account.")),
            Summary::Unavailable => details.child(muted(crate::locale::tr(
                cx,
                "community_membership_unable_load",
                "Could not load membership.",
            ))),
            Summary::Inactive => details.child(muted("No active membership was reported.")),
            Summary::Expired => details.child(muted("This membership has expired.")),
            Summary::Active { tier, cosmetics, .. } => {
                let tier = match tier {
                    MemberTier::Supporter => "Supporter",
                    MemberTier::SupporterPlus => "Supporter Plus",
                };
                let mut active = details
                    .child(format!("Active · {tier}"))
                    .child(muted("Personalization included for this profile"));
                if cosmetics.is_empty() {
                    active = active.child(muted("No cosmetic access was reported."));
                }
                for feature in cosmetics {
                    active = active.child(div().child(name(*feature)));
                }
                active
            }
        }
    };
    if matches!(a.host, Some(Host::Cloud(_))) && !a.loading {
        let refresh = button(
            "membership-refresh",
            crate::locale::tr(cx, "community_membership_refresh", "Refresh"),
            cx,
            |v, cx| {
                let a = v.app();
                if a.loading || !matches!(&a.page,Page::Setting(name) if name=="Supporters & contributors") {
                    return;
                }
                let (Some(d), Some(Host::Cloud(accounts))) = (a.data.clone(), a.host.clone()) else {
                    return;
                };
                a.native_settings.membership = Summary::Unchecked;
                v.job(
                    async move { d.membership_status(&accounts).await },
                    cx,
                    |v, result, _| v.app().native_settings.membership = result,
                );
            },
        );
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let refresh = refresh.relative().child(fixture::refresh_marker());
        details = details.child(refresh);
    }
    p.child(details).child(muted(
        "Status only. Nuvio GPUI does not manage billing or enable member cosmetics from this page.",
    ))
}
