//! What the phone is told, and which of its presses count.

use serde::{Deserialize, Serialize};

use crate::{Link, Show, Song};

/// A press that was under way for longer than this is not what the performer wants any more.
const TOO_LATE_MS: u64 = 2_000;
/// How long the mixer has to confirm. Longer than a press can be late, so that the same press,
/// sent twice by the phone's browser, never loads twice.
const CONFIRM_MS: u64 = 2_500;

/// What the phone shows.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct View<'a> {
    link: Link,
    /// False while the songs are being read.
    ready: bool,
    previous: Option<&'a Song>,
    now: Option<&'a Song>,
    next: Option<&'a Song>,
    /// Given back with a press, so also there if it is not one of the songs.
    current: Option<u8>,
    version: u64,
    clock: u64,
}

impl Show {
    fn around(&self) -> (Option<&Song>, Option<&Song>, Option<&Song>) {
        let place = self.songs.iter().position(|song| Some(song.slot) == self.current);
        match place {
            Some(at) => (
                at.checked_sub(1).and_then(|at| self.songs.get(at)),
                self.songs.get(at),
                self.songs.get(at + 1),
            ),
            None => (None, None, self.songs.first()),
        }
    }

    pub(crate) fn view(&self, clock: u64) -> View<'_> {
        let (previous, now, next) = self.around();
        let ready = !self.songs.is_empty();
        let Self { link, current, version, .. } = *self;
        View { link, ready, previous, now, next, current, version, clock }
    }

    pub(crate) fn version(&self) -> u64 {
        self.version
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Press {
    slot: u8,
    /// The slot that was loaded when the phone showed this button.
    from: Option<u8>,
    /// When it was pressed, on the laptop's clock.
    at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Refusal {
    /// There is no mixer to send it to. It is not kept for later.
    Offline,
    /// It was on its way for too long.
    Late,
    /// Another song was loaded in the meantime, so this button says something else now.
    Moved,
    /// Another press has not been confirmed yet.
    Busy,
}

/// Remembers the last press until the mixer has confirmed it.
#[derive(Debug, Default)]
pub struct Guard {
    waiting: Option<(u8, u64)>,
}

impl Guard {
    /// Whether to load what was pressed. If so, this counts as asking for it.
    pub fn check(&mut self, press: Press, show: &Show, clock: u64) -> Result<u8, Refusal> {
        if show.link != Link::Online {
            return Err(Refusal::Offline);
        }
        // The phone reckons low, never high. A time to come is a mistake or a trick.
        if press.at > clock || clock - press.at > TOO_LATE_MS {
            return Err(Refusal::Late);
        }
        if press.from != show.current {
            return Err(Refusal::Moved);
        }
        let waiting = |(slot, at)| show.current != Some(slot) && clock - at < CONFIRM_MS;
        if self.waiting.is_some_and(waiting) {
            return Err(Refusal::Busy);
        }
        let (previous, _, next) = show.around();
        if ![previous, next].into_iter().flatten().any(|song| song.slot == press.slot) {
            return Err(Refusal::Moved);
        }
        self.waiting = Some((press.slot, clock));
        Ok(press.slot)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    fn show(current: Option<u8>) -> Show {
        let songs = [3, 1, 2].map(|slot| Song { slot, name: format!("Song {slot}") }).to_vec();
        Show { link: Link::Online, songs, current, version: 7 }
    }

    fn press(slot: u8, from: u8, at: u64) -> Press {
        Press { slot, from: Some(from), at }
    }

    fn slots(view: &View<'_>) -> [Option<u8>; 3] {
        [view.previous, view.now, view.next].map(|song| song.map(|song| song.slot))
    }

    #[test]
    fn the_songs_around_follow_the_order_of_the_show() {
        assert_eq!(slots(&show(Some(3)).view(0)), [None, Some(3), Some(1)]);
        assert_eq!(slots(&show(Some(1)).view(0)), [Some(3), Some(1), Some(2)]);
        assert_eq!(slots(&show(Some(2)).view(0)), [Some(1), Some(2), None]);
        assert_eq!(slots(&show(None).view(0)), [None, None, Some(3)]);
        assert!(!Show::default().view(0).ready);
    }

    #[test]
    fn only_the_song_before_or_after_can_be_loaded() {
        for (slot, answer) in
            [(3, Ok(3)), (2, Ok(2)), (1, Err(Refusal::Moved)), (9, Err(Refusal::Moved))]
        {
            assert_eq!(Guard::default().check(press(slot, 1, 0), &show(Some(1)), 100), answer);
        }
    }

    #[test]
    fn a_late_press_is_dropped() {
        let mut guard = Guard::default();
        let show = show(Some(1));
        assert_eq!(guard.check(press(2, 1, 1_000), &show, 3_001), Err(Refusal::Late));
        assert_eq!(guard.check(press(2, 1, 5_000), &show, 3_001), Err(Refusal::Late));
        assert_eq!(guard.check(press(2, 1, 1_002), &show, 3_001), Ok(2));
    }

    #[test]
    fn a_press_counts_once() {
        let mut guard = Guard::default();
        assert_eq!(guard.check(press(1, 3, 1_000), &show(Some(3)), 1_050), Ok(1));
        // The same one again, before and after the mixer has confirmed it.
        assert_eq!(guard.check(press(1, 3, 1_000), &show(Some(3)), 1_060), Err(Refusal::Busy));
        assert_eq!(guard.check(press(1, 3, 1_000), &show(Some(1)), 1_200), Err(Refusal::Moved));
        // The next one, as soon as the mixer has confirmed.
        assert_eq!(guard.check(press(2, 1, 1_900), &show(Some(1)), 1_950), Ok(2));
        // That was lost on the way to the mixer. By the time it can be tried again, it is late.
        assert_eq!(guard.check(press(2, 1, 1_900), &show(Some(1)), 4_460), Err(Refusal::Late));
        assert_eq!(guard.check(press(2, 1, 4_400), &show(Some(1)), 4_460), Ok(2));
    }

    #[test]
    fn nothing_is_kept_for_later_without_a_mixer() {
        for link in [Link::Lost, Link::None] {
            let show = Show { link, ..show(Some(1)) };
            assert_eq!(Guard::default().check(press(2, 1, 0), &show, 5), Err(Refusal::Offline));
        }
    }
}
