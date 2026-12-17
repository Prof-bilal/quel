use super::BOARD;
use crate::state::Home;

pub(super) fn home_panel(home: Home) -> usize {
    match home {
        Home::Social => 5,
        Home::Chat => 0,
        Home::Board => BOARD,
    }
}
