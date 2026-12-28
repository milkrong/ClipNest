//! Joins sounds that arrive in pieces and at different times into one stream.
use std::collections::VecDeque;

pub const RATE: u32 = 48_000;
/// Clocks of sound devices wander. Pieces this close to the expected position
/// follow the previous one without a gap.
const SLACK: i64 = RATE as i64 / 50;

/// Left and right.
pub type Frame = [f32; 2];

#[derive(Default)]
struct Track {
    waiting: VecDeque<Frame>,
    /// The position after the last waiting frame.
    end: i64,
}

pub struct Mixer {
    tracks: Vec<Track>,
    written: i64,
}

impl Mixer {
    pub fn new(tracks: usize) -> Self {
        Self {
            tracks: (0..tracks).map(|_| Track::default()).collect(),
            written: 0,
        }
    }

    /// Adds a piece that starts `at` this many frames into the recording.
    /// Without a position it follows the previous piece.
    pub fn push(&mut self, track: usize, at: Option<i64>, frames: impl IntoIterator<Item = Frame>) {
        let track = &mut self.tracks[track];
        let at = at
            .filter(|at| (at - track.end).abs() > SLACK)
            .unwrap_or(track.end);
        // Too late to be heard, usually because it was recorded before the start.
        let late = (track.end - at).max(0) as usize;
        for _ in track.end..at {
            track.waiting.push_back([0.; 2]);
        }
        let before = track.waiting.len();
        track.waiting.extend(frames.into_iter().skip(late));
        track.end = track.end.max(at) + (track.waiting.len() - before) as i64;
    }

    /// Everything up to the position `until`. Tracks without data are silent.
    pub fn pull(&mut self, until: i64) -> Vec<[i16; 2]> {
        let mixed = (self.written..until)
            .map(|_| {
                let mut sum = [0.; 2];
                for track in &mut self.tracks {
                    let frame = track.waiting.pop_front().unwrap_or_default();
                    sum[0] += frame[0];
                    sum[1] += frame[1];
                }
                sum.map(|s| (s.clamp(-1., 1.) * f32::from(i16::MAX)) as i16)
            })
            .collect();
        self.written = self.written.max(until);
        for track in &mut self.tracks {
            track.end = track.end.max(until);
        }
        mixed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(level: f32, frames: usize) -> Vec<Frame> {
        vec![[level; 2]; frames]
    }

    fn loud(frames: &[[i16; 2]]) -> Vec<bool> {
        frames.iter().map(|f| f[0] != 0).collect()
    }

    #[test]
    fn sounds_keep_their_place_and_add_up() {
        let mut mixer = Mixer::new(2);
        mixer.push(0, Some(0), tone(0.25, 4000));
        mixer.push(1, Some(2000), tone(0.5, 1000));
        let out = mixer.pull(4000);
        assert_eq!(out.len(), 4000);
        assert_eq!(out[1999], [8191; 2]);
        assert_eq!(out[2000], [24575; 2]);
        assert_eq!(out[3000], [8191; 2]);
    }

    #[test]
    fn silence_fills_gaps_and_late_pieces_are_cut() {
        let mut mixer = Mixer::new(1);
        // Loopback devices send nothing while nothing plays.
        assert_eq!(mixer.pull(5000).len(), 5000);
        mixer.push(0, Some(4000), tone(0.5, 3000));
        let out = loud(&mixer.pull(8000));
        assert_eq!(out.len(), 3000);
        assert!(out[..2000].iter().all(|on| *on));
        assert!(out[2000..].iter().all(|on| !*on));
        // Recorded before the start.
        let mut mixer = Mixer::new(1);
        mixer.push(0, Some(-3000), tone(0.5, 4000));
        assert_eq!(
            loud(&mixer.pull(1001)).iter().filter(|on| **on).count(),
            1000
        );
    }

    #[test]
    fn small_clock_differences_do_not_click() {
        let mut mixer = Mixer::new(1);
        for n in 0..10 {
            let wander = if n % 2 == 0 { 30 } else { -30 };
            mixer.push(0, Some(n * 480 + wander), tone(0.5, 480));
        }
        mixer.push(0, None, tone(0.5, 480));
        assert!(loud(&mixer.pull(11 * 480)).iter().all(|on| *on));
    }

    #[test]
    fn loud_sounds_are_limited() {
        let mut mixer = Mixer::new(2);
        mixer.push(0, None, tone(0.9, 1));
        mixer.push(1, None, tone(0.9, 1));
        assert_eq!(mixer.pull(1), [[i16::MAX; 2]]);
        assert!(mixer.pull(1).is_empty());
    }
}
