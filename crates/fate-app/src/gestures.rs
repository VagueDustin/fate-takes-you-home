// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! How the glyphs move: a lock's shackle drops, a fan's blades go round, the knobs on the settings
//! glyph slide along their rails.
//!
//! Slint can turn a whole path but not one stroke of it, so the outline of every frame is worked out
//! here and handed over as path commands.
//!
//! A gesture starts and ends at the glyph's own outline, and nothing is ever missing in between. A
//! glyph that vanished so as to draw itself back in looked like a fault, not a flourish.

use std::f64::consts::PI;

use fate_core::tile::Glyph;
use kurbo::{Affine, BezPath, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point, Vec2};

use crate::glyphs::{self, nav};

/// What one stroke does.
#[derive(Clone, Copy)]
enum Act {
    /// Goes this far and comes back.
    Shift(f64, f64),
    /// Goes round this many degrees and stays there, so it has to land on its own likeness.
    Turn((f64, f64), f64),
    /// Rocks to and fro about a point, less each time.
    Swing((f64, f64), f64),
    /// Grows about a point by these shares of its width and height, and comes back.
    Swell((f64, f64), f64, f64),
}

/// Which strokes do it, and between which moments of the gesture.
struct Cue(&'static [usize], f64, f64, Act);

enum Gesture {
    Cues(&'static [Cue]),
    /// Redrawn from its measurements, for strokes that have to change shape together.
    Drawn(fn(f64, f64) -> String),
}

use Act::{Shift, Swell, Swing, Turn};

const MIDDLE: (f64, f64) = (12.0, 12.0);

/// The outline of a glyph part of the way through its gesture. `at` runs from 0 to 1, and `vigour`
/// is 1 for the whole gesture and less for a hint of it.
pub(crate) fn pose(commands: &str, at: f64, vigour: f64) -> String {
    if at <= 0.0 || at >= 1.0 {
        return commands.to_owned();
    }
    let cues = match gesture(commands) {
        Gesture::Drawn(draw) => return draw(at, vigour),
        Gesture::Cues(cues) => cues,
    };
    let Ok(path) = BezPath::from_svg(commands) else {
        return commands.to_owned();
    };
    let mut posed = BezPath::new();
    for (index, mut figure) in figures(&path).into_iter().enumerate() {
        let doing = cues
            .iter()
            .filter(|cue| cue.0.contains(&index))
            .map(|Cue(_, from, to, act)| {
                act.placed(((at - from) / (to - from)).clamp(0.0, 1.0), vigour)
            })
            .fold(Affine::IDENTITY, |all, next| next * all);
        figure.apply_affine(doing);
        posed.extend(figure);
    }
    posed.to_svg()
}

/// The light that runs along every stroke of a glyph as it moves, as an outline of its own.
pub(crate) fn glint(commands: &str, at: f64, vigour: f64) -> String {
    /// How much of a stroke is lit at once.
    const LIT: f64 = 0.3;
    if at <= 0.0 || at >= 1.0 {
        return String::new();
    }
    let Ok(path) = BezPath::from_svg(&pose(commands, at, vigour)) else {
        return String::new();
    };
    let head = smooth(at) * (1.0 + LIT);
    let mut lit = BezPath::new();
    for figure in figures(&path) {
        lit.extend(part(&figure, head - LIT, head));
    }
    lit.to_svg()
}

impl Act {
    fn placed(self, p: f64, vigour: f64) -> Affine {
        match self {
            Shift(x, y) => Affine::translate(Vec2::new(x, y) * there_and_back(p) * vigour),
            Swell((x, y), wide, high) => {
                let by = there_and_back(p) * vigour;
                Affine::translate((x, y))
                    * Affine::scale_non_uniform(1.0 + wide * by, 1.0 + high * by)
                    * Affine::translate((-x, -y))
            }
            Swing((x, y), degrees) => Affine::rotate_about(
                (degrees * rocking(p) * vigour).to_radians(),
                Point::new(x, y),
            ),
            // Part of a turn would leave it crooked, so a hint of one is a nudge.
            Turn(about, degrees) if vigour < 1.0 => {
                Swing(about, 14.0 * degrees.signum()).placed(p, 1.0)
            }
            Turn((x, y), degrees) => {
                Affine::rotate_about((degrees * smooth(p)).to_radians(), Point::new(x, y))
            }
        }
    }
}

/// Out quickly and back slowly.
fn there_and_back(p: f64) -> f64 {
    (PI * p.powf(0.75)).sin()
}

/// To one side, to the other, and still.
fn rocking(p: f64) -> f64 {
    1.6 * (2.5 * PI * p).sin() * (1.0 - p).powi(2)
}

fn smooth(p: f64) -> f64 {
    p * p * (3.0 - 2.0 * p)
}

fn gesture(commands: &str) -> Gesture {
    if let Some(glyph) = Glyph::ALL
        .into_iter()
        .find(|&glyph| glyphs::path(glyph) == commands)
    {
        return Gesture::Cues(device(glyph));
    }
    match commands {
        nav::SETTINGS => Gesture::Drawn(sliders),
        nav::LAYOUT => Gesture::Drawn(widgets),
        // The star in the doorway turns, and the house takes a breath.
        nav::HOME => Gesture::Cues(&[
            Cue(&[2], 0.0, 0.85, Turn((12.0, 13.8), 180.0)),
            Cue(&[2], 0.1, 1.0, Swell((12.0, 13.8), 0.28, 0.28)),
            Cue(&[0], 0.0, 0.8, Swell((12.0, 20.5), 0.0, 0.1)),
        ]),
        // Clockwise, one after another, away from the middle.
        nav::EVERYTHING => Gesture::Cues(&[
            Cue(&[0], 0.0, 0.64, Shift(-1.5, -1.5)),
            Cue(&[1], 0.12, 0.76, Shift(1.5, -1.5)),
            Cue(&[3], 0.24, 0.88, Shift(1.5, 1.5)),
            Cue(&[2], 0.36, 1.0, Shift(-1.5, 1.5)),
        ]),
        // The palette rocks on its thumb hole and the paint jumps.
        nav::APPEARANCE => Gesture::Cues(&[
            Cue(&[1], 0.0, 0.5, Shift(-0.5, -1.8)),
            Cue(&[2], 0.1, 0.6, Shift(0.0, -1.9)),
            Cue(&[3], 0.2, 0.7, Shift(0.5, -1.9)),
            Cue(&[0, 1, 2, 3], 0.0, 1.0, Swing((14.8, 16.0), -16.0)),
        ]),
        // A key goes down, and the spark on it jumps.
        nav::SHORTCUTS => Gesture::Cues(&[
            Cue(&[0, 1], 0.0, 0.55, Shift(0.0, 1.5)),
            Cue(&[1], 0.2, 1.0, Swing((12.2, 12.0), 18.0)),
            Cue(&[1], 0.2, 0.9, Swell((12.2, 12.0), 0.25, 0.25)),
        ]),
        // The mark shakes its head over its own full stop.
        nav::HELP => Gesture::Cues(&[
            Cue(&[1], 0.0, 1.0, Swing((12.0, 14.4), 20.0)),
            Cue(&[2], 0.15, 0.7, Shift(0.0, 0.9)),
        ]),
        _ => Gesture::Cues(&[]),
    }
}

/// What a device's glyph does as the device comes on.
#[allow(clippy::too_many_lines, reason = "one short entry for each glyph")]
fn device(glyph: Glyph) -> &'static [Cue] {
    match glyph {
        Glyph::Light => &[
            Cue(&[0], 0.0, 0.8, Swell((12.0, 15.2), 0.14, 0.14)),
            Cue(&[1], 0.1, 0.8, Shift(0.0, 0.7)),
            Cue(&[2], 0.2, 0.9, Shift(0.0, 1.1)),
        ],
        Glyph::Switch => &[Cue(&[1], 0.0, 0.8, Shift(0.0, 3.8))],
        Glyph::Outlet => &[
            Cue(&[1], 0.0, 0.7, Swell(MIDDLE, -0.14, -0.14)),
            Cue(&[2, 3], 0.1, 1.0, Turn(MIDDLE, 180.0)),
        ],
        Glyph::Scene => &[
            Cue(&[0], 0.0, 0.9, Turn(MIDDLE, 90.0)),
            Cue(&[0], 0.1, 1.0, Swell(MIDDLE, 0.1, 0.1)),
        ],
        Glyph::Script => &[
            Cue(&[2], 0.0, 0.8, Shift(1.6, 0.0)),
            Cue(&[1], 0.2, 0.9, Shift(-0.6, 0.6)),
        ],
        // The arrow head goes with its ring, once round, and the spark stays.
        Glyph::Automation => &[
            Cue(&[0, 1], 0.0, 1.0, Turn(MIDDLE, 360.0)),
            Cue(&[2], 0.3, 1.0, Swell(MIDDLE, 0.15, 0.15)),
        ],
        Glyph::Blinds => &[
            Cue(&[3], 0.0, 0.7, Shift(0.0, -2.6)),
            Cue(&[4], 0.07, 0.8, Shift(0.0, -3.6)),
            Cue(&[5], 0.14, 0.9, Shift(0.0, -4.6)),
            Cue(&[6], 0.2, 1.0, Shift(0.0, -5.6)),
        ],
        Glyph::Garage => &[
            Cue(&[1], 0.2, 0.9, Shift(0.0, -0.8)),
            Cue(&[2], 0.1, 0.95, Shift(0.0, -2.2)),
            Cue(&[3], 0.0, 1.0, Shift(0.0, -3.6)),
        ],
        // Seen from in front, a door that opens gets narrower.
        Glyph::Door => &[Cue(&[0, 1], 0.0, 1.0, Swell((6.0, 12.0), -0.3, 0.0))],
        Glyph::Window => &[
            Cue(&[1], 0.0, 0.9, Shift(2.2, 0.0)),
            Cue(&[2], 0.1, 1.0, Shift(0.0, -2.2)),
        ],
        Glyph::Climate => &[
            Cue(&[2], 0.0, 1.0, Swing(MIDDLE, 48.0)),
            Cue(&[1], 0.1, 0.8, Swell(MIDDLE, 0.07, 0.07)),
        ],
        Glyph::Fan => &[Cue(&[0, 1, 2, 3], 0.0, 1.0, Turn(MIDDLE, 360.0))],
        // Up, and home with a click.
        Glyph::Lock => &[
            Cue(&[1], 0.0, 0.6, Shift(0.0, -2.0)),
            Cue(&[0, 2], 0.5, 1.0, Shift(0.0, 0.6)),
        ],
        Glyph::Speaker => &[
            Cue(&[1], 0.0, 0.6, Swell((12.0, 17.4), 0.2, 0.2)),
            Cue(&[1], 0.5, 1.0, Swell((12.0, 17.4), 0.12, 0.12)),
            Cue(&[2], 0.2, 0.8, Swell((12.0, 8.5), 0.7, 0.7)),
        ],
        Glyph::Television => &[
            Cue(&[0], 0.0, 0.7, Swell((12.0, 17.0), 0.06, -0.14)),
            Cue(&[1], 0.2, 0.9, Swell((12.0, 20.0), 0.3, 0.0)),
        ],
        Glyph::Vacuum => &[
            Cue(&[0, 1, 2], 0.0, 1.0, Turn(MIDDLE, 360.0)),
            Cue(&[0, 1, 2], 0.0, 1.0, Shift(1.2, 0.0)),
        ],
        Glyph::Humidity => &[
            Cue(&[0], 0.0, 0.5, Shift(0.0, -1.4)),
            Cue(&[0], 0.45, 1.0, Swell((12.0, 21.0), 0.12, -0.12)),
        ],
        // The handle goes round, seen from the side.
        Glyph::Valve => &[
            Cue(&[3], 0.0, 0.6, Swell((12.0, 7.0), -0.9, 0.0)),
            Cue(&[3], 0.55, 1.0, Swell((12.0, 7.0), -0.6, 0.0)),
        ],
        Glyph::Siren => &[
            Cue(&[0], 0.0, 1.0, Swing((12.0, 17.5), 7.0)),
            Cue(&[2], 0.1, 0.8, Shift(0.0, -1.3)),
            Cue(&[3], 0.1, 0.8, Shift(-1.0, -0.7)),
            Cue(&[4], 0.1, 0.8, Shift(1.0, -0.7)),
        ],
        Glyph::Camera => &[Cue(&[1], 0.0, 1.0, Swell((14.4, 12.0), 0.2, 0.2))],
        Glyph::Person => &[
            Cue(&[0], 0.0, 0.7, Shift(0.0, -1.2)),
            Cue(&[1], 0.15, 0.9, Swell((12.0, 20.4), 0.0, 0.14)),
        ],
        Glyph::Button => &[Cue(&[1], 0.0, 0.9, Swell(MIDDLE, -0.3, -0.3))],
        Glyph::Number => &[
            Cue(&[0, 1], 0.0, 0.8, Shift(1.0, 0.0)),
            Cue(&[2, 3], 0.15, 0.95, Shift(-0.9, 0.0)),
        ],
        Glyph::Select => &[Cue(&[2], 0.0, 0.8, Shift(0.0, 1.6))],
        Glyph::Text => &[Cue(&[1, 2, 3], 0.0, 0.9, Shift(5.6, 0.0))],
        // It rises in the tube.
        Glyph::Thermometer => &[Cue(&[1], 0.0, 1.0, Swell((12.0, 15.0), 0.0, 0.5))],
        Glyph::Power => &[
            Cue(&[0], 0.0, 0.4, Shift(0.6, -0.9)),
            Cue(&[0], 0.25, 1.0, Swing(MIDDLE, -13.0)),
        ],
        Glyph::Battery => &[
            Cue(&[2], 0.0, 0.7, Shift(0.0, -1.0)),
            Cue(&[3], 0.1, 0.9, Shift(0.0, -3.4)),
        ],
        Glyph::Gauge => &[Cue(&[1], 0.0, 1.0, Swing((12.0, 15.0), -52.0))],
        // One stride.
        Glyph::Motion => &[
            Cue(&[0, 1, 2, 3], 0.0, 1.0, Shift(1.6, -0.5)),
            Cue(&[2], 0.0, 1.0, Swing((10.5, 11.4), 16.0)),
            Cue(&[3], 0.0, 1.0, Swing((10.5, 11.4), -22.0)),
        ],
        Glyph::Update => &[Cue(&[1, 2], 0.0, 0.9, Shift(0.0, 2.4))],
        Glyph::Dot => &[Cue(&[0], 0.0, 1.0, Swell(MIDDLE, 0.25, 0.25))],
        Glyph::Generic => &[Cue(&[0], 0.0, 1.0, Swell(MIDDLE, 0.08, 0.08))],
    }
}

/// The settings glyph. Each knob slides along its rail, and the rail parts around it.
fn sliders(at: f64, vigour: f64) -> String {
    use std::fmt::Write;
    const REACH: f64 = 2.0;
    let mut path = String::new();
    // Where each knob rests, how far it goes, and when it sets out.
    for (y, rest, far, from) in [
        (7.0, 9.0, 6.5, 0.0),
        (12.0, 15.0, -7.5, 0.12),
        (17.0, 7.0, 8.0, 0.24),
    ] {
        let p = ((at - from) / 0.76).clamp(0.0, 1.0);
        let x = rest + far * there_and_back(p) * vigour;
        let (left, right) = (x - REACH, x + REACH);
        let _ = write!(
            path,
            "M3.5,{y} L{left:.3},{y} M{right:.3},{y} L20.5,{y} \
             M{left:.3},{y} A2,2 0 1 1 {right:.3},{y} A2,2 0 1 1 {left:.3},{y} Z "
        );
    }
    path
}

/// The layout glyph. The gaps between the widgets move, and the widgets take up the room.
fn widgets(at: f64, vigour: f64) -> String {
    use std::fmt::Write;
    let mut path = String::new();
    for (x, gap, far, from) in [(3.5, 12.5, -4.0, 0.0), (13.5, 8.5, 4.0, 0.16)] {
        let p = ((at - from) / 0.84).clamp(0.0, 1.0);
        let gap = gap + far * there_and_back(p) * vigour;
        let (right, below) = (x + 7.0, gap + 3.0);
        let _ = write!(
            path,
            "M{x},3.5 L{right},3.5 L{right},{gap:.3} L{x},{gap:.3} Z \
             M{x},{below:.3} L{right},{below:.3} L{right},20.5 L{x},20.5 Z "
        );
    }
    path
}

/// The separate strokes of a path.
fn figures(path: &BezPath) -> Vec<BezPath> {
    let mut all: Vec<BezPath> = Vec::new();
    for &element in path.elements() {
        match all.last_mut() {
            Some(figure) if !matches!(element, PathEl::MoveTo(_)) => figure.push(element),
            _ => all.push(BezPath::from_vec(vec![element])),
        }
    }
    all
}

/// The piece of one stroke between two shares of its length.
fn part(figure: &BezPath, from: f64, to: f64) -> BezPath {
    const CLOSE: f64 = 0.02;
    let segments: Vec<(PathSeg, f64)> = figure
        .segments()
        .map(|segment| (segment, segment.arclen(CLOSE)))
        .collect();
    let whole: f64 = segments.iter().map(|(_, length)| length).sum();
    let mut piece = BezPath::new();
    // A dot has no length for light to run along.
    if whole < 1.0 {
        return piece;
    }
    let (from, to) = (from.max(0.0) * whole, to.min(1.0) * whole);
    let mut passed = 0.0;
    let mut last: Option<Point> = None;
    for (segment, length) in segments {
        let (start, end) = ((from - passed).max(0.0), (to - passed).min(length));
        passed += length;
        if end - start < 1e-3 {
            continue;
        }
        let cut =
            segment.subsegment(segment.inv_arclen(start, CLOSE)..segment.inv_arclen(end, CLOSE));
        if last.is_none() {
            piece.move_to(cut.start());
        }
        last = Some(cut.end());
        piece.push(cut.as_path_el());
    }
    piece
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Shape;

    fn every_outline() -> Vec<&'static str> {
        Glyph::ALL
            .into_iter()
            .map(glyphs::path)
            .chain(nav::ALL)
            .collect()
    }

    /// The box around each stroke, from left to right: two that have changed places look the same.
    fn boxes(commands: &str) -> Vec<kurbo::Rect> {
        let mut boxes: Vec<kurbo::Rect> = figures(&BezPath::from_svg(commands).expect("a path"))
            .iter()
            .map(Shape::bounding_box)
            .collect();
        boxes.sort_by_key(|b| [b.x0, b.y0, b.x1, b.y1].map(|edge| (edge * 10.0).round() as i64));
        boxes
    }

    fn furthest(a: &[kurbo::Rect], b: &[kurbo::Rect]) -> f64 {
        a.iter()
            .zip(b)
            .flat_map(|(a, b)| [a.x0 - b.x0, a.y0 - b.y0, a.x1 - b.x1, a.y1 - b.y1])
            .fold(0.0, |most, gap| gap.abs().max(most))
    }

    #[test]
    fn every_glyph_has_a_gesture_of_its_own() {
        for outline in every_outline() {
            let count = boxes(outline).len();
            match gesture(outline) {
                Gesture::Drawn(_) => {}
                Gesture::Cues(cues) => {
                    assert!(!cues.is_empty(), "{outline} stands still");
                    for Cue(strokes, from, to, _) in cues {
                        assert!(strokes.iter().all(|stroke| *stroke < count), "{outline}");
                        assert!(0.0 <= *from && from < to && *to <= 1.0, "{outline}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_gesture_leaves_and_returns_without_a_jump() {
        for outline in every_outline() {
            for vigour in [0.4, 1.0] {
                // A redrawn glyph has its strokes in another order, so it is compared with itself.
                let rest = boxes(&pose(outline, 1e-9, vigour));
                let gap = furthest(&rest, &boxes(&pose(outline, 1.0 - 1e-9, vigour)));
                assert!(gap < 0.05, "{outline} jumps by {gap}");
                let whole = |boxes: &[kurbo::Rect]| {
                    boxes
                        .iter()
                        .copied()
                        .reduce(|all, next| all.union(next))
                        .into_iter()
                        .collect::<Vec<_>>()
                };
                let gap = furthest(&whole(&rest), &whole(&boxes(outline)));
                assert!(gap < 0.05, "{outline} is {gap} out");
            }
        }
    }

    #[test]
    fn nothing_leaves_the_frame_or_goes_missing() {
        for outline in every_outline() {
            let count = boxes(&pose(outline, 1e-9, 1.0)).len();
            for step in 1..40 {
                let now = boxes(&pose(outline, f64::from(step) / 40.0, 1.0));
                assert_eq!(now.len(), count);
                for stroke in now {
                    let inside = stroke.x0 > -0.5
                        && stroke.y0 > -0.5
                        && stroke.x1 < 24.5
                        && stroke.y1 < 24.5;
                    assert!(inside, "{outline} reaches {stroke:?} at {step}/40");
                }
            }
        }
    }

    #[test]
    fn light_runs_from_one_end_of_a_stroke_to_the_other() {
        let line = "M0,12 L20,12";
        let lit = |at| boxes(&glint(line, at, 1.0))[0];
        assert!(lit(0.2).x0 < 0.01 && lit(0.2).x1 < 4.0);
        assert!((lit(0.5).width() - 6.0).abs() < 0.1);
        assert!((lit(0.9).x1 - 20.0).abs() < 0.01);
        assert_eq!(glint(line, 1.0, 1.0), "");
    }

    #[test]
    fn commands_that_make_no_sense_are_left_alone() {
        assert_eq!(pose("not a path", 0.5, 1.0), "not a path");
        assert_eq!(glint("not a path", 0.5, 1.0), "");
        assert_eq!(pose("", 0.5, 1.0), "");
    }
}
