//! Transient controls for preserved SVG path data. Unlike the Pen tool's
//! single anchor run, every move and close remains in the command stream.

use std::fmt::Write;

use glam::DVec2;

use super::{segment_bounds, segments_from_tokens, serialize_segments, tokenize_path_impl};
use super::{Segment, SvgPathBounds};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvgPathControl {
    Anchor(usize),
    CubicOut(usize),
    CubicIn(usize),
    Quadratic(usize),
}

#[derive(Clone, Copy, Debug)]
enum Command {
    Move(usize),
    Line(usize),
    Cubic {
        from: usize,
        to: usize,
        out: DVec2,
        incoming: DVec2,
    },
    Quadratic {
        from: usize,
        to: usize,
        control: DVec2,
    },
    // Endpoints remain editable. SVG still owns the ellipse's radii,
    // rotation, large-arc flag and sweep. No cubic approximation is baked.
    Arc([f64; 5], usize),
    Close,
}

#[derive(Clone, Debug)]
pub(crate) struct Geometry {
    anchors: Vec<DVec2>,
    commands: Vec<Command>,
    pub bounds: SvgPathBounds,
}

impl Geometry {
    pub fn parse(d: &str) -> Option<Self> {
        use Segment::*;
        let segments = segments_from_tokens(&tokenize_path_impl(d, true)?)?;
        if !matches!(segments.first(), Some(Move(..))) {
            return None;
        }
        let bounds = finite_bounds(&segments)?;
        let mut anchors = Vec::new();
        let mut commands = Vec::with_capacity(segments.len());
        let mut current = 0;
        let mut start = 0;
        let mut cubic = None;
        let mut quad = None;
        let mut drawn = false;
        let point = DVec2::new;
        for (index, segment) in segments.iter().enumerate() {
            let here = anchors.get(current).copied().unwrap_or(DVec2::ZERO);
            let closes = matches!(segments.get(index + 1), Some(Close));
            let endpoint = |anchors: &mut Vec<DVec2>, end| {
                // An explicit last segment back to M followed by Z is one
                // joined point, not two coincident controls fighting for a hit.
                if closes && end == anchors[start] {
                    start
                } else {
                    anchors.push(end);
                    anchors.len() - 1
                }
            };
            let mut next_cubic = None;
            let mut next_quad = None;
            let command = match *segment {
                Move(x, y) => {
                    start = anchors.len();
                    anchors.push(point(x, y));
                    current = start;
                    Command::Move(start)
                }
                Close => {
                    current = start;
                    Command::Close
                }
                Line(x, y) => Command::Line(endpoint(&mut anchors, point(x, y))),
                HLine(x) => Command::Line(endpoint(&mut anchors, point(x, here.y))),
                VLine(y) => Command::Line(endpoint(&mut anchors, point(here.x, y))),
                Cubic(x1, y1, x2, y2, x, y) => {
                    next_cubic = Some(point(x2, y2));
                    Command::Cubic {
                        from: current,
                        to: endpoint(&mut anchors, point(x, y)),
                        out: point(x1, y1),
                        incoming: point(x2, y2),
                    }
                }
                SmoothCubic(x2, y2, x, y) => {
                    next_cubic = Some(point(x2, y2));
                    Command::Cubic {
                        from: current,
                        to: endpoint(&mut anchors, point(x, y)),
                        out: here * 2.0 - cubic.unwrap_or(here),
                        incoming: point(x2, y2),
                    }
                }
                Quad(x1, y1, x, y) => {
                    next_quad = Some(point(x1, y1));
                    Command::Quadratic {
                        from: current,
                        to: endpoint(&mut anchors, point(x, y)),
                        control: point(x1, y1),
                    }
                }
                SmoothQuad(x, y) => {
                    let control = here * 2.0 - quad.unwrap_or(here);
                    next_quad = Some(control);
                    Command::Quadratic {
                        from: current,
                        to: endpoint(&mut anchors, point(x, y)),
                        control,
                    }
                }
                Arc(rx, ry, rotation, large, sweep, x, y) => Command::Arc(
                    [rx, ry, rotation, large, sweep],
                    endpoint(&mut anchors, point(x, y)),
                ),
            };
            match command {
                Command::Move(_) | Command::Close => {}
                Command::Line(to)
                | Command::Cubic { to, .. }
                | Command::Quadratic { to, .. }
                | Command::Arc(_, to) => {
                    current = to;
                    drawn = true;
                }
            }
            if !anchors[current].as_vec2().is_finite()
                || next_cubic.is_some_and(|p| !p.as_vec2().is_finite())
                || next_quad.is_some_and(|p| !p.as_vec2().is_finite())
                || matches!(command, Command::Cubic { out, .. } if !out.as_vec2().is_finite())
            {
                return None;
            }
            commands.push(command);
            cubic = next_cubic;
            quad = next_quad;
        }
        drawn.then_some(Self {
            anchors,
            commands,
            bounds,
        })
    }

    pub fn anchors(&self) -> &[DVec2] {
        &self.anchors
    }

    pub fn handles(&self, anchor: usize) -> impl Iterator<Item = (SvgPathControl, DVec2)> + '_ {
        self.commands
            .iter()
            .enumerate()
            .flat_map(move |(n, command)| match *command {
                Command::Cubic {
                    from,
                    to,
                    out,
                    incoming,
                } => [
                    (from == anchor).then_some((SvgPathControl::CubicOut(n), out)),
                    (to == anchor).then_some((SvgPathControl::CubicIn(n), incoming)),
                ],
                Command::Quadratic { from, control, .. } => [
                    (from == anchor).then_some((SvgPathControl::Quadratic(n), control)),
                    None,
                ],
                _ => [None, None],
            })
            .flatten()
    }

    pub fn control_anchor(&self, control: SvgPathControl) -> Option<usize> {
        use SvgPathControl::*;
        match control {
            Anchor(n) => self.anchors.get(n).map(|_| n),
            CubicOut(n) => match self.commands.get(n)? {
                Command::Cubic { from, .. } => Some(*from),
                _ => None,
            },
            CubicIn(n) => match self.commands.get(n)? {
                Command::Cubic { to, .. } => Some(*to),
                _ => None,
            },
            Quadratic(n) => match self.commands.get(n)? {
                Command::Quadratic { from, .. } => Some(*from),
                _ => None,
            },
        }
    }

    pub fn move_control(&mut self, control: SvgPathControl, delta: DVec2) {
        use SvgPathControl::*;
        match control {
            Anchor(n) => {
                self.anchors[n] += delta;
                for command in &mut self.commands {
                    match command {
                        Command::Cubic {
                            from,
                            to,
                            out,
                            incoming,
                        } => {
                            if *from == n {
                                *out += delta;
                            }
                            if *to == n {
                                *incoming += delta;
                            }
                        }
                        Command::Quadratic { from, control, .. } if *from == n => {
                            *control += delta;
                        }
                        _ => {}
                    }
                }
            }
            CubicOut(n) => {
                if let Command::Cubic { out, .. } = &mut self.commands[n] {
                    *out += delta;
                }
            }
            CubicIn(n) => {
                if let Command::Cubic { incoming, .. } = &mut self.commands[n] {
                    *incoming += delta;
                }
            }
            Quadratic(n) => {
                if let Command::Quadratic { control, .. } = &mut self.commands[n] {
                    *control += delta;
                }
            }
        }
    }

    pub fn path_data(&mut self) -> Option<String> {
        let segments: Vec<Segment> = self
            .commands
            .iter()
            .map(|command| match *command {
                Command::Move(n) => Segment::Move(self.anchors[n].x, self.anchors[n].y),
                Command::Line(n) => Segment::Line(self.anchors[n].x, self.anchors[n].y),
                Command::Cubic {
                    to, out, incoming, ..
                } => {
                    let p = self.anchors[to];
                    Segment::Cubic(out.x, out.y, incoming.x, incoming.y, p.x, p.y)
                }
                Command::Quadratic { to, control, .. } => {
                    let p = self.anchors[to];
                    Segment::Quad(control.x, control.y, p.x, p.y)
                }
                Command::Arc([rx, ry, ang, large, sweep], to) => {
                    let p = self.anchors[to];
                    Segment::Arc(rx, ry, ang, large, sweep, p.x, p.y)
                }
                Command::Close => Segment::Close,
            })
            .collect();
        self.bounds = finite_bounds(&segments)?;
        Some(serialize_segments(&segments, 0.0, 0.0, |out, n| {
            let _ = write!(out, " {n}");
        }))
    }
}

fn finite_bounds(segments: &[Segment]) -> Option<SvgPathBounds> {
    let bounds = segment_bounds(segments)?;
    [bounds.x, bounds.y, bounds.w, bounds.h]
        .into_iter()
        .all(|n| (n as f32).is_finite())
        .then_some(bounds)
}
