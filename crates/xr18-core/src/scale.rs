//! The mixer's fader law. Levels travel as 0.0..=1.0 and follow four straight
//! segments between -90 dB and +10 dB.

pub const SILENCE_DB: f32 = -90.0;

pub fn fader_to_db(position: f32) -> f32 {
    let p = position.clamp(0.0, 1.0);
    if p >= 0.5 {
        40.0 * p - 30.0
    } else if p >= 0.25 {
        80.0 * p - 50.0
    } else if p >= 0.0625 {
        160.0 * p - 70.0
    } else {
        480.0 * p - 90.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_points() {
        for (position, db) in
            [(1.0, 10.0), (0.75, 0.0), (0.5, -10.0), (0.25, -30.0), (0.0625, -60.0), (0.0, -90.0)]
        {
            assert!((fader_to_db(position) - db).abs() < 1e-4, "{position}");
        }
    }
}
