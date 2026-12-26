//! How fast to talk to the mixer, learned from how it answers.
//!
//! A cable answers in a millisecond, the mixer's own access point can take several hundred. Waiting a
//! fixed time would be too long for one and, worse, too short for the other: everything
//! would be asked again while the answers are still on their way, which slows the network further.

use std::collections::VecDeque;
use std::time::Duration;

use serde::Serialize;
use tokio::time::Instant;

const FIRST_TIMEOUT: Duration = Duration::from_millis(400);
const SHORTEST: Duration = Duration::from_millis(120);
const LONGEST: Duration = Duration::from_millis(1_500);

const FIRST_WINDOW: f32 = 32.0;
const SMALLEST_WINDOW: f32 = 32.0;
const LARGEST_WINDOW: f32 = 64.0;
/// Wi-Fi also loses packets when it is not busy, so one loss is no reason to slow down much.
const NARROWER: f32 = 0.75;

/// How long to wait for an answer, and how many questions may be open at once.
#[derive(Debug)]
pub struct Pace {
    usual: Option<Duration>,
    spread: Duration,
    window: f32,
    narrowed: Option<Instant>,
}

impl Default for Pace {
    fn default() -> Self {
        Self { usual: None, spread: Duration::ZERO, window: FIRST_WINDOW, narrowed: None }
    }
}

impl Pace {
    /// An answer to a question that was asked once. After a second one it is not known which was answered.
    pub fn answered(&mut self, took: Duration) {
        match self.usual {
            None => (self.usual, self.spread) = (Some(took), took / 2),
            // The usual way to estimate this, as TCP does.
            Some(usual) => {
                self.spread = (self.spread * 3 + usual.abs_diff(took)) / 4;
                self.usual = Some((usual * 7 + took) / 8);
            }
        }
        self.window = (self.window + 1.0 / self.window).min(LARGEST_WINDOW);
    }

    /// No answer in time. Many at once count as one: they were lost together.
    pub fn missed(&mut self, now: Instant) {
        if self.narrowed.is_none_or(|t| now - t >= self.timeout(1)) {
            self.narrowed = Some(now);
            self.window = (self.window * NARROWER).max(SMALLEST_WINDOW);
        }
    }

    /// Longer with each attempt, because a busy network needs a rest and not more questions.
    pub fn timeout(&self, attempt: u8) -> Duration {
        let first = self.usual.map_or(FIRST_TIMEOUT, |usual| usual + self.spread * 4);
        let factor = 1 << attempt.saturating_sub(1).min(2);
        (first.clamp(SHORTEST, LONGEST) * factor).min(LONGEST)
    }

    pub fn window(&self) -> usize {
        self.window as usize
    }
}

/// How good the connection is, for people. Over the last ten seconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    /// How long the mixer usually takes to answer, in ms. `None` if it answered nothing.
    pub usual: Option<u32>,
    pub slowest: Option<u32>,
    /// Questions that were never answered, in percent.
    pub lost: u32,
    /// The longest time without new levels, in ms. They should come every 50.
    pub level_gap: Option<u32>,
    /// How long it last took to read the whole mixer, in ms.
    pub reading: Option<u32>,
}

const PING_EVERY: Duration = Duration::from_millis(500);
const PING_LOST: Duration = Duration::from_millis(1_500);
const PERIOD: Duration = Duration::from_secs(10);
const PINGS: usize = 20;

/// Watches the connection with one small question at a time.
#[derive(Debug, Default)]
pub struct Monitor {
    /// `None` for one that was lost.
    pings: VecDeque<Option<Duration>>,
    open: Option<Instant>,
    last: Option<Instant>,
    /// When the first and the newest question were asked that got an answer, since the last interruption.
    answering: Option<(Instant, Instant)>,
    levels: VecDeque<Instant>,
}

impl Monitor {
    /// Whether it is time to ask.
    pub fn due(&mut self, now: Instant) -> bool {
        if self.open.is_some_and(|sent| now - sent >= PING_LOST) {
            self.open = None;
            self.note(None);
        }
        if self.open.is_some() || self.last.is_some_and(|last| now - last < PING_EVERY) {
            return false;
        }
        (self.open, self.last) = (Some(now), Some(now));
        true
    }

    /// How long the answer took, if one was still expected.
    pub fn answered(&mut self, now: Instant) -> Option<Duration> {
        let sent = self.open.take()?;
        self.answering = Some((self.answering.map_or(sent, |(first, _)| first), sent));
        self.note(Some(now - sent));
        Some(now - sent)
    }

    /// Nothing came for a while, so what was asked meanwhile may be lost.
    pub fn interrupted(&mut self) {
        (self.open, self.answering) = (None, None);
    }

    /// Whether the mixer was answering other questions both before and after this moment.
    pub fn answered_around(&self, moment: Instant) -> bool {
        self.answering.is_some_and(|(first, last)| first < moment && moment < last)
    }

    fn note(&mut self, ping: Option<Duration>) {
        self.pings.push_back(ping);
        if self.pings.len() > PINGS {
            self.pings.pop_front();
        }
    }

    pub fn levels_came(&mut self, now: Instant) {
        self.levels.push_back(now);
        while self.levels.front().is_some_and(|first| now - *first > PERIOD) {
            self.levels.pop_front();
        }
    }

    pub fn health(&self, now: Instant, reading: Option<Duration>) -> Option<Health> {
        let ms = |time: Duration| u32::try_from(time.as_millis()).unwrap_or(u32::MAX);
        let mut answers: Vec<Duration> = self.pings.iter().flatten().copied().collect();
        answers.sort_unstable();
        let lost = self.pings.len() - answers.len();
        let gaps = self.levels.iter().zip(self.levels.iter().skip(1)).map(|(a, b)| *b - *a);
        let since_last = self.levels.back().map(|last| now - *last);
        (!self.pings.is_empty()).then(|| Health {
            usual: answers.get(answers.len() / 2).copied().map(ms),
            slowest: answers.last().copied().map(ms),
            lost: u32::try_from(100 * lost / self.pings.len()).unwrap_or(100),
            level_gap: gaps.chain(since_last).max().map(ms),
            reading: reading.map(ms),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn it_waits_longer_for_a_slow_network() {
        let mut pace = Pace::default();
        assert_eq!(pace.timeout(1), FIRST_TIMEOUT);
        for _ in 0..50 {
            pace.answered(ms(2));
        }
        assert_eq!(pace.timeout(1), SHORTEST);
        for n in 0..50 {
            pace.answered(ms(if n % 2 == 0 { 200 } else { 400 }));
        }
        assert!(pace.timeout(1) > ms(450), "{:?}", pace.timeout(1));
        assert!(pace.timeout(3) > pace.timeout(1) && pace.timeout(200) == LONGEST);
    }

    #[test]
    fn lost_answers_make_room_but_never_stop_it() {
        let (mut pace, now) = (Pace::default(), Instant::now());
        for _ in 0..2_000 {
            pace.answered(ms(2));
        }
        assert_eq!(pace.window(), LARGEST_WINDOW as usize);
        // A burst that was lost together.
        for _ in 0..20 {
            pace.missed(now);
        }
        assert_eq!(pace.window(), (LARGEST_WINDOW * NARROWER) as usize);
        for n in 1..20 {
            pace.missed(now + ms(2_000 * n));
        }
        assert_eq!(pace.window(), SMALLEST_WINDOW as usize);
    }

    #[test]
    fn health_counts_what_was_lost_and_the_longest_gap() {
        let (mut monitor, start) = (Monitor::default(), Instant::now());
        assert_eq!(monitor.health(start, None), None);
        assert!(monitor.due(start) && !monitor.due(start + ms(600)));
        assert_eq!(monitor.answered(start + ms(30)), Some(ms(30)));
        assert_eq!(monitor.answered(start + ms(31)), None);
        assert!(monitor.due(start + ms(600)));
        // Never answered.
        assert!(monitor.due(start + ms(2_200)));
        for t in [0, 50, 400, 450] {
            monitor.levels_came(start + ms(t));
        }
        let health = monitor.health(start + ms(460), Some(ms(900))).unwrap();
        assert_eq!((health.usual, health.slowest, health.lost), (Some(30), Some(30), 50));
        assert_eq!((health.level_gap, health.reading), (Some(350), Some(900)));
    }

    #[test]
    fn it_knows_when_the_mixer_was_answering() {
        let (mut monitor, start) = (Monitor::default(), Instant::now());
        for t in [0, 600] {
            assert!(monitor.due(start + ms(t)));
            monitor.answered(start + ms(t + 5));
        }
        assert!(
            monitor.answered_around(start + ms(300)) && !monitor.answered_around(start + ms(700))
        );
        monitor.interrupted();
        assert!(!monitor.answered_around(start + ms(300)));
    }
}
