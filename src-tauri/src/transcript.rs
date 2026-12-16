//! Live transcript: one open utterance per speaker accumulates final pieces plus the latest
//! interim text, and closes on Deepgram's end-of-speech signals.

use std::collections::HashMap;

use serde::Serialize;

use crate::{
    llm::prompt::TranscriptLine,
    stt::{Speaker, SttEvent},
};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SegmentView {
    pub id: u64,
    pub speaker: Speaker,
    pub final_text: String,
    pub interim_text: String,
    pub closed: bool,
    /// Unix ms of the last change (manual answers use "the last N seconds").
    pub at_ms: u64,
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
        self.apply_at(speaker, event, now_ms())
    }

    pub fn apply_at(&mut self, speaker: Speaker, event: &SttEvent, at_ms: u64) -> Option<SegmentView> {
        if let Some(seg) = self.open.get_mut(&speaker) {
            seg.at_ms = at_ms;
        }
        match event {
            SttEvent::Transcript { text, is_final, speech_final } => {
                let text = text.trim();
                if text.is_empty() && !self.open.contains_key(&speaker) {
                    return None;
                }
                let seg = self.open_or_new(speaker);
                seg.at_ms = at_ms;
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

    /// Removes the speaker's open utterance without a trace in the history.
    pub fn discard(&mut self, speaker: Speaker) -> Option<SegmentView> {
        let mut seg = self.open.remove(&speaker)?;
        seg.final_text.clear();
        seg.interim_text.clear();
        seg.closed = true;
        Some(seg)
    }

    /// All segments in creation order (closed first by id, then open ones).
    pub fn segments(&self) -> Vec<SegmentView> {
        let mut all: Vec<SegmentView> =
            self.closed.iter().chain(self.open.values()).cloned().collect();
        all.sort_by_key(|s| s.id);
        all
    }

    /// Finished utterances, oldest first; indices are stable until `clear`.
    pub fn closed_lines(&self) -> Vec<TranscriptLine> {
        self.closed.iter().map(line).collect()
    }

    /// Utterances still being spoken (final pieces so far plus interim text).
    pub fn open_lines(&self) -> Vec<TranscriptLine> {
        let mut open: Vec<&SegmentView> = self.open.values().collect();
        open.sort_by_key(|s| s.id);
        open.into_iter().map(line).filter(|l| !l.text.is_empty()).collect()
    }

    /// Lines (closed and open) changed at or after `since_ms`, in order.
    pub fn lines_since(&self, since_ms: u64) -> Vec<TranscriptLine> {
        self.segments().iter().filter(|s| s.at_ms >= since_ms).map(line).filter(|l| !l.text.is_empty()).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.closed.is_empty() && self.open_lines().is_empty()
    }

    /// Clears the transcript and returns what it was. Ids go on, so the two can be joined.
    pub fn take(&mut self) -> Self {
        Self { next_id: self.next_id, open: std::mem::take(&mut self.open), closed: std::mem::take(&mut self.closed) }
    }

    /// Puts a taken transcript back in front of what was said since. An utterance that was
    /// cut in two by the clearing stays two.
    pub fn put_back(&mut self, mut old: Self) {
        let mut cut: Vec<SegmentView> = old.open.drain().map(|(_, s)| s).collect();
        cut.sort_by_key(|s| s.id);
        for mut s in cut {
            s.final_text = line(&s).text;
            s.interim_text.clear();
            s.closed = true;
            if !s.final_text.is_empty() {
                old.closed.push(s);
            }
        }
        old.closed.append(&mut self.closed);
        self.closed = old.closed;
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
                at_ms: now_ms(),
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

fn line(s: &SegmentView) -> TranscriptLine {
    let text = match (s.final_text.is_empty(), s.interim_text.is_empty()) {
        (_, true) => s.final_text.clone(),
        (true, false) => s.interim_text.clone(),
        (false, false) => format!("{} {}", s.final_text, s.interim_text),
    };
    TranscriptLine { speaker: s.speaker, text }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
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
    fn a_taken_transcript_goes_back_in_front_of_what_was_said_since() {
        let mut s = TranscriptStore::default();
        s.apply(Them, &fin("Перше.", true));
        s.apply(Me, &fin("Я саме", false));
        s.apply(Me, &interim("кажу"));
        let old = s.take();
        assert!(s.is_empty() && !old.is_empty());
        s.apply(Them, &fin("Друге.", true));
        s.apply(Me, &interim("далі"));
        s.put_back(old);
        let all = s.segments();
        let texts: Vec<_> = all.iter().map(|x| line(x).text).collect();
        assert_eq!(texts, ["Перше.", "Я саме кажу", "Друге.", "далі"]);
        assert_eq!(s.closed_lines().len(), 3);
        assert!(all.windows(2).all(|w| w[0].id < w[1].id), "ids stay unique");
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
    fn a_discarded_utterance_leaves_nothing() {
        let mut s = TranscriptStore::default();
        assert_eq!(s.discard(Me), None);
        let a = s.apply(Me, &fin("луна", false)).unwrap();
        s.apply(Them, &interim("питання"));
        let b = s.discard(Me).unwrap();
        assert_eq!((b.id, b.closed, b.final_text.as_str()), (a.id, true, ""));
        assert_eq!(s.segments().len(), 1, "the other speaker is untouched");
        assert!(s.closed_lines().is_empty());
    }

    #[test]
    fn closed_and_open_lines_for_the_prompt() {
        let mut s = TranscriptStore::default();
        s.apply(Them, &fin("Перше питання?", true));
        s.apply(Me, &fin("Моя", false));
        s.apply(Me, &interim("відповідь"));
        let closed = s.closed_lines();
        assert_eq!(closed, vec![TranscriptLine { speaker: Them, text: "Перше питання?".into() }]);
        assert_eq!(s.open_lines(), vec![TranscriptLine { speaker: Me, text: "Моя відповідь".into() }]);
    }

    #[test]
    fn lines_since_uses_last_change_time() {
        let mut s = TranscriptStore::default();
        s.apply_at(Them, &fin("давно", true), 1_000);
        s.apply_at(Them, &fin("нещодавно", true), 60_000);
        s.apply_at(Me, &interim("зараз"), 61_000);
        let texts: Vec<_> = s.lines_since(30_000).into_iter().map(|l| l.text).collect();
        assert_eq!(texts, vec!["нещодавно", "зараз"]);
    }

    #[test]
    fn clear_resets() {
        let mut s = TranscriptStore::default();
        s.apply(Me, &fin("раз", true));
        s.apply(Them, &interim("два"));
        s.take();
        assert!(s.segments().is_empty());
        let v = s.apply(Them, &interim("три")).unwrap();
        assert_eq!(v.final_text, "");
        assert_eq!(v.interim_text, "три");
    }
}
