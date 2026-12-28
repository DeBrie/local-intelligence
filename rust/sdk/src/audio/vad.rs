//! Energy and zero-crossing endpoint detector on 20 ms mono PCM16 frames.
//! Capture clients should supply echo-cancelled audio when using speakers.
use super::RATE;
use std::collections::VecDeque;

const FRAME: usize = RATE / 50;
const PRE_ROLL: usize = 12 * FRAME;
const END_FRAMES: usize = 30;
const MAX_UTTERANCE: usize = 30 * RATE;

#[derive(Default)]
pub(super) struct Vad {
    frame: Vec<i16>,
    lead: VecDeque<i16>,
    active: Vec<i16>,
    noise: f64,
    onset: usize,
    quiet: usize,
}

pub(super) enum Event {
    Start,
    End(Vec<i16>),
}

impl Vad {
    pub(super) fn push(&mut self, sample: i16) -> Option<Event> {
        self.frame.push(sample);
        if self.frame.len() < FRAME {
            return None;
        }
        let mean = self.frame.iter().map(|&v| f64::from(v)).sum::<f64>() / FRAME as f64;
        let energy = self
            .frame
            .iter()
            .map(|&v| (f64::from(v) - mean).powi(2))
            .sum::<f64>();
        let rms = (energy / FRAME as f64).sqrt();
        let crossings = self
            .frame
            .windows(2)
            .filter(|v| (f64::from(v[0]) > mean) != (f64::from(v[1]) > mean))
            .count();
        let voiced = rms >= (self.noise * 3.0).max(160.) && (2..=145).contains(&crossings);

        if self.active.is_empty() {
            self.lead.extend(self.frame.drain(..));
            self.lead.drain(..self.lead.len().saturating_sub(PRE_ROLL));
            if !voiced {
                self.onset = 0;
                // Bound adaptation so a loud transient cannot suppress the next turn.
                self.noise = 0.95 * self.noise + 0.05 * rms.min(450.);
                return None;
            }
            self.onset += 1;
            if self.onset >= 3 {
                self.onset = 0;
                self.active.extend(self.lead.drain(..));
                return Some(Event::Start);
            }
        } else {
            self.active.append(&mut self.frame);
            self.quiet = if voiced { 0 } else { self.quiet + 1 };
            if self.quiet >= END_FRAMES || self.active.len() >= MAX_UTTERANCE {
                // Keep 100 ms of tail for quiet consonants.
                self.active
                    .truncate(self.active.len() - self.quiet.saturating_sub(5) * FRAME);
                self.quiet = 0;
                return Some(Event::End(std::mem::take(&mut self.active)));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_dc_hiss_and_clicks_and_holds_a_short_pause() {
        let mut detector = Vad::default();
        let tone = |n: usize| if n % 60 < 30 { 1000 } else { -1000 };
        for i in 0..RATE {
            let sample = match i / FRAME {
                0..=10 => 900,
                11 => tone(i),
                12..=24 => {
                    if i % 2 == 0 {
                        2000
                    } else {
                        -2000
                    }
                }
                _ => 0,
            };
            assert!(detector.push(sample).is_none());
        }
        let events: Vec<_> = (0..52 * FRAME)
            .filter_map(|i| {
                detector.push(if matches!(i/FRAME, 0..=5 | 16..=21) {
                    tone(i)
                } else {
                    0
                })
            })
            .collect();
        assert_eq!(events.len(), 2);
        assert!(matches!(events[0], Event::Start));
        let Event::End(audio) = &events[1] else {
            panic!()
        };
        assert_eq!(audio.len(), PRE_ROLL + (22 - 3 + 5) * FRAME);
    }
}
