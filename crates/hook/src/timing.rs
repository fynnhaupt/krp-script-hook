//! Times the laps of a kart that the game's server doesn't know, by the rules of the game; see
//! `docs/research/sessions.md`, "Laps".

use krp_script_hook_host::places::Ends;
use krp_script_hook_sdk::Vec3;

/// A line across the track.
#[derive(Clone, Copy, Debug)]
struct Line([Vec3; 2]);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Crossing {
    /// How much of the way was done, from 0 to 1
    part: f32,
    is_backwards: bool,
}

impl Line {
    /// Seen from above, as the game does it.
    fn crossing(self, from: Vec3, to: Vec3) -> Option<Crossing> {
        let Self([left, right]) = self;
        let across = (right.x - left.x, right.z - left.z);
        let way = (to.x - from.x, to.z - from.z);
        // How far a point is ahead of the line, times its length
        let ahead = |point: Vec3| across.0 * (point.z - left.z) - across.1 * (point.x - left.x);
        let (before, after) = (ahead(from), ahead(to));
        if before == after {
            return None;
        }
        let part = before / (before - after);
        let at = (from.x + part * way.0, from.z + part * way.1);
        let length = across.0 * across.0 + across.1 * across.1;
        let beside = ((at.0 - left.x) * across.0 + (at.1 - left.z) * across.1) / length;
        ((0.0..=1.0).contains(&part) && (0.0..=1.0).contains(&beside)).then_some(Crossing {
            part,
            is_backwards: after < before,
        })
    }
}

/// The lines of a track.
#[derive(Debug)]
pub struct Lines {
    finish: Line,
    splits: [Line; 2],
    speed_trap: Line,
    /// With their penalties in seconds
    checkpoints: Vec<(Line, f32)>,
}

impl Lines {
    pub fn new(
        [finish, first, second, speed_trap]: [Ends; 4],
        checkpoints: impl Iterator<Item = (Ends, f32)>,
    ) -> Self {
        Self {
            finish: Line(finish),
            splits: [Line(first), Line(second)],
            speed_trap: Line(speed_trap),
            checkpoints: checkpoints
                .map(|(line, penalty)| (Line(line), penalty))
                .collect(),
        }
    }
}

/// How laps count in the session.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rules {
    Race,
    /// With its length in seconds, if it has one
    Timed(Option<f32>),
}

/// Where a kart is at a time of the session, in seconds.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub time: f32,
    /// The middle of the front axle
    pub position: Vec3,
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LapDone {
    /// `0` without a valid one
    pub time: f32,
    /// The time of the session
    pub end: f32,
    pub splits: [f32; 2],
    pub speed: f32,
    /// For missed checkpoints in a race, in seconds
    pub penalty: f32,
}

/// What the game's server would tell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Report {
    /// The first lap has begun, at this time of the session.
    Started(f32),
    Split {
        index: i32,
        time: f32,
    },
    Speed(f32),
    Lap(LapDone),
}

/// A line that was crossed backwards has to be crossed back before it counts again.
fn counts(is_crossed_back: &mut bool, crossing: Option<Crossing>) -> Option<f32> {
    let crossing = crossing?;
    if crossing.is_backwards {
        *is_crossed_back = true;
        return None;
    }
    if std::mem::take(is_crossed_back) {
        return None;
    }
    Some(crossing.part)
}

/// What a kart has done in the running lap.
#[derive(Debug, Default)]
struct Progress {
    /// By the checkpoints of the track
    passed: Vec<bool>,
    splits: [Option<f32>; 2],
    speed: Option<f32>,
    is_split_crossed_back: [bool; 2],
    is_trap_crossed_back: bool,
}

#[derive(Debug, Default)]
pub struct Timer {
    last: Option<Sample>,
    /// The time of the session when the running lap began
    start: Option<f32>,
    is_finish_crossed_back: bool,
    /// The kart was off the track in the running lap, as in the pit
    was_away: bool,
    progress: Progress,
}

impl Timer {
    /// Begins the first lap without a line, as the green light does.
    pub fn begin(&mut self, time: f32) {
        self.start = Some(time);
        self.was_away = false;
        self.progress = Progress::default();
    }

    /// The kart isn't on the track, or no lap counts now.
    pub fn interrupt(&mut self) {
        self.last = None;
        self.was_away = true;
    }

    /// The kart has driven on.
    pub fn advance(&mut self, lines: &Lines, rules: Rules, now: Sample) -> Vec<Report> {
        let Some(last) = self.last.replace(now).filter(|last| is_driven(*last, now)) else {
            return vec![];
        };
        let crossing = |line: Line| line.crossing(last.position, now.position);
        let at = |part: f32, from: f32, to: f32| from + part * (to - from);
        let mut reports = vec![];

        let progress = &mut self.progress;
        let trap = counts(
            &mut progress.is_trap_crossed_back,
            crossing(lines.speed_trap),
        );
        if let (Some(part), Some(_)) = (trap, self.start) {
            let speed = at(part, last.speed, now.speed);
            progress.speed = Some(speed);
            reports.push(Report::Speed(speed));
        }
        for (index, line) in lines.splits.into_iter().enumerate() {
            let split = counts(&mut progress.is_split_crossed_back[index], crossing(line));
            if let (Some(part), Some(start)) = (split, self.start) {
                let time = at(part, last.time, now.time) - start;
                progress.splits[index] = Some(time);
                reports.push(Report::Split {
                    index: index as i32,
                    time,
                });
            }
        }
        progress.passed.resize(lines.checkpoints.len(), false);
        for (passed, (line, _)) in progress.passed.iter_mut().zip(&lines.checkpoints) {
            *passed |= crossing(*line).is_some_and(|crossing| !crossing.is_backwards);
        }
        if let Some(part) = counts(&mut self.is_finish_crossed_back, crossing(lines.finish)) {
            reports.extend(self.finish_lap(lines, rules, at(part, last.time, now.time)));
        }
        reports
    }

    fn finish_lap(&mut self, lines: &Lines, rules: Rules, end: f32) -> Option<Report> {
        let is_over = |time: f32| match rules {
            Rules::Timed(Some(length)) => time >= length,
            _ => false,
        };
        let Some(start) = self.start else {
            if is_over(end) {
                return None;
            }
            self.begin(end);
            return Some(Report::Started(end));
        };
        if is_over(start) {
            return None;
        }
        let Progress {
            passed,
            splits,
            speed,
            ..
        } = std::mem::take(&mut self.progress);
        let was_away = std::mem::take(&mut self.was_away);
        let is_race = rules == Rules::Race;
        let is_complete = splits.iter().all(Option::is_some) && speed.is_some();
        if is_race && (!is_complete || was_away) {
            // It counts as no lap, and its time runs on into the next one
            return None;
        }
        let mut missed = passed
            .iter()
            .zip(&lines.checkpoints)
            .filter(|(passed, _)| !**passed)
            .map(|(_, (_, penalty))| *penalty)
            .peekable();
        let is_clean = is_complete && !was_away && missed.peek().is_none();
        self.start = Some(end);
        Some(Report::Lap(LapDone {
            time: if is_race || is_clean {
                end - start
            } else {
                0.0
            },
            end,
            splits: splits.map(Option::unwrap_or_default),
            speed: speed.unwrap_or_default(),
            penalty: if is_race {
                missed.fold(0.0, |sum, penalty| sum + penalty)
            } else {
                0.0
            },
        }))
    }
}

/// Whether a kart can have driven from one place to the other, and wasn't put there.
fn is_driven(from: Sample, to: Sample) -> bool {
    /// In metres per second, and some metres for a kart that is pushed
    const FASTEST: f32 = 100.0;
    const LEEWAY: f32 = 2.0;
    let time = to.time - from.time;
    let way = to.position - from.position;
    time > 0.0 && way.x.hypot(way.z) < FASTEST * time + LEEWAY
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line across a straight along z, 10 m wide. Driving direction is +z.
    fn line(z: f32) -> Ends {
        [Vec3::new(-5.0, 0.0, z), Vec3::new(5.0, 0.0, z)]
    }

    /// The finish line is at 0, the splits at 10 and 20, the speed trap at 25, and checkpoints of 5
    /// and 6 seconds at 12 and 22.
    fn lines() -> Lines {
        let lines = [line(0.0), line(10.0), line(20.0), line(25.0)];
        Lines::new(lines, [(line(12.0), 5.0), (line(22.0), 6.0)].into_iter())
    }

    /// Drives through points along the straight, one second each. `None` puts the kart off the
    /// track; a point has its place beside the middle.
    struct Drive {
        timer: Timer,
        time: f32,
        rules: Rules,
    }

    impl Drive {
        fn new(rules: Rules) -> Self {
            Self {
                timer: Timer::default(),
                time: 0.0,
                rules,
            }
        }

        fn to(&mut self, points: &[(f32, f32)]) -> Vec<Report> {
            let lines = lines();
            let mut reports = vec![];
            for (x, z) in points {
                self.time += 1.0;
                let sample = Sample {
                    time: self.time,
                    position: Vec3::new(*x, 0.0, *z),
                    speed: *z,
                };
                reports.extend(self.timer.advance(&lines, self.rules, sample));
            }
            reports
        }

        /// From behind the finish line to the end of the straight, and back beside the track.
        fn lap(&mut self) -> Vec<Report> {
            self.to(&[
                (0.0, -5.0),
                (0.0, 5.0),
                (0.0, 15.0),
                (0.0, 30.0),
                (20.0, 30.0),
                (20.0, -5.0),
            ])
        }
    }

    fn laps(reports: &[Report]) -> Vec<LapDone> {
        reports
            .iter()
            .filter_map(|report| match report {
                Report::Lap(lap) => Some(*lap),
                _ => None,
            })
            .collect()
    }

    const TESTING: Rules = Rules::Timed(None);

    #[test]
    fn a_line_is_crossed_between_its_ends_only() {
        let crossing = |from: (f32, f32), to: (f32, f32)| {
            let point = |(x, z)| Vec3::new(x, 0.0, z);
            Line(line(0.0)).crossing(point(from), point(to))
        };
        let forwards = |part| {
            Some(Crossing {
                part,
                is_backwards: false,
            })
        };
        assert_eq!(crossing((0.0, -1.0), (0.0, 3.0)), forwards(0.25));
        assert!(crossing((0.0, 1.0), (0.0, -1.0)).unwrap().is_backwards);
        assert_eq!(crossing((6.0, -1.0), (6.0, 1.0)), None);
        assert_eq!(crossing((0.0, -3.0), (0.0, -1.0)), None);
        assert_eq!(crossing((-1.0, -1.0), (1.0, -1.0)), None);
    }

    #[test]
    fn a_lap_is_timed_between_two_samples() {
        let mut drive = Drive::new(TESTING);
        let reports = drive.lap();
        assert_eq!(reports[0], Report::Started(1.5));
        assert_eq!(
            reports[1..],
            [
                Report::Split {
                    index: 0,
                    time: 1.0
                },
                Report::Speed(25.0),
                Report::Split {
                    index: 1,
                    time: 2.0 + 1.0 / 3.0 - 0.5
                },
            ]
        );
        let lap = laps(&drive.lap())[0];
        assert_eq!((lap.time, lap.end), (6.0, 7.5));
        assert_eq!((lap.splits[0], lap.speed, lap.penalty), (1.0, 25.0, 0.0));
    }

    #[test]
    fn a_missed_checkpoint_costs_the_time_or_a_penalty() {
        // Around the first checkpoint, but over both splits
        let cut = [
            (0.0, -5.0),
            (0.0, 5.0),
            (0.0, 11.0),
            (8.0, 11.0),
            (8.0, 13.0),
            (0.0, 13.0),
            (0.0, 30.0),
            (20.0, 30.0),
            (20.0, -5.0),
            (0.0, -5.0),
            (0.0, 5.0),
        ];
        let mut testing = Drive::new(TESTING);
        let lap = laps(&testing.to(&cut))[0];
        assert_eq!((lap.time, lap.penalty), (0.0, 0.0));
        let mut race = Drive::new(Rules::Race);
        race.timer.begin(0.0);
        let lap = laps(&race.to(&cut))[0];
        assert_eq!((lap.end, lap.time, lap.penalty), (10.5, 10.5, 5.0));
    }

    #[test]
    fn a_race_begins_with_the_green_light_and_not_at_the_line() {
        let mut drive = Drive::new(Rules::Race);
        drive.timer.begin(0.0);
        // The first crossing is no lap: no split was passed
        assert!(laps(&drive.lap()).is_empty());
        let lap = laps(&drive.lap())[0];
        assert_eq!((lap.time, lap.end), (7.5, 7.5));
    }

    #[test]
    fn a_lap_without_splits_has_no_time() {
        let mut drive = Drive::new(TESTING);
        let around = [
            (0.0, -5.0),
            (0.0, 5.0),
            (20.0, 5.0),
            (20.0, -5.0),
            (0.0, -5.0),
            (0.0, 5.0),
        ];
        let lap = laps(&drive.to(&around))[0];
        assert_eq!((lap.time, lap.splits), (0.0, [0.0; 2]));
    }

    #[test]
    fn a_lap_through_the_pit_has_no_time() {
        let lap = |rules| {
            let mut drive = Drive::new(rules);
            drive.timer.begin(0.0);
            drive.to(&[(0.0, 5.0), (0.0, 15.0), (0.0, 30.0), (20.0, 30.0)]);
            drive.timer.interrupt();
            laps(&drive.to(&[(0.0, -5.0), (0.0, 5.0)]))
        };
        assert_eq!(lap(TESTING)[0].time, 0.0);
        assert!(lap(Rules::Race).is_empty());
    }

    #[test]
    fn a_line_crossed_backwards_is_crossed_back_first() {
        let mut drive = Drive::new(TESTING);
        assert!(drive.to(&[(0.0, 5.0), (0.0, -5.0), (0.0, 5.0)]).is_empty());
        assert_eq!(
            drive.to(&[(20.0, 5.0), (20.0, -5.0), (0.0, -5.0), (0.0, 5.0)]),
            [Report::Started(6.5)]
        );
    }

    #[test]
    fn a_lap_counts_if_it_began_in_time() {
        let mut drive = Drive::new(Rules::Timed(Some(7.0)));
        drive.lap();
        // Began at 1.5, ends at 7.5
        assert_eq!(laps(&drive.lap()).len(), 1);
        // Began after the end
        assert!(laps(&drive.lap()).is_empty());
        let mut late = Drive::new(Rules::Timed(Some(1.0)));
        assert!(late.lap().is_empty());
    }

    #[test]
    fn a_kart_that_is_put_somewhere_crosses_nothing() {
        let mut drive = Drive::new(TESTING);
        assert!(drive.to(&[(0.0, -5.0), (0.0, 500.0)]).is_empty());
        drive.to(&[(0.0, 490.0), (0.0, -5.0)]);
        drive.timer.interrupt();
        assert!(drive.to(&[(0.0, 5.0)]).is_empty());
    }
}
