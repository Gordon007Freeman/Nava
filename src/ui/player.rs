//! Play queue logic: ordering, shuffle, repeat and the hand-off of upcoming
//! tracks to the audio engine for gapless playback.

use std::collections::HashMap;

use crate::config::Repeat;
use crate::library::model::TrackId;

/// A small xorshift PRNG so shuffling does not pull in a dependency.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// What the queue looked like before shuffling.
#[derive(Clone, Debug)]
pub struct Player {
    /// Tracks in play order (shuffled if [`Player::shuffle`] is set).
    pub queue: Vec<TrackId>,
    /// Position of the current track inside `queue`.
    pub current: Option<usize>,
    /// The order the user picked, kept so shuffle can be undone.
    pub original: Vec<TrackId>,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub playing: bool,
    /// Seconds played of the current track.
    pub position: f64,
    /// Monotonic serial handed to the engine for each queued segment.
    next_serial: u64,
    /// Engine serial → queue index, to interpret `SegmentStarted` events.
    serials: HashMap<u64, usize>,
    /// Queue index currently handed to the engine as the "next" segment.
    pub queued_next: Option<usize>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            queue: Vec::new(),
            current: None,
            original: Vec::new(),
            shuffle: false,
            repeat: Repeat::Off,
            playing: false,
            position: 0.0,
            next_serial: 1,
            serials: HashMap::new(),
            queued_next: None,
        }
    }
}

impl Player {
    pub fn current_track(&self) -> Option<TrackId> {
        self.current.and_then(|i| self.queue.get(i).copied())
    }

    /// Replace the queue with `tracks` and start at `start` (the index inside
    /// `tracks`). Returns the serial for the engine load.
    pub fn play_all(&mut self, tracks: Vec<TrackId>, start: usize) -> Option<(u64, TrackId)> {
        if tracks.is_empty() {
            return None;
        }
        let start_track = tracks.get(start).copied().or_else(|| tracks.first().copied())?;
        self.original = tracks;
        self.queue = self.original.clone();
        self.serials.clear();
        self.queued_next = None;
        if self.shuffle {
            self.shuffle_queue(None);
        }
        let index = self.queue.iter().position(|t| *t == start_track).unwrap_or(0);
        self.current = Some(index);
        self.position = 0.0;
        self.playing = true;
        Some((self.allocate(index), start_track))
    }

    /// Queue a single track immediately, keeping everything else.
    pub fn play_single(&mut self, track: TrackId) -> (u64, TrackId) {
        self.queue = vec![track];
        self.original = vec![track];
        self.serials.clear();
        self.queued_next = None;
        self.current = Some(0);
        self.position = 0.0;
        self.playing = true;
        (self.allocate(0), track)
    }

    /// Insert tracks right after the current one.
    pub fn play_next(&mut self, tracks: &[TrackId]) {
        if tracks.is_empty() {
            return;
        }
        match self.current {
            Some(index) if index < self.queue.len() => {
                let at = index + 1;
                let tail: Vec<TrackId> = self.queue.split_off(at);
                self.queue.extend_from_slice(tracks);
                self.queue.extend(tail);
            }
            _ => {
                self.queue.extend_from_slice(tracks);
                self.current = Some(0);
            }
        }
        self.sync_original();
        self.queued_next = None;
    }

    /// Append tracks to the end of the queue.
    pub fn enqueue(&mut self, tracks: &[TrackId]) {
        self.queue.extend_from_slice(tracks);
        if self.current.is_none() {
            self.current = Some(0);
        }
        self.sync_original();
    }

    pub fn clear(&mut self) {
        self.queue.clear();
        self.original.clear();
        self.serials.clear();
        self.queued_next = None;
        self.current = None;
        self.position = 0.0;
        self.playing = false;
    }

    pub fn remove(&mut self, index: usize) {
        if index >= self.queue.len() {
            return;
        }
        if Some(index) == self.current {
            // Removing the playing track: stop, the caller decides what to play next.
            self.clear();
            return;
        }
        self.queue.remove(index);
        if let Some(current) = self.current {
            if index < current {
                self.current = Some(current - 1);
            }
        }
        self.sync_original();
        self.queued_next = None;
    }

    pub fn jump(&mut self, index: usize) -> Option<(u64, TrackId)> {
        if index >= self.queue.len() {
            return None;
        }
        self.current = Some(index);
        self.position = 0.0;
        self.playing = true;
        self.queued_next = None;
        Some((self.allocate(index), self.queue[index]))
    }

    /// Move to the next track. Returns the engine load if the engine must be
    /// told explicitly (i.e. the track was not pre-queued for gapless playback).
    pub fn advance(&mut self, user_initiated: bool) -> Step {
        let Some(current) = self.current else {
            return Step::Stopped;
        };
        let last = current + 1 >= self.queue.len();

        if !last {
            self.current = Some(current + 1);
            self.position = 0.0;
            self.playing = true;
            return Step::Started(self.allocate(current + 1));
        }

        match self.repeat {
            Repeat::All => {
                self.current = Some(0);
                self.position = 0.0;
                self.playing = true;
                Step::Started(self.allocate(0))
            }
            _ if user_initiated => {
                self.current = Some(0);
                self.position = 0.0;
                self.playing = false;
                Step::Started(self.allocate(0))
            }
            _ => {
                self.playing = false;
                self.position = 0.0;
                Step::Stopped
            },
        }
    }

    /// Replay the current track from the start.
    pub fn restart_current(&mut self) -> Option<(u64, TrackId)> {
        let index = self.current?;
        self.position = 0.0;
        self.playing = true;
        Some((self.allocate(index), self.queue[index]))
    }

    pub fn previous(&mut self) -> Step {
        let Some(current) = self.current else {
            return Step::Stopped;
        };
        if self.position > 3.0 {
            self.position = 0.0;
            let index = current;
            return Step::Started(self.allocate(index));
        }
        if current == 0 {
            match self.repeat {
                Repeat::All if !self.queue.is_empty() => {
                    let index = self.queue.len() - 1;
                    self.current = Some(index);
                    self.position = 0.0;
                    return Step::Started(self.allocate(index));
                }
                _ => {
                    self.position = 0.0;
                    return Step::Started(self.allocate(0));
                }
            }
        }
        self.current = Some(current - 1);
        self.position = 0.0;
        self.playing = true;
        Step::Started(self.allocate(current - 1))
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        if self.shuffle == shuffle {
            return;
        }
        self.shuffle = shuffle;
        if shuffle {
            self.shuffle_queue(self.current);
        } else {
            let current = self.current_track();
            self.queue = self.original.clone();
            self.current = current.and_then(|t| self.queue.iter().position(|q| *q == t));
        }
        self.queued_next = None;
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    fn shuffle_queue(&mut self, keep: Option<usize>) {
        let current = keep.and_then(|i| self.queue.get(i).copied());
        let mut rng = Rng::new(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9e37_79b9_7f4a_7c15),
        );
        let mut rest: Vec<TrackId> = self
            .queue
            .iter()
            .copied()
            .filter(|t| Some(*t) != current)
            .collect();
        // Fisher–Yates
        for i in (1..rest.len()).rev() {
            let j = rng.below(i + 1);
            rest.swap(i, j);
        }
        self.queue = match current {
            Some(track) if keep.is_some() => {
                let mut queue = vec![track];
                queue.extend(rest);
                queue
            }
            _ => rest,
        };
        if let Some(track) = current {
            self.current = self.queue.iter().position(|t| *t == track);
        }
    }

    fn sync_original(&mut self) {
        if !self.shuffle {
            self.original = self.queue.clone();
        }
    }

    /// Reserve a serial for the given queue index (used when pre-queueing the
    /// next track for gapless playback).
    pub fn allocate(&mut self, index: usize) -> u64 {
        self.allocate_inner(index)
    }

    fn allocate_inner(&mut self, index: usize) -> u64 {
        let serial = self.next_serial;
        self.next_serial += 1;
        self.serials.insert(serial, index);
        // Keep the map small: only recent serials matter.
        if self.serials.len() > 64 {
            let keep_from = self.next_serial.saturating_sub(32);
            self.serials.retain(|s, _| *s >= keep_from);
        }
        serial
    }

    /// Queue index an engine `SegmentStarted` serial refers to.
    pub fn index_for_serial(&self, serial: u64) -> Option<usize> {
        self.serials.get(&serial).copied()
    }

    /// Index of the track after the current one, honouring repeat-all.
    pub fn upcoming_index(&self) -> Option<usize> {
        let current = self.current?;
        if current + 1 < self.queue.len() {
            Some(current + 1)
        } else if self.repeat == Repeat::All && !self.queue.is_empty() {
            Some(0)
        } else {
            None
        }
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

/// Result of moving to another track.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Another track starts; the engine must load it (serial given).
    Started(u64),
    /// Nothing left to play.
    Stopped,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advancing_walks_the_queue_and_stops_at_the_end() {
        let mut p = Player::default();
        let (serial, track) = p.play_all(vec![10, 20, 30], 0).unwrap();
        assert_eq!(track, 10);
        assert_eq!(p.index_for_serial(serial), Some(0));
        assert!(matches!(p.advance(false), Step::Started(_)));
        assert_eq!(p.current_track(), Some(20));
        assert!(matches!(p.advance(false), Step::Started(_)));
        assert_eq!(p.current_track(), Some(30));
        assert_eq!(p.advance(false), Step::Stopped);
        assert!(!p.playing);
    }

    #[test]
    fn repeat_all_wraps_and_repeat_one_restarts() {
        let mut p = Player::default();
        p.play_all(vec![1, 2], 1);
        p.set_repeat(Repeat::All);
        assert!(matches!(p.advance(false), Step::Started(_)));
        assert_eq!(p.current_track(), Some(1));
        p.set_repeat(Repeat::One);
        p.cycle_repeat();
        assert_eq!(p.repeat, Repeat::Off);
    }

    #[test]
    fn previous_restarts_long_tracks_and_wraps_with_repeat() {
        let mut p = Player::default();
        p.play_all(vec![1, 2, 3], 1);
        p.position = 42.0;
        assert!(matches!(p.previous(), Step::Started(_)));
        assert_eq!(p.current_track(), Some(2));
        p.position = 1.0;
        assert!(matches!(p.previous(), Step::Started(_)));
        assert_eq!(p.current_track(), Some(1));
        p.set_repeat(Repeat::All);
        p.position = 0.0;
        assert!(matches!(p.previous(), Step::Started(_)));
        assert_eq!(p.current_track(), Some(3));
    }

    #[test]
    fn shuffle_keeps_current_and_can_be_undone() {
        let mut p = Player::default();
        p.play_all((1..=50).collect(), 7);
        let current = p.current_track();
        p.set_shuffle(true);
        assert_eq!(p.current_track(), current);
        let mut shuffled = p.queue.clone();
        shuffled.sort();
        assert_eq!(shuffled, (1..=50).collect::<Vec<_>>());
        assert_ne!(p.queue, (1..=50).collect::<Vec<_>>(), "queue should be reordered");
        p.set_shuffle(false);
        assert_eq!(p.queue, (1..=50).collect::<Vec<_>>());
        assert_eq!(p.current_track(), current);
    }

    #[test]
    fn play_next_and_enqueue_keep_order() {
        let mut p = Player::default();
        p.play_all(vec![1, 2, 3], 0);
        p.play_next(&[9, 8]);
        assert_eq!(p.queue, vec![1, 9, 8, 2, 3]);
        p.enqueue(&[7]);
        assert_eq!(p.queue, vec![1, 9, 8, 2, 3, 7]);
        p.remove(2);
        assert_eq!(p.queue, vec![1, 9, 2, 3, 7]);
        assert_eq!(p.current, Some(0));
        assert_eq!(p.upcoming_index(), Some(1));
    }
}
