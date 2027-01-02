//! The bar: news of the session, and what the app itself has to say.

use std::sync::Arc;
use std::thread;

use loosetype_contracts::*;

use super::texts::Texts;
use super::{Inner, lock};

impl Inner {
    pub fn session_event(self: &Arc<Self>, event: AppEvent) {
        let AppEvent::Bar { state } = event else {
            self.emit(event);
            return;
        };
        let mut board = lock(&self.board);
        if board.session_says(state) {
            self.tell(board.current().clone());
        }
    }

    /// Setup draws a bar of its own, so the real one waits until setup is done.
    pub fn place_bar(&self, placement: BarPlacement) -> Result<()> {
        *lock(&self.placement) = Some(placement);
        if self.store.settings()?.setup_done {
            self.overlay.show(placement)
        } else {
            Ok(())
        }
    }

    pub fn drag_bar(self: &Arc<Self>) -> Result<()> {
        match self.overlay.drag()? {
            Some(spot) => self.change(SettingChange::BarSpot(spot)).map(drop),
            None => Ok(()),
        }
    }

    pub fn reveal_bar(&self, visible: bool) {
        let placement = *lock(&self.placement);
        let done = match placement {
            Some(placement) if visible => self.overlay.show(placement),
            _ => self.overlay.hide(),
        };
        if let Err(error) = done {
            tracing::warn!(code = %error.code, "bar not shown or hidden");
        }
    }

    /// Shows a message of our own, and after its time what the session has to say.
    pub fn show(self: &Arc<Self>, state: BarState) {
        let mut board = lock(&self.board);
        let Some(timer) = board.show(state) else {
            return;
        };
        self.tell(board.current().clone());
        drop(board);
        let Some((turn, time)) = timer else { return };
        let app = Arc::downgrade(self);
        thread::spawn(move || {
            thread::sleep(time);
            let Some(app) = app.upgrade() else { return };
            let mut board = lock(&app.board);
            if board.expire(turn) {
                app.tell(board.current().clone());
            }
        });
    }

    pub fn clear_bar(&self) {
        let mut board = lock(&self.board);
        board.clear();
        self.tell(board.current().clone());
    }

    /// Called with the board locked, so that the windows hear of the states in their order.
    fn tell(&self, state: BarState) {
        let _ = self.announcements.send(state.clone());
        self.emit(AppEvent::Bar { state });
    }

    pub fn announce(self: &Arc<Self>, state: &BarState) {
        // A download changes its number all the time.
        if matches!(state, BarState::Downloading { percent, .. } if *percent > 0) {
            return;
        }
        let Ok(settings) = self.services.store.settings() else {
            return;
        };
        let chosen = settings.interface_language.as_ref();
        let texts = Texts::pick(chosen, &self.computer.languages);
        let message = texts.spoken(state, self.computer.language_name);
        if message.is_empty() {
            return;
        }
        if let Err(error) = self.overlay.announce(&message) {
            tracing::warn!(code = %error.code, "the bar was not read out");
        }
    }

    /// Copies a text and says so on the bar.
    pub fn copy_and_show(self: &Arc<Self>, id: DictationId, text: &Private<String>) -> Result<()> {
        let delivery = self.copy(text);
        self.show(BarState::after(delivery, id, false));
        match delivery {
            Delivery::Failed { code } => Err(code.into()),
            _ => Ok(()),
        }
    }

    pub fn copy(&self, text: &Private<String>) -> Delivery {
        let mode = DeliverMode::CopyOnly {
            reason: CopyReason::Requested,
        };
        self.services
            .delivery
            .deliver(text, &Target::default(), mode)
    }
}
