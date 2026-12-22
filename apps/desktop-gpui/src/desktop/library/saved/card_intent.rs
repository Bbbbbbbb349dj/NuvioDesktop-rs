//! Pure per-route gesture intent. The caller must pass the live route+owner+card token
//! only after verifying current visibility and membership. It does not own storage,
//! rendering, GPUI event dispatch, or a timer. No user or project data are involved.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Input {
    Primary,
    Secondary,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Intent {
    None,
    Details,
    Menu,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ticket<T> {
    generation: u64,
    target: T,
}
#[derive(Clone, Debug)]
enum State<T> {
    Idle,
    Pressed(Ticket<T>),
    Consumed(Input),
}
#[derive(Clone, Debug)]
pub struct CardIntent<T> {
    generation: u64,
    state: State<T>,
}
impl<T> Default for CardIntent<T> {
    fn default() -> Self {
        Self {
            generation: 0,
            state: State::Idle,
        }
    }
}
impl<T: Clone + Eq> CardIntent<T> {
    /// A valid primary down issues one hold ticket. An old timer never acts on a newer press.
    pub fn down(&mut self, input: Input, live: Option<T>) -> (Intent, Option<Ticket<T>>) {
        if !matches!(self.state, State::Idle) {
            return (Intent::None, None);
        }
        let Some(target) = live else {
            return (Intent::None, None);
        };
        self.generation = self.generation.wrapping_add(1);
        if input == Input::Secondary {
            self.state = State::Consumed(Input::Secondary);
            return (Intent::Menu, None);
        }
        let ticket = Ticket {
            generation: self.generation,
            target,
        };
        self.state = State::Pressed(ticket.clone());
        (Intent::None, Some(ticket))
    }
    /// Timeout is not an entitlement to act: current exact visible token must still match.
    pub fn hold(&mut self, ticket: &Ticket<T>, live: Option<&T>) -> Intent {
        if matches!(&self.state,State::Pressed(p) if p==ticket && live==Some(&p.target)) {
            self.state = State::Consumed(Input::Primary);
            Intent::Menu
        } else {
            Intent::None
        }
    }
    /// This is the only primary release which may open Details. Do not retain an
    /// independent on_click navigation callback on expanded cards.
    pub fn up(&mut self, input: Input, live: Option<&T>) -> Intent {
        match &self.state {
            State::Pressed(p) if input == Input::Primary => {
                let result = if live == Some(&p.target) {
                    Intent::Details
                } else {
                    Intent::None
                };
                self.state = State::Idle;
                result
            }
            State::Consumed(i) if *i == input => {
                self.state = State::Idle;
                Intent::None
            }
            _ => Intent::None,
        }
    }
    /// An overlay opened from a mouse press must swallow its initial release.
    pub fn awaiting_release(&self) -> bool {
        matches!(self.state, State::Consumed(_))
    }
    /// Drag, scroll, blur, route change or losing the target invalidates pending primary
    /// activation. A consumed release remains swallowed until corresponding button up.
    pub fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if matches!(self.state, State::Pressed(_)) {
            self.state = State::Consumed(Input::Primary)
        }
    }
    /// Reset only when the platform guarantees all buttons released, or route destroyed.
    pub fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.state = State::Idle
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Key {
        route: u64,
        owner: u64,
        profile: i32,
        row: u64,
    }
    const A: Key = Key {
        route: 1,
        owner: 7,
        profile: 2,
        row: 8,
    };
    #[test]
    fn short_primary_only_details() {
        let mut g = CardIntent::default();
        let (_, t) = g.down(Input::Primary, Some(A));
        assert!(t.is_some());
        assert_eq!(g.up(Input::Primary, Some(&A)), Intent::Details);
        assert_eq!(g.up(Input::Primary, Some(&A)), Intent::None);
    }
    #[test]
    fn hold_suppresses_release() {
        let mut g = CardIntent::default();
        let (_, t) = g.down(Input::Primary, Some(A));
        let t = t.unwrap();
        assert_eq!(g.hold(&t, Some(&A)), Intent::Menu);
        assert_eq!(g.hold(&t, Some(&A)), Intent::None);
        assert_eq!(g.up(Input::Primary, Some(&A)), Intent::None);
    }
    #[test]
    fn secondary_on_press_suppresses_release() {
        let mut g = CardIntent::default();
        assert_eq!(g.down(Input::Secondary, Some(A)).0, Intent::Menu);
        assert_eq!(g.down(Input::Secondary, Some(A)).0, Intent::None);
        assert_eq!(g.up(Input::Secondary, Some(&A)), Intent::None);
        assert_eq!(g.up(Input::Primary, Some(&A)), Intent::None);
    }
    #[test]
    fn stale_target_or_route_never_acts() {
        for b in [
            Key { route: 2, ..A },
            Key { owner: 9, ..A },
            Key { profile: 3, ..A },
            Key { row: 9, ..A },
        ] {
            let mut g = CardIntent::default();
            let (_, t) = g.down(Input::Primary, Some(A));
            assert_eq!(g.hold(&t.unwrap(), Some(&b)), Intent::None);
            assert_eq!(g.up(Input::Primary, Some(&b)), Intent::None);
        }
    }
    #[test]
    fn old_timer_never_retargets() {
        let mut g = CardIntent::default();
        let (_, old) = g.down(Input::Primary, Some(A));
        g.up(Input::Primary, Some(&A));
        let (_, new) = g.down(Input::Primary, Some(A));
        assert_eq!(g.hold(&old.unwrap(), Some(&A)), Intent::None);
        assert_eq!(g.hold(&new.unwrap(), Some(&A)), Intent::Menu);
    }
    #[test]
    fn canceled_press_never_clicks() {
        let mut g = CardIntent::default();
        let (_, old) = g.down(Input::Primary, Some(A));
        g.cancel();
        assert_eq!(g.hold(&old.unwrap(), Some(&A)), Intent::None);
        assert_eq!(g.up(Input::Primary, Some(&A)), Intent::None);
    }
    #[test]
    fn invisible_is_refused() {
        let mut g = CardIntent::default();
        assert_eq!(g.down(Input::Secondary, None).0, Intent::None);
        let (_, t) = g.down(Input::Primary, Some(A));
        assert_eq!(g.hold(&t.unwrap(), None), Intent::None);
        assert_eq!(g.up(Input::Primary, None), Intent::None);
    }
    #[test]
    fn wrong_button_release_does_not_activate() {
        let mut g = CardIntent::default();
        g.down(Input::Primary, Some(A));
        assert_eq!(g.up(Input::Secondary, Some(&A)), Intent::None);
        assert_eq!(g.up(Input::Primary, Some(&A)), Intent::Details);
    }
}
