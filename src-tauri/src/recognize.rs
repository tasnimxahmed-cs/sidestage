//! Finds out who is on each channel after another song was loaded, from what the channels are set
//! to. It only says what the lineup should show. Nothing here reaches the mixer.

use roster::{Place, Role, Roster};
use xair_files::compare::Part;
use xair_files::{Document, Value};
use xr18_core::session::MixerState;

use crate::files::{channel_base, mixer_value};
use crate::strips::{StripProblem, gain_of, input_of, strip_changes};

/// A strip with a few settings changed for one song is still that strip. In the November 2026 show
/// that was 1 setting, and two roles of one person were at least 8 apart, or the same.
const NEARLY: usize = 4;

/// How well a strip fits a channel.
struct Fit {
    /// Settings that are different, apart from the name and color.
    different: usize,
    named: bool,
}

fn fit(strip: &Document, base: &str, state: &MixerState) -> Fit {
    let changes = strip_changes(strip, base, state);
    let names = changes.iter().filter(|change| change.part == Part::Names).count();
    // Channels without a name are all alike.
    let has_name = matches!(
        mixer_value(state, &format!("{base}/config/name")),
        Some(Value::Text(name)) if !name.trim().is_empty()
    );
    Fit { different: changes.len() - names, named: has_name && names == 0 }
}

/// A role's strips, read once for all channels: which microphone they are for, if only for one.
struct Candidate<'a> {
    person: &'a str,
    role: &'a Role,
    only_for: Option<&'a str>,
    strip: Document,
}

fn candidates(roster: &Roster) -> Vec<Candidate<'_>> {
    let mut all = Vec::new();
    for person in &roster.people {
        for role in &person.roles {
            let own = role.own.iter().map(|own| (Some(own.mic.as_str()), &own.strip));
            for (only_for, strip) in role.strip.iter().map(|strip| (None, strip)).chain(own) {
                if let Ok(strip) = strip.document() {
                    all.push(Candidate { person: &person.name, role, only_for, strip });
                }
            }
        }
    }
    all
}

/// Who is on a channel, or `None` if that would be a guess.
fn on_channel(
    known: &Place,
    candidates: &[Candidate<'_>],
    mics: &[String],
    channel: u8,
    state: &MixerState,
) -> Result<Option<Place>, StripProblem> {
    let base = channel_base(channel)?;
    let now = input_of(channel, state).and_then(|input| gain_of(input, state));
    let is_now = |db: f64| now.is_some_and(|now| (now - db).abs() < 0.05);

    let mut fits = Vec::new();
    for candidate in candidates {
        let Fit { different, named } = fit(&candidate.strip, &base, state);
        let same_person = known.person == candidate.person;
        let any_gain = candidate.role.gains.iter().any(|gain| is_now(gain.db));
        // The settings alone are not enough: several people can have the same strip.
        let believable = named
            || different == 0 && (same_person || any_gain)
            || different <= NEARLY && same_person && any_gain;
        if believable {
            let exact = different == 0;
            let close = (exact, named, usize::MAX - different, same_person, any_gain);
            fits.push((close, candidate));
        }
    }
    let Some((_, Candidate { person, .. })) = fits.iter().max_by_key(|(close, _)| *close) else {
        return Ok(None);
    };
    let same_person = known.person == *person;

    let mut best = None;
    let mut found: Vec<Place> = Vec::new();
    for ((exact, named, nearness, _, any_gain), candidate) in &fits {
        let Candidate { role, only_for, .. } = candidate;
        let uses = |mic: &&String| match only_for {
            Some(only) => mic == only,
            None => role.own_for(mic).is_none(),
        };
        for mic in mics.iter().filter(uses) {
            let gain = role.gain_for(mic);
            let rank = (
                (*exact, !exact && *named, *nearness),
                // Another song does not put another microphone in someone's hand, so theirs
                // stays, even if the gain in the song is for another one.
                same_person && known.mic == *mic,
                // One person's roles can differ in nothing but the gain, so it goes before the name.
                (gain.is_some_and(|gain| is_now(gain.db)), *any_gain, *named, gain.is_some()),
                same_person && known.role == role.name,
            );
            if candidate.person == *person && best.is_none_or(|best| rank > best) {
                best = Some(rank);
                found.clear();
            } else if best != Some(rank) {
                continue;
            }
            found.push(Place {
                person: candidate.person.to_owned(),
                role: role.name.clone(),
                mic: mic.clone(),
            });
        }
    }

    let Some(mut place) = found.pop() else { return Ok(None) };
    if found.iter().any(|other| (&other.person, &other.role) != (&place.person, &place.role)) {
        return Ok(None);
    }
    if !found.is_empty() {
        place.mic.clear();
    }
    Ok(Some(place))
}

/// The lineup for what is on these channels now. Where nobody is recognized, the person and
/// microphone stay and the role is left open, so that loading the whole lineup cannot put back
/// the role of another song.
pub fn lineup(
    roster: &Roster,
    channels: &[u8],
    state: &MixerState,
) -> Result<Vec<Place>, StripProblem> {
    let candidates = candidates(roster);
    let mut lineup = roster.lineup.clone();
    for (place, channel) in lineup.iter_mut().zip(1..) {
        if !channels.contains(&channel) {
            continue;
        }
        match on_channel(place, &candidates, &roster.mics, channel, state)? {
            Some(found) => *place = found,
            None => place.role.clear(),
        }
    }
    Ok(lineup)
}

#[cfg(test)]
#[path = "recognize_tests.rs"]
mod tests;
