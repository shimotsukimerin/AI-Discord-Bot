pub mod ai;
pub mod utility;

use crate::state::{AppState, Error};

pub fn all_commands() -> Vec<poise::Command<AppState, Error>> {
    vec![
        ai::ask(),
        ai::gpt(),
        ai::imagine(),
        ai::optimize(),
        ai::translate(),
        ai::clear(),
        utility::help(),
        utility::ping(),
    ]
}
