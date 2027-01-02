//! What the bar shows. Most of it comes from the session; copies and downloads the user asked for
//! are the app's own messages.

use std::time::Duration;

use loosetype_contracts::BarState;

#[derive(Default)]
pub struct Board {
    session: BarState,
    own: Option<BarState>,
    /// Goes up with each message of our own, so that a late timer knows it is no longer wanted.
    turn: u64,
}

/// Take the message away after this time, if it is still the one with this number.
pub type Timer = (u64, Duration);

impl Board {
    pub fn current(&self) -> &BarState {
        self.own.as_ref().unwrap_or(&self.session)
    }

    /// Returns false when nothing new is to be seen: the session has come to rest, and our
    /// message has not been shown long enough.
    pub fn session_says(&mut self, state: BarState) -> bool {
        let rests = state == BarState::Idle;
        self.session = state;
        if rests && self.own.is_some() {
            return false;
        }
        self.own = None;
        true
    }

    /// `None` while the user talks: the bar is theirs. Otherwise the timer, for a message that
    /// does not end by itself.
    pub fn show(&mut self, state: BarState) -> Option<Option<Timer>> {
        if matches!(self.session, BarState::Listening { .. }) {
            return None;
        }
        self.turn += 1;
        let timer = state
            .shown_ms()
            .map(|ms| (self.turn, Duration::from_millis(ms.into())));
        self.own = Some(state);
        Some(timer)
    }

    pub fn expire(&mut self, turn: u64) -> bool {
        self.turn == turn && self.own.take().is_some()
    }

    /// Ends our message. The session's old one about a missing language is settled by then.
    pub fn clear(&mut self) {
        self.own = None;
        if matches!(self.session, BarState::LanguageMissing { .. }) {
            self.session = BarState::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use loosetype_contracts::{CopyReason, DictationId, LanguageTag};

    use super::*;

    fn copied() -> BarState {
        BarState::Copied {
            id: DictationId::from("a"),
            reason: CopyReason::Requested,
        }
    }

    #[test]
    fn our_message_outlives_the_end_of_the_sessions_message() {
        let mut board = Board::default();
        let (turn, _) = board.show(copied()).flatten().unwrap();
        assert!(!board.session_says(BarState::Idle));
        assert_eq!(*board.current(), copied());
        assert!(board.expire(turn));
        assert_eq!(*board.current(), BarState::Idle);
    }

    #[test]
    fn news_of_the_session_replaces_our_message_and_its_timer_does_nothing() {
        let mut board = Board::default();
        let (turn, _) = board.show(copied()).flatten().unwrap();
        assert!(board.session_says(BarState::Working));
        assert!(!board.expire(turn));
        assert_eq!(*board.current(), BarState::Working);
    }

    #[test]
    fn the_bar_belongs_to_the_user_while_they_talk() {
        let mut board = Board::default();
        let listening = BarState::Listening {
            language: LanguageTag::parse("en").unwrap(),
            press_to_stop: false,
            hint: None,
        };
        board.session_says(listening.clone());
        assert!(board.show(copied()).is_none());
        assert_eq!(*board.current(), listening);
    }
}
