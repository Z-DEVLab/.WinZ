//! Paths in the notation of SVG.
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::Vector2;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Move(f32, f32),
    Line(f32, f32),
    Curve([f32; 6]),
    Arc { rx: f32, ry: f32, turn: f32, large: bool, sweep: bool, x: f32, y: f32 },
    Close,
}

struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', ',', '\n']);
    }
    fn command(&mut self) -> Option<char> {
        self.skip();
        let c = self.rest.chars().next().filter(char::is_ascii_alphabetic)?;
        self.rest = &self.rest[1..];
        Some(c)
    }
    fn number(&mut self) -> Option<f32> {
        self.skip();
        let mut dot = false;
        let end = self
            .rest
            .char_indices()
            .find(|&(i, c)| match c {
                '0'..='9' => false,
                '-' | '+' => i != 0,
                '.' if !dot => {
                    dot = true;
                    false
                }
                _ => true,
            })
            .map_or(self.rest.len(), |(i, _)| i);
        let n = self.rest[..end].parse().ok()?;
        self.rest = &self.rest[end..];
        Some(n)
    }
    /// Flags of an arc may be written without anything between them.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = self.rest.chars().next().filter(|c| matches!(c, '0' | '1'))?;
        self.rest = &self.rest[1..];
        Some(c == '1')
    }
    fn numbers<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut out = [0.0; N];
        for n in &mut out {
            *n = self.number()?;
        }
        Some(out)
    }
}

fn parse(path: &str) -> Vec<Step> {
    let mut r = Reader { rest: path };
    let mut out = vec![];
    let (mut x, mut y, mut start) = (0.0, 0.0, (0.0, 0.0));
    let mut handle = None;
    let mut cmd = 'M';
    loop {
        match r.command() {
            Some(c) => cmd = c,
            None if r.rest.is_empty() => break,
            None => {}
        }
        let (dx, dy) = if cmd.is_ascii_lowercase() { (x, y) } else { (0.0, 0.0) };
        let mut next = None;
        let step = match cmd.to_ascii_uppercase() {
            'M' => r.numbers().map(|[a, b]| {
                start = (a + dx, b + dy);
                Step::Move(start.0, start.1)
            }),
            'L' => r.numbers().map(|[a, b]| Step::Line(a + dx, b + dy)),
            'H' => r.number().map(|a| Step::Line(a + dx, y)),
            'V' => r.number().map(|b| Step::Line(x, b + dy)),
            'C' => r.numbers().map(|[a, b, c, d, e, f]| Step::Curve([a + dx, b + dy, c + dx, d + dy, e + dx, f + dy])),
            'S' => r.numbers().map(|[c, d, e, f]| {
                let (a, b) = handle.map_or((x, y), |(hx, hy)| (2.0 * x - hx, 2.0 * y - hy));
                Step::Curve([a, b, c + dx, d + dy, e + dx, f + dy])
            }),
            'A' => (|| {
                let [rx, ry, turn] = r.numbers()?;
                let (large, sweep) = (r.flag()?, r.flag()?);
                let [a, b] = r.numbers()?;
                Some(Step::Arc { rx, ry, turn, large, sweep, x: a + dx, y: b + dy })
            })(),
            'Z' => Some(Step::Close),
            _ => None,
        };
        let Some(step) = step else { break };
        match step {
            Step::Move(a, b) | Step::Line(a, b) => (x, y) = (a, b),
            Step::Curve([_, _, c, d, a, b]) => {
                next = Some((c, d));
                (x, y) = (a, b);
            }
            Step::Arc { x: a, y: b, .. } => (x, y) = (a, b),
            Step::Close => (x, y) = start,
        }
        handle = next;
        // More points after a move are lines.
        cmd = match cmd {
            'M' => 'L',
            'm' => 'l',
            c => c,
        };
        let closed = step == Step::Close;
        out.push(step);
        if closed {
            r.skip();
            if !r.rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
                break;
            }
        }
    }
    out
}

pub(crate) fn build(path: &str, s: &ID2D1GeometrySink) {
    let at = |x, y| Vector2 { X: x, Y: y };
    let mut open = false;
    let mut start = at(0.0, 0.0);
    unsafe {
        for step in parse(path) {
            if let Step::Move(x, y) = step {
                if open {
                    s.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                start = at(x, y);
                open = false;
                continue;
            }
            if !open && step != Step::Close {
                s.BeginFigure(start, D2D1_FIGURE_BEGIN_FILLED);
                open = true;
            }
            match step {
                Step::Line(x, y) => s.AddLine(at(x, y)),
                Step::Curve([a, b, c, d, x, y]) => s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: at(a, b), point2: at(c, d), point3: at(x, y) }),
                Step::Arc { rx, ry, turn, large, sweep, x, y } => s.AddArc(&D2D1_ARC_SEGMENT {
                    point: at(x, y),
                    size: D2D_SIZE_F { width: rx, height: ry },
                    rotationAngle: turn,
                    sweepDirection: if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                    arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                }),
                Step::Close if open => {
                    s.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
                _ => {}
            }
        }
        if open {
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_drawing_programs_write() {
        assert_eq!(parse("M1 2h3v-4L5,6z"), [Step::Move(1.0, 2.0), Step::Line(4.0, 2.0), Step::Line(4.0, -2.0), Step::Line(5.0, 6.0), Step::Close]);
        assert_eq!(parse("M10.5 3.5h3.5l.5 2.5")[2], Step::Line(14.5, 6.0), "a number may start with its point");
        assert_eq!(parse("M0 0-1.5.5"), [Step::Move(0.0, 0.0), Step::Line(-1.5, 0.5)], "nothing between numbers");
    }
    #[test]
    fn arcs_may_glue_their_flags_together() {
        let arc = Step::Arc { rx: 2.0, ry: 2.0, turn: 0.0, large: false, sweep: true, x: 1.0, y: 4.0 };
        assert_eq!(parse("M1 0a2 2 0 0 1 0 4")[1], arc);
        assert_eq!(parse("M1 0a2 2 0 010 4")[1], arc);
    }
    #[test]
    fn a_smooth_curve_mirrors_the_handle_before_it() {
        assert_eq!(parse("M0 0C0 1 1 2 2 2S4 3 4 4")[2], Step::Curve([3.0, 2.0, 4.0, 3.0, 4.0, 4.0]));
    }
    #[test]
    fn nonsense_ends_the_path_without_hanging() {
        assert_eq!(parse("M1 1L2 2 ? 5"), [Step::Move(1.0, 1.0), Step::Line(2.0, 2.0)]);
        assert!(parse("").is_empty());
    }
}
