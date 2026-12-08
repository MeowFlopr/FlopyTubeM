use std::collections::HashSet;

use crate::models::{RepeatMode, Track};

#[derive(Debug, Default)]
pub struct PlaybackQueue {
    original_tracks: Vec<Track>,
    active_tracks: Vec<Track>,
    current_index: Option<usize>,
    is_shuffle: bool,
    repeat_mode: RepeatMode,
    rng_state: u64,
}

impl PlaybackQueue {
    pub fn new() -> Self {
        Self {
            rng_state: 0x9E37_79B9_7F4A_7C15,
            ..Self::default()
        }
    }

    pub fn tracks(&self) -> &[Track] {
        &self.active_tracks
    }

    pub fn current_index(&self) -> isize {
        self.current_index.map(|i| i as isize).unwrap_or(-1)
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.current_index.and_then(|i| self.active_tracks.get(i))
    }

    pub fn is_shuffle_enabled(&self) -> bool {
        self.is_shuffle
    }

    pub fn repeat_mode(&self) -> RepeatMode {
        self.repeat_mode
    }

    pub fn has_next(&self) -> bool {
        let Some(idx) = self.current_index else {
            return false;
        };
        if self.active_tracks.is_empty() {
            return false;
        }
        matches!(self.repeat_mode, RepeatMode::All | RepeatMode::One)
            || idx + 1 < self.active_tracks.len()
    }

    pub fn has_previous(&self) -> bool {
        let Some(idx) = self.current_index else {
            return false;
        };
        if self.active_tracks.is_empty() {
            return false;
        }
        self.repeat_mode == RepeatMode::All || idx > 0
    }

    pub fn set_queue(&mut self, items: Vec<Track>, start_index: usize) {
        let mut seen = HashSet::new();
        self.original_tracks = items
            .into_iter()
            .filter(|t| seen.insert(t.id.clone()))
            .collect();

        if self.original_tracks.is_empty() {
            self.active_tracks.clear();
            self.current_index = None;
            return;
        }

        let safe_idx = start_index.min(self.original_tracks.len() - 1);
        if self.is_shuffle {
            let anchor = self.original_tracks[safe_idx].clone();
            let mut rest: Vec<Track> = self
                .original_tracks
                .iter()
                .enumerate()
                .filter_map(|(i, t)| (i != safe_idx).then(|| t.clone()))
                .collect();
            self.shuffle_slice(&mut rest);
            let mut next = Vec::with_capacity(rest.len() + 1);
            next.push(anchor);
            next.extend(rest);
            self.active_tracks = next;
            self.current_index = Some(0);
        } else {
            self.active_tracks = self.original_tracks.clone();
            self.current_index = Some(safe_idx);
        }
    }

    pub fn append_radio_tracks(&mut self, radio_tracks: Vec<Track>) {
        if radio_tracks.is_empty() {
            return;
        }
        let existing: HashSet<String> =
            self.original_tracks.iter().map(|t| t.id.clone()).collect();
        let mut new_ones: Vec<Track> = radio_tracks
            .into_iter()
            .filter(|t| !existing.contains(&t.id))
            .collect();
        if new_ones.is_empty() {
            return;
        }
        self.original_tracks.extend(new_ones.clone());
        if self.is_shuffle {
            self.shuffle_slice(&mut new_ones);
        }
        self.active_tracks.extend(new_ones);
    }

    pub fn play_next(&mut self, track: Track) {
        if let Some(existing_idx) = self.active_tracks.iter().position(|t| t.id == track.id) {
            if Some(existing_idx) == self.current_index {
                return;
            }
            self.active_tracks.remove(existing_idx);
            if let Some(cur) = self.current_index {
                if existing_idx < cur {
                    self.current_index = Some(cur - 1);
                }
            }
        }
        let insert_at = self
            .current_index
            .map(|c| (c + 1).min(self.active_tracks.len()))
            .unwrap_or(0);
        self.active_tracks.insert(insert_at, track.clone());
        if self.current_index.is_none() {
            self.current_index = Some(0);
        }
        if !self.original_tracks.iter().any(|t| t.id == track.id) {
            self.original_tracks.push(track);
        }
    }

    pub fn add_to_queue_end(&mut self, track: Track) {
        if self.active_tracks.iter().any(|t| t.id == track.id) {
            return;
        }
        self.active_tracks.push(track.clone());
        self.original_tracks.push(track);
        if self.current_index.is_none() {
            self.current_index = Some(0);
        }
    }

    pub fn remove_at(&mut self, index: usize) -> bool {
        if index >= self.active_tracks.len() {
            return false;
        }
        let removed = self.active_tracks.remove(index);
        self.original_tracks.retain(|t| t.id != removed.id);
        let was_current = Some(index) == self.current_index;

        self.current_index = if self.active_tracks.is_empty() {
            None
        } else if let Some(cur) = self.current_index {
            if index < cur {
                Some(cur - 1)
            } else if was_current {
                Some(cur.min(self.active_tracks.len() - 1))
            } else {
                Some(cur)
            }
        } else {
            None
        };
        was_current
    }

    pub fn move_item(&mut self, from_index: usize, to_index: usize) -> bool {
        let len = self.active_tracks.len();
        if from_index >= len || to_index >= len || from_index == to_index {
            return false;
        }
        let item = self.active_tracks.remove(from_index);
        self.active_tracks.insert(to_index, item);
        if let Some(cur) = self.current_index {
            self.current_index = Some(if cur == from_index {
                to_index
            } else if from_index < cur && to_index >= cur {
                cur - 1
            } else if from_index > cur && to_index <= cur {
                cur + 1
            } else {
                cur
            });
        }
        true
    }

    pub fn clear_inactive(&mut self) {
        if let Some(cur) = self.current_index.and_then(|i| self.active_tracks.get(i).cloned()) {
            self.active_tracks = vec![cur.clone()];
            self.original_tracks = vec![cur];
            self.current_index = Some(0);
        } else {
            self.active_tracks.clear();
            self.original_tracks.clear();
            self.current_index = None;
        }
    }

    pub fn select_index(&mut self, index: usize) -> Option<&Track> {
        if index >= self.active_tracks.len() {
            return None;
        }
        self.current_index = Some(index);
        self.current_track()
    }

    pub fn peek_next_track(&self, is_manual: bool) -> Option<&Track> {
        if self.active_tracks.is_empty() {
            return None;
        }
        if !is_manual && self.repeat_mode == RepeatMode::One {
            return self.current_track();
        }
        let cur = self.current_index?;
        if cur + 1 < self.active_tracks.len() {
            self.active_tracks.get(cur + 1)
        } else if self.repeat_mode == RepeatMode::All {
            self.active_tracks.first()
        } else {
            None
        }
    }

    pub fn advance_next(&mut self, is_manual: bool) -> Option<&Track> {
        if self.active_tracks.is_empty() {
            return None;
        }
        if !is_manual && self.repeat_mode == RepeatMode::One {
            return self.current_track();
        }
        let cur = self.current_index?;
        if cur + 1 < self.active_tracks.len() {
            self.current_index = Some(cur + 1);
            self.current_track()
        } else if self.repeat_mode == RepeatMode::All {
            self.current_index = Some(0);
            self.current_track()
        } else {
            None
        }
    }

    pub fn step_previous(&mut self) -> Option<&Track> {
        if self.active_tracks.is_empty() {
            return None;
        }
        let cur = self.current_index?;
        if cur > 0 {
            self.current_index = Some(cur - 1);
            self.current_track()
        } else if self.repeat_mode == RepeatMode::All {
            self.current_index = Some(self.active_tracks.len() - 1);
            self.current_track()
        } else {
            self.current_track()
        }
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        self.is_shuffle = !self.is_shuffle;
        let Some(current) = self.current_track().cloned() else {
            return self.is_shuffle;
        };
        if self.is_shuffle {
            let mut rest: Vec<Track> = self
                .original_tracks
                .iter()
                .filter(|t| t.id != current.id)
                .cloned()
                .collect();
            self.shuffle_slice(&mut rest);
            let mut next = Vec::with_capacity(rest.len() + 1);
            next.push(current);
            next.extend(rest);
            self.active_tracks = next;
            self.current_index = Some(0);
        } else {
            self.active_tracks = self.original_tracks.clone();
            self.current_index = self
                .active_tracks
                .iter()
                .position(|t| t.id == current.id)
                .or(Some(0));
        }
        self.is_shuffle
    }

    pub fn cycle_repeat_mode(&mut self) -> RepeatMode {
        self.repeat_mode = match self.repeat_mode {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        };
        self.repeat_mode
    }

    fn shuffle_slice<T>(&mut self, slice: &mut [T]) {
        if slice.len() <= 1 {
            return;
        }
        for i in (1..slice.len()).rev() {
            self.rng_state = self
                .rng_state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let j = ((self.rng_state >> 32) as usize) % (i + 1);
            slice.swap(i, j);
        }
    }
}
