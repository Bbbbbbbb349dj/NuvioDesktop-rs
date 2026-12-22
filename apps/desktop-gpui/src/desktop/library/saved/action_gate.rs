//! Independent pure authorization/state contract for a visible Saved-card menu.
//! No storage, network, UI or user data. The caller must compute ownership and
//! row identity from current bound route and guarded transaction, not user input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Remove,
    SetWatched(bool),
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ticket<T> {
    generation: u64,
    target: T,
}
#[derive(Clone, Debug)]
struct Menu<T> {
    ticket: Ticket<T>,
    observed_watched: bool,
}
#[derive(Clone, Debug)]
pub struct Gate<T> {
    generation: u64,
    pending: Option<Ticket<T>>,
    menu: Option<Menu<T>>,
}
impl<T> Default for Gate<T> {
    fn default() -> Self {
        Self {
            generation: 0,
            pending: None,
            menu: None,
        }
    }
}
impl<T: Clone + Eq> Gate<T> {
    /// A live visible target was checked on the current route. Request an exact
    /// read off the UI thread; never fetch metadata merely to open the menu.
    pub fn begin(&mut self, live: Option<T>) -> Option<Ticket<T>> {
        self.dismiss();
        let target = live?;
        let ticket = Ticket {
            generation: self.generation,
            target,
        };
        self.pending = Some(ticket.clone());
        Some(ticket)
    }
    /// Complete read only if request is current and the exact card is still visible.
    /// `eligible_local` is computed from the actual stored row and active watched source.
    pub fn complete(
        &mut self,
        ticket: &Ticket<T>,
        live: Option<&T>,
        eligible_local: bool,
        observed_watched: bool,
    ) -> bool {
        if self.pending.as_ref() != Some(ticket) || live != Some(&ticket.target) || !eligible_local
        {
            return false;
        }
        self.pending = None;
        self.menu = Some(Menu {
            ticket: ticket.clone(),
            observed_watched,
        });
        true
    }
    #[cfg(test)]
    pub fn watched_label_is_mark(&self) -> Option<bool> {
        self.menu.as_ref().map(|m| !m.observed_watched)
    }
    /// Menu action must match the shown label. It can only be taken once.
    pub fn take(&mut self, action: Action, live: Option<&T>) -> Option<Ticket<T>> {
        let menu = self.menu.take()?;
        if live != Some(&menu.ticket.target)
            || matches!(action,Action::SetWatched(w) if w==menu.observed_watched)
        {
            return None;
        }
        Some(menu.ticket)
    }
    pub fn cancel_pending(&mut self, ticket: &Ticket<T>) -> bool {
        if self.pending.as_ref() != Some(ticket) {
            return false;
        }
        self.pending = None;
        true
    }
    pub fn dismiss(&mut self) -> bool {
        self.generation = self.generation.wrapping_add(1);
        let pending = self.pending.take().is_some();
        let menu = self.menu.take().is_some();
        pending || menu
    }
}
/// Worker transaction refusal contract. All four predicates must be evaluated
/// at the commit point against local state; no optimistic UI update on refusal.
#[cfg(test)]
pub fn exact_commit_allowed(
    same_bound_owner: bool,
    exact_row: bool,
    local_source: bool,
    expected_watched: Option<(bool, bool)>,
) -> bool {
    same_bound_owner
        && exact_row
        && local_source
        && expected_watched.is_none_or(|(shown, actual)| shown == actual)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    struct Key(u64, u64, u64); // route, owner, exact card
    const A: Key = Key(1, 2, 3);
    #[test]
    fn no_menu_on_invisible_target() {
        let mut g = Gate::<Key>::default();
        assert!(g.begin(None).is_none());
    }
    #[test]
    fn old_read_never_retargets() {
        let mut g = Gate::default();
        let old = g.begin(Some(A)).unwrap();
        let next = g.begin(Some(A)).unwrap();
        assert!(!g.complete(&old, Some(&A), true, false));
        assert!(g.complete(&next, Some(&A), true, false));
    }
    #[test]
    fn profile_route_or_card_change_refuses() {
        for b in [Key(2, 2, 3), Key(1, 3, 3), Key(1, 2, 4)] {
            let mut g = Gate::default();
            let t = g.begin(Some(A)).unwrap();
            assert!(!g.complete(&t, Some(&b), true, false));
        }
    }
    #[test]
    fn provider_not_eligible() {
        let mut g = Gate::default();
        let t = g.begin(Some(A)).unwrap();
        assert!(!g.complete(&t, Some(&A), false, false));
        assert!(g.take(Action::Remove, Some(&A)).is_none());
    }
    #[test]
    fn click_exact_label_once() {
        let mut g = Gate::default();
        let t = g.begin(Some(A)).unwrap();
        assert!(g.complete(&t, Some(&A), true, false));
        assert_eq!(g.watched_label_is_mark(), Some(true));
        assert_eq!(g.take(Action::SetWatched(true), Some(&A)), Some(t));
        assert!(g.take(Action::SetWatched(true), Some(&A)).is_none());
    }
    #[test]
    fn stale_label_refuses_not_inverts() {
        let mut g = Gate::default();
        let t = g.begin(Some(A)).unwrap();
        assert!(g.complete(&t, Some(&A), true, true));
        assert_eq!(g.watched_label_is_mark(), Some(false));
        assert!(g.take(Action::SetWatched(true), Some(&A)).is_none());
    }
    #[test]
    fn escape_invalidates_pending() {
        let mut g = Gate::default();
        let t = g.begin(Some(A)).unwrap();
        assert!(g.dismiss());
        assert!(!g.complete(&t, Some(&A), true, false));
        assert!(!g.dismiss());
    }
    #[test]
    fn exact_transaction_predicates() {
        assert!(exact_commit_allowed(true, true, true, Some((false, false))));
        assert!(!exact_commit_allowed(true, true, true, Some((false, true))));
        for (tr, ex, loc) in [
            (false, true, true),
            (true, false, true),
            (true, true, false),
        ] {
            assert!(!exact_commit_allowed(tr, ex, loc, None));
        }
    }
}
