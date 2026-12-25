//! What the interface may do with the phone remote, and what a phone hears of the mixer. The page and
//! its rules are in `crates/phone-remote`.

use std::sync::Arc;

use phone_remote::{Invitation, Link, PORT, Remote, Show, Song};
use tauri::{AppHandle, Manager, State};
use xr18_core::osc::Value;
use xr18_core::session::{self, Event};

use crate::setlist::{SetlistProblem, is_valid};
use crate::{App, AppError};

/// Nothing of this mixer may be shown for the next one.
pub fn forget(show: &mut Show) {
    (show.link, show.songs, show.current) = (Link::None, Vec::new(), None);
}

pub fn begin(show: &mut Show) {
    forget(show);
    show.link = Link::Online;
}

/// Takes from the mixer's own news which snapshot is loaded, so that the phone does not depend on
/// a window that may be hidden.
pub fn hear(show: &mut Show, event: &Event) {
    match event {
        Event::Link { link } => {
            show.link = match link {
                session::Link::Online => Link::Online,
                session::Link::Lost => Link::Lost,
            }
        }
        Event::Params { values } => {
            for (address, value) in values {
                if let ("/-snap/index", Value::Int(slot)) = (address.as_str(), value) {
                    show.current = u8::try_from(*slot).ok();
                }
            }
        }
        _ => {}
    }
}

fn invitation(app: &App) -> Option<Invitation> {
    let mixer = app.active().as_ref().map(|active| active.session.info.ip);
    app.remote().as_ref().map(|remote| remote.invitation(mixer))
}

/// How a phone finds the page. `None` while it is off.
#[tauri::command]
pub fn remote(app: State<'_, App>) -> Option<Invitation> {
    invitation(&app)
}

#[tauri::command]
pub async fn set_remote(
    app: State<'_, App>,
    handle: AppHandle,
    on: bool,
) -> Result<Option<Invitation>, AppError> {
    if !on {
        app.remote().take();
    } else if app.remote().is_none() {
        let load = move |slot: u8| {
            let app = handle.state::<App>();
            let active = app.active();
            // As from any other device: the interface notices by itself that another song is on.
            active.as_ref().is_some_and(|active| {
                active.session.set("/-snap/load", Value::Int(slot.into())).is_ok()
            })
        };
        let remote = Remote::start(PORT, &Arc::clone(&app.stage), load).await?;
        *app.remote() = Some(remote);
    }
    Ok(invitation(&app))
}

/// The songs in the order of the show. The interface knows it, and tells of every change.
#[tauri::command]
pub fn remote_songs(app: State<'_, App>, songs: Vec<Song>) -> Result<(), AppError> {
    if !is_valid(&songs) {
        return Err(SetlistProblem::Invalid.into());
    }
    app.stage.update(|show| {
        // It can be told of an old order while the mixer is being disconnected.
        if show.link != Link::None {
            show.songs = songs;
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn a_phone_hears_which_snapshot_is_on_and_forgets_it_with_the_mixer() {
        let mut show = Show::default();
        begin(&mut show);
        let news = |address: &str, value| Event::Params { values: vec![(address.into(), value)] };
        hear(&mut show, &news("/-snap/index", Value::Int(4)));
        hear(&mut show, &news("/-snap/name", Value::Text("Ballad".into())));
        assert_eq!((show.link, show.current), (Link::Online, Some(4)));
        hear(&mut show, &Event::Link { link: session::Link::Lost });
        assert_eq!((show.link, show.current), (Link::Lost, Some(4)));
        forget(&mut show);
        assert_eq!(show, Show::default());
    }
}
