//! A fixed, synthetic sequence of aggregate counters. No external inputs or workers.
use super::super::{
    i18n::{self as m, Label},
    report::{ErrorCounts, Summary},
};
use super::task::{Source, Tab, Task};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Waiting,
    Playing,
    Paused,
    Stopped,
    Finished,
}

impl Phase {
    pub fn label(self) -> Label {
        match self {
            Self::Waiting => m::WAITING,
            Self::Playing => m::PLAYING,
            Self::Paused => m::PAUSED,
            Self::Stopped => m::STOPPED,
            Self::Finished => m::DONE,
        }
    }
}

pub struct Playback {
    pub phase: Phase,
    pub queued_while_paused: bool,
    position: Duration,
    pub speed: usize,
    clip: usize,
}
const SPEEDS: [f64; 5] = [0.25, 0.5, 1., 2., 4.];
const LENGTHS: [u64; 3] = [160, 125, 140];
const TOTALS: [u64; 3] = [29952, 16200, 24000];

impl Playback {
    pub fn new(clip: usize, preview: bool) -> Self {
        let index = clip % 3;
        let start = if preview { [66, 110, 0][index] } else { 0 };
        Self {
            phase: Phase::Playing,
            queued_while_paused: false,
            position: Duration::from_secs(start),
            speed: 2,
            clip: index,
        }
    }
    pub fn elapsed(&self) -> u64 {
        self.position.as_secs()
    }
    pub fn remaining(&self) -> u64 {
        ((LENGTHS[self.clip] as f64 - self.position.as_secs_f64()) / SPEEDS[self.speed]).ceil()
            as u64
    }
    pub fn speed_label(&self) -> String {
        format!("{}x", SPEEDS[self.speed])
    }
    fn value(&self, seconds: f64) -> u64 {
        let fraction = (seconds / LENGTHS[self.clip] as f64).clamp(0., 1.);
        // Vary the pace without allocating a synthetic record per event.
        let wave = (fraction * std::f64::consts::TAU * 8.).sin();
        ((fraction + 0.006 * wave) * TOTALS[self.clip] as f64).round() as u64
    }
    pub fn history(&self) -> Vec<u64> {
        let end = self.elapsed();
        (end.saturating_sub(59)..=end)
            .map(|s| self.value(s as f64) - self.value(s.saturating_sub(1) as f64))
            .collect()
    }
    pub fn rate(&self) -> u64 {
        if self.phase != Phase::Playing {
            return 0;
        }
        let t = self.position.as_secs_f64();
        ((self.value(t) - self.value(t - 1.)) as f64 * SPEEDS[self.speed]).round() as u64
    }
    pub fn frame(&self) -> Summary {
        self.at(self.position.as_secs_f64())
    }
    pub fn at(&self, seconds: f64) -> Summary {
        let total = TOTALS[self.clip];
        let n = self.value(seconds);
        let fixture = Summary::sample(self.clip);
        let matched = n * fixture.matched / fixture.requests;
        let errors = n * fixture.errors / fixture.requests;
        let timeout = errors * 5 / 8;
        let connect = errors / 4;
        Summary {
            total,
            completed: n,
            requests: n,
            matched,
            filtered: n - matched - errors,
            errors,
            skipped: 0,
            error_counts: Some(ErrorCounts {
                timeout,
                connect,
                dns: errors - timeout - connect,
                ..Default::default()
            }),
        }
    }
    pub fn advance(&mut self, elapsed: Duration) {
        if self.phase != Phase::Playing {
            return;
        }
        let end = Duration::from_secs(LENGTHS[self.clip]);
        self.position = (self.position + elapsed.mul_f64(SPEEDS[self.speed])).min(end);
        if self.position == end {
            self.phase = Phase::Finished
        }
    }
}

impl Task {
    pub fn play(&mut self, index: usize, preview: bool) {
        let clip = Playback::new(index, preview);
        self.source = Source::Sample(index);
        self.data = Some(clip.frame());
        self.playback = Some(clip);
        self.tab = Tab::Results;
        self.log(m::SIMULATED, false);
        self.log(m::PLAYING, false);
    }
    pub fn phase(&self) -> Option<Phase> {
        self.playback.as_ref().map(|p| p.phase)
    }
    pub fn in_progress(&self) -> bool {
        matches!(
            self.phase(),
            Some(Phase::Playing | Phase::Paused | Phase::Waiting)
        )
    }
    pub fn set_phase(&mut self, phase: Phase) {
        if let Some(p) = &mut self.playback {
            p.queued_while_paused = phase == Phase::Waiting && p.phase == Phase::Paused;
            p.phase = phase;
            self.log(phase.label(), phase == Phase::Stopped);
        }
    }
    pub fn speed_step(&mut self, step: isize) -> bool {
        let Some(p) = &mut self.playback else {
            return false;
        };
        let next = p.speed.saturating_add_signed(step).min(SPEEDS.len() - 1);
        if next == p.speed {
            return false;
        }
        p.speed = next;
        self.log(if step > 0 { m::FASTER } else { m::SLOWER }, false);
        true
    }
}

use super::super::action::Cmd;

impl super::app::App {
    pub fn advance_demos(&mut self, dt: Duration) -> bool {
        let mut dirty = false;
        let mut message = None;
        let reading = if self.manager.is_reading() {
            self.manager.active
        } else {
            None
        };
        for task in &mut self.manager.tasks {
            let Some(p) = task.playback.as_mut().filter(|p| p.phase == Phase::Playing) else {
                continue;
            };
            let milestone = p.elapsed() / 10;
            p.advance(dt);
            task.data = Some(p.frame());
            dirty = true;
            let done = p.phase == Phase::Finished;
            let step = p.elapsed() / 10 != milestone;
            if done || step {
                let label = if done { m::DONE } else { m::MILESTONE };
                task.log(label, false);
                if reading != Some(task.id) {
                    task.unread += 1;
                    if done {
                        message = Some((task.label(self.lang), m::DONE));
                    }
                }
            }
        }
        let started = self.manager.schedule();
        for id in started {
            if let Some(i) = self.manager.index(id) {
                let task = &mut self.manager.tasks[i];
                if reading != Some(id) {
                    task.unread += 1;
                }
                message = Some((task.label(self.lang), m::PLAYING));
                dirty = true;
            }
        }
        if let Some((name, label)) = message.filter(|_| self.notice.is_none()) {
            self.notify(format!("{}  {}", name, self.t(label)), false)
        }
        dirty
    }
    pub fn control_demo(&mut self, cmd: Cmd) {
        if matches!(cmd, Cmd::Pause | Cmd::PauseAll | Cmd::Stop) {
            let ids = self.manager.selection();
            let selected = |t: &Task| cmd == Cmd::PauseAll || ids.contains(&t.id);
            let pause = self
                .manager
                .tasks
                .iter()
                .any(|t| selected(t) && t.phase() == Some(Phase::Playing));
            for t in self
                .manager
                .tasks
                .iter_mut()
                .filter(|t| selected(t) && t.in_progress())
            {
                let phase = t.phase().unwrap();
                if cmd == Cmd::Stop {
                    t.set_phase(Phase::Stopped)
                } else if pause && phase == Phase::Playing {
                    t.set_phase(Phase::Paused)
                } else if !pause && phase == Phase::Paused {
                    t.set_phase(Phase::Playing)
                }
            }
            self.manager.schedule();
            return;
        }
        let Some(task) = self.manager.task_mut() else {
            return;
        };
        match cmd {
            Cmd::Faster | Cmd::Slower => {
                if task.speed_step(if cmd == Cmd::Faster { 1 } else { -1 }) {
                    let speed = task.playback.as_ref().unwrap().speed_label();
                    self.notify(format!("{}  {}", self.t(m::SPEED), speed), false);
                } else {
                    self.fail(m::EDGE)
                }
            }
            Cmd::Restart => {
                let Source::Sample(clip) = task.source else {
                    return;
                };
                let name = task.copied_name(self.lang, self.lang.t(m::COPY));
                let mut new = self.manager.fresh();
                new.name = name;
                new.play(clip, false);
                self.manager.append(new);
                self.manager.schedule();
                self.sidebar = false;
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thirty_thousand_frames_are_consistent_and_bounded() {
        for i in 0..3 {
            let mut clip = Playback::new(i, false);
            let mut prev = 0;
            for _ in 0..10000 {
                clip.advance(Duration::from_millis(20));
                let s = clip.frame();
                assert!(s.completed >= prev && s.completed <= s.total);
                assert_eq!(s.requests, s.matched + s.filtered + s.errors);
                assert!(s.number(7).is_some());
                prev = s.completed;
            }
            assert_eq!(clip.phase, Phase::Finished);
            assert_eq!(prev, TOTALS[clip.clip]);
            assert_eq!(clip.history().len(), 60);
        }
    }
    #[test]
    fn a_paused_demo_never_catches_up_on_resume() {
        let mut p = Playback::new(0, false);
        p.phase = Phase::Paused;
        p.advance(Duration::from_secs(60));
        assert_eq!(p.elapsed(), 0);
        p.phase = Phase::Playing;
        p.advance(Duration::from_secs(2));
        assert_eq!(p.elapsed(), 2);
        p.phase = Phase::Stopped;
        p.advance(Duration::from_secs(1));
        assert_eq!(p.elapsed(), 2);
    }
}
