//! State that lives as long as one connection to a server.

/// Holds a `T` between login and logout, so that one server's state never reaches the next.
#[derive(Debug)]
pub struct Session<T> {
    state: Option<T>,
}

impl<T> Default for Session<T> {
    fn default() -> Self {
        Self { state: None }
    }
}

impl<T: Default> Session<T> {
    /// The player logged in. Drops the state of an earlier login that had no logout.
    pub fn start(&mut self) {
        self.state = Some(T::default());
    }

    /// The player logged out.
    pub fn end(&mut self) {
        self.state = None;
    }

    /// The current connection's state, or `None` when there is no connection.
    pub fn state(&mut self) -> Option<&mut T> {
        self.state.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_no_state_before_login_or_after_logout() {
        let mut session = Session::<u32>::default();
        assert_eq!(session.state(), None);
        session.start();
        assert_eq!(session.state(), Some(&mut 0));
        session.end();
        assert_eq!(session.state(), None);
        session.end();
        assert_eq!(session.state(), None);
    }

    #[test]
    fn reconnecting_starts_from_nothing() {
        let mut session = Session::<u32>::default();
        session.start();
        *session.state().unwrap() = 7;
        session.end();
        session.start();
        assert_eq!(session.state(), Some(&mut 0));
    }

    #[test]
    fn a_second_login_without_a_logout_starts_from_nothing() {
        let mut session = Session::<u32>::default();
        session.start();
        *session.state().unwrap() = 7;
        session.start();
        assert_eq!(session.state(), Some(&mut 0));
    }
}
