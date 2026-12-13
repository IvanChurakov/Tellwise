//! Live transcript: one open utterance per speaker accumulates final pieces plus the latest
//! interim text, and closes on Deepgram's end-of-speech signals.

use std::collections::HashMap;

use serde::Serialize;

use crate::stt::{Speaker, SttEvent};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SegmentView {
    pub id: u64,
    pub speaker: Speaker,
    pub final_text: String,
    pub interim_text: String,
    pub closed: bool,
}

#[derive(Default)]
pub struct TranscriptStore {
    next_id: u64,
    open: HashMap<Speaker, SegmentView>,
    closed: Vec<SegmentView>,
}

impl TranscriptStore {
    /// Applies an STT event; returns the segment to upsert in the UI (by `id`), if any.
    /// A closed segment with empty `final_text` means "remove it".
    pub fn apply(&mut self, speaker: Speaker, event: &SttEvent) -> Option<SegmentView> {
        match event {
            SttEvent::Transcript { text, is_final, speech_final } => {
                let text = text.trim();
                if text.is_empty() && !self.open.contains_key(&speaker) {
                    return None;
                }
                let seg = self.open_or_new(speaker);
                if *is_final {
                    if !text.is_empty() {
                        if !seg.final_text.is_empty() {
                            seg.final_text.push(' ');
                        }
                        seg.final_text.push_str(text);
                    }
                    seg.interim_text.clear();
                } else {
                    seg.interim_text = text.to_owned();
                }
                if *is_final && *speech_final {
                    self.close(speaker)
                } else {
                    self.open.get(&speaker).cloned()
                }
            }
            SttEvent::UtteranceEnd => self.close(speaker),
            _ => None,
        }
    }

    /// All segments in creation order (closed first by id, then open ones).
    pub fn segments(&self) -> Vec<SegmentView> {
        let mut all: Vec<SegmentView> =
            self.closed.iter().chain(self.open.values()).cloned().collect();
        all.sort_by_key(|s| s.id);
        all
    }

    pub fn clear(&mut self) {
        self.open.clear();
        self.closed.clear();
    }

    fn open_or_new(&mut self, speaker: Speaker) -> &mut SegmentView {
        let next_id = &mut self.next_id;
        self.open.entry(speaker).or_insert_with(|| {
            *next_id += 1;
            SegmentView {
                id: *next_id,
                speaker,
                final_text: String::new(),
                interim_text: String::new(),
                closed: false,
            }
        })
    }

    /// Closes the speaker's open utterance. Pending interim text that never got a final result
    /// is dropped; an utterance left without final text is not kept in history.
    fn close(&mut self, speaker: Speaker) -> Option<SegmentView> {
        let mut seg = self.open.remove(&speaker)?;
        seg.interim_text.clear();
        seg.closed = true;
        if !seg.final_text.is_empty() {
            self.closed.push(seg.clone());
        }
        Some(seg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Speaker::{Me, Them};

    fn interim(t: &str) -> SttEvent {
        SttEvent::Transcript { text: t.into(), is_final: false, speech_final: false }
    }
    fn fin(t: &str, speech_final: bool) -> SttEvent {
        SttEvent::Transcript { text: t.into(), is_final: true, speech_final }
    }

    #[test]
    fn interim_then_final_then_speech_final() {
        let mut s = TranscriptStore::default();
        let a = s.apply(Them, &interim("як ти")).unwrap();
        assert_eq!((a.final_text.as_str(), a.interim_text.as_str(), a.closed), ("", "як ти", false));
        let b = s.apply(Them, &fin("Як ти", false)).unwrap();
        assert_eq!(b.id, a.id);
        assert_eq!((b.final_text.as_str(), b.interim_text.as_str()), ("Як ти", ""));
        let c = s.apply(Them, &fin("справляєшся?", true)).unwrap();
        assert_eq!(c.id, a.id);
        assert_eq!(c.final_text, "Як ти справляєшся?");
        assert!(c.closed);
    }

    #[test]
    fn interim_replaced_not_appended() {
        let mut s = TranscriptStore::default();
        s.apply(Me, &interim("hel"));
        let v = s.apply(Me, &interim("hello wor")).unwrap();
        assert_eq!(v.interim_text, "hello wor");
        assert_eq!(v.final_text, "");
    }

    #[test]
    fn speakers_independent() {
        let mut s = TranscriptStore::default();
        let me = s.apply(Me, &interim("я")).unwrap();
        let them = s.apply(Them, &interim("ти")).unwrap();
        assert_ne!(me.id, them.id);
        let me2 = s.apply(Me, &fin("я кажу", true)).unwrap();
        assert_eq!(me2.id, me.id);
        let them2 = s.apply(Them, &interim("ти кажеш")).unwrap();
        assert_eq!(them2.id, them.id);
        assert!(!them2.closed);
    }

    #[test]
    fn utterance_end_closes() {
        let mut s = TranscriptStore::default();
        let a = s.apply(Them, &fin("Розкажіть про себе", false)).unwrap();
        let b = s.apply(Them, &SttEvent::UtteranceEnd).unwrap();
        assert_eq!(b.id, a.id);
        assert!(b.closed);
        assert_eq!(s.apply(Them, &SttEvent::UtteranceEnd), None);
    }

    #[test]
    fn empty_final_with_speech_final_closes_without_text() {
        let mut s = TranscriptStore::default();
        let a = s.apply(Me, &interim("е-е")).unwrap();
        let b = s.apply(Me, &fin("", true)).unwrap();
        assert_eq!(b.id, a.id);
        assert!(b.closed);
        assert_eq!(b.final_text, "");
        assert_eq!(b.interim_text, "");
    }

    #[test]
    fn empty_events_without_open_segment_are_ignored() {
        let mut s = TranscriptStore::default();
        assert_eq!(s.apply(Me, &interim("  ")), None);
        assert_eq!(s.apply(Me, &fin("", true)), None);
        assert_eq!(s.apply(Me, &SttEvent::SpeechStarted), None);
        assert!(s.segments().is_empty());
    }

    #[test]
    fn new_utterance_gets_new_id() {
        let mut s = TranscriptStore::default();
        let a = s.apply(Them, &fin("Перше.", true)).unwrap();
        let b = s.apply(Them, &interim("Друге")).unwrap();
        assert_ne!(a.id, b.id);
        let all = s.segments();
        assert_eq!(all.iter().map(|v| v.id).collect::<Vec<_>>(), vec![a.id, b.id]);
    }

    #[test]
    fn closed_empty_segments_are_dropped_from_history() {
        let mut s = TranscriptStore::default();
        s.apply(Me, &interim("е-е"));
        s.apply(Me, &fin("", true));
        assert!(s.segments().is_empty());
    }

    #[test]
    fn clear_resets() {
        let mut s = TranscriptStore::default();
        s.apply(Me, &fin("раз", true));
        s.apply(Them, &interim("два"));
        s.clear();
        assert!(s.segments().is_empty());
        let v = s.apply(Them, &interim("три")).unwrap();
        assert_eq!(v.final_text, "");
        assert_eq!(v.interim_text, "три");
    }
}
