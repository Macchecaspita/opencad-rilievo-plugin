// SPDX-License-Identifier: GPL-3.0-only
//! The sketch in the result window: the computed rooms with every measure
//! drawn in the colour of its residual, so the one to measure again shows
//! at a glance. Host-free SVG text, unit-tested alone.

use crate::solve::{self, Meas, Solution, P2};
use crate::survey::{Kind, Measure, Survey};

/// Residual within half the tolerance.
pub const GREEN: &str = "#2e9e57";
/// Residual within the tolerance.
pub const ORANGE: &str = "#e08a00";
/// Residual over the tolerance.
pub const RED: &str = "#d23c3c";
/// No check: the measures are just enough, the residuals are all zero.
pub const GREY: &str = "#8a96a3";

const W: f64 = 640.0;
const MAX_H: f64 = 420.0;
const MARGIN: f64 = 34.0;
const LEGEND: f64 = 30.0;

/// The colour of measure `k`.
pub fn colour(sol: &Solution, k: usize, tol: f64) -> &'static str {
    if sol.redundancy == 0 {
        return GREY;
    }
    let r = sol.scaled.get(k).copied().unwrap_or(0.0).abs();
    if !(tol > 0.0) {
        GREEN
    } else if r > tol {
        RED
    } else if r > tol / 2.0 {
        ORANGE
    } else {
        GREEN
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn foot(p: P2, a: P2, b: P2) -> P2 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    if l2 <= 0.0 {
        return a;
    }
    let t = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2;
    [a[0] + t * d[0], a[1] + t * d[1]]
}

/// What a measure looks like on the sketch.
enum Mark {
    Line(P2, P2),
    Dot(P2),
}

fn mark(m: &Meas, pts: &[P2]) -> Option<Mark> {
    let p = |i: usize| pts.get(i).copied();
    Some(match m {
        Meas::Dist { i, j, .. } => Mark::Line(p(*i)?, p(*j)?),
        Meas::Perp { p: q, a, b, .. } => {
            let q = p(*q)?;
            Mark::Line(q, foot(q, p(*a)?, p(*b)?))
        }
        Meas::DistAt { p: a, q: b, .. } | Meas::Along { p: a, q: b, .. } => {
            if a.a.max(a.b).max(b.a).max(b.b) >= pts.len() {
                return None;
            }
            Mark::Line(a.eval(pts), b.eval(pts))
        }
        Meas::PerpAt { p: q, a, b, .. } => {
            if q.a.max(q.b) >= pts.len() {
                return None;
            }
            let q = q.eval(pts);
            Mark::Line(q, foot(q, p(*a)?, p(*b)?))
        }
        Meas::Angle { b, .. } => Mark::Dot(p(*b)?),
        Meas::Level { a, b, .. } => {
            let (a, b) = (p(*a)?, p(*b)?);
            Mark::Dot([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0])
        }
        Meas::Turn { .. } => return None,
    })
}

fn centroid(p: &[P2]) -> P2 {
    let n = p.len() as f64;
    let (x, y) = p.iter().fold((0.0, 0.0), |(x, y), q| (x + q[0], y + q[1]));
    let a = solve::signed_area(p);
    if a.abs() < 1e-12 {
        return [x / n, y / n];
    }
    let (mut cx, mut cy) = (0.0, 0.0);
    for i in 0..p.len() {
        let (q, r) = (p[i], p[(i + 1) % p.len()]);
        let c = q[0] * r[1] - r[0] * q[1];
        cx += (q[0] + r[0]) * c;
        cy += (q[1] + r[1]) * c;
    }
    [cx / (6.0 * a), cy / (6.0 * a)]
}

/// The legend's words: within half the tolerance, within it, over it, and
/// no check.
pub struct Words {
    pub half: String,
    pub within: String,
    pub over: String,
    pub no_check: String,
}

/// The sketch of a calculation, as a complete SVG document.
/// `show(k, residual)` writes the residual of measure `k` for the labels.
pub fn svg(survey: &Survey, sol: &Solution, measures: &[Measure], tol: f64, words: &Words, show: &dyn Fn(usize) -> String) -> String {
    let rooms: Vec<Vec<P2>> = (0..survey.rooms.len()).map(|r| survey.room_points(r, &sol.pts)).collect();
    let all: Vec<P2> = rooms.iter().flatten().copied().chain(sol.pts.iter().skip(sol.pts.len() - survey.outer).copied()).collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &all {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    let (dx, dy) = ((x1 - x0).max(1e-9), (y1 - y0).max(1e-9));
    let s = ((W - 2.0 * MARGIN) / dx).min((MAX_H - 2.0 * MARGIN) / dy);
    let h = dy * s + 2.0 * MARGIN + LEGEND;
    let ox = (W - dx * s) / 2.0;
    // Drawing y goes up, SVG y goes down.
    let tx = |p: P2| [ox + (p[0] - x0) * s, MARGIN + (y1 - p[1]) * s];
    let pt = |p: P2| {
        let q = tx(p);
        format!("{:.1},{:.1}", q[0], q[1])
    };
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{W:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {W:.0} {h:.0}\" font-family=\"sans-serif\">\
         <rect width=\"{W:.0}\" height=\"{h:.0}\" fill=\"#ffffff\"/>"
    );
    // The fixed outer perimeter, if any.
    if survey.outer >= 3 {
        let o: Vec<String> = sol.pts[sol.pts.len() - survey.outer..].iter().map(|p| pt(*p)).collect();
        out += &format!("<polygon points=\"{}\" fill=\"none\" stroke=\"#9aa6b2\" stroke-width=\"1\" stroke-dasharray=\"6 3\"/>", o.join(" "));
    }
    for r in &rooms {
        let p: Vec<String> = r.iter().map(|q| pt(*q)).collect();
        out += &format!("<polygon points=\"{}\" fill=\"#eef3f8\" stroke=\"#56636f\" stroke-width=\"1\"/>", p.join(" "));
    }
    // Measures: the good ones first, the worst on top.
    let mut order: Vec<usize> = (0..measures.len()).collect();
    order.sort_by(|a, b| sol.scaled.get(*a).copied().unwrap_or(0.0).abs().total_cmp(&sol.scaled.get(*b).copied().unwrap_or(0.0).abs()));
    let mut labels = String::new();
    // The room numbers keep their place: the labels go around them.
    let mut placed: Vec<[f64; 4]> = rooms.iter().enumerate().map(|(r, room)| rect(tx(centroid(room)), &(r + 1).to_string(), 15.0)).collect();
    for &k in &order {
        let m = &measures[k];
        let c = colour(sol, k, tol);
        match mark(&m.meas, &sol.pts) {
            Some(Mark::Line(a, b)) => {
                let (a, b) = (tx(a), tx(b));
                let (wd, dash) = match m.kind {
                    Kind::Side | Kind::Outer => (3.5, ""),
                    Kind::Diagonal => (2.0, " stroke-dasharray=\"7 4\""),
                    _ => (2.0, " stroke-dasharray=\"3 3\""),
                };
                out += &format!("<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{c}\" stroke-width=\"{wd}\" stroke-linecap=\"round\"{dash}/>", a[0], a[1], b[0], b[1]);
                if c == RED {
                    let text = format!("{} {}", m.name, show(k));
                    // Along the line, where it does not cover another label.
                    let spots: Vec<[f64; 2]> = [0.5, 0.35, 0.65, 0.25, 0.75, 0.15, 0.85].iter().map(|t| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]).collect();
                    let at = free_spot(&placed, &spots, &text, 12.0);
                    placed.push(rect(at, &text, 12.0));
                    labels += &label(at, &text, RED, 12.0, true);
                }
            }
            Some(Mark::Dot(p)) => {
                let p = tx(p);
                out += &format!("<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"5\" fill=\"{c}\" stroke=\"#ffffff\" stroke-width=\"1.5\"/>", p[0], p[1]);
                if c == RED {
                    let text = format!("{} {}", m.name, show(k));
                    let at = free_spot(&placed, &[[p[0], p[1] - 12.0], [p[0], p[1] + 12.0], [p[0], p[1] - 26.0]], &text, 12.0);
                    placed.push(rect(at, &text, 12.0));
                    labels += &label(at, &text, RED, 12.0, true);
                }
            }
            None => {}
        }
    }
    // Corner names, just outside their corner, and room numbers.
    let mut named = vec![false; sol.pts.len()];
    for (r, room) in rooms.iter().enumerate() {
        let c = tx(centroid(room));
        for (i, q) in room.iter().enumerate() {
            let Some(&g) = survey.point_of[r].get(i) else { continue };
            if std::mem::replace(&mut named[g], true) {
                continue;
            }
            let q = tx(*q);
            let (ux, uy) = (q[0] - c[0], q[1] - c[1]);
            let l = ux.hypot(uy).max(1e-9);
            out += &label([q[0] + ux / l * 10.0, q[1] + uy / l * 10.0], &survey.names[g], "#33404c", 10.0, false);
        }
    }
    for (r, room) in rooms.iter().enumerate() {
        out += &label(tx(centroid(room)), &(r + 1).to_string(), "#33404c", 15.0, true);
    }
    out += &labels;
    // Legend.
    let ly = h - LEGEND / 2.0;
    let items: Vec<(&str, &str)> = if sol.redundancy == 0 {
        vec![(GREY, words.no_check.as_str())]
    } else {
        vec![(GREEN, words.half.as_str()), (ORANGE, words.within.as_str()), (RED, words.over.as_str())]
    };
    let mut lx = 14.0;
    for (c, t) in items {
        out += &format!("<line x1=\"{lx:.1}\" y1=\"{ly:.1}\" x2=\"{:.1}\" y2=\"{ly:.1}\" stroke=\"{c}\" stroke-width=\"4\" stroke-linecap=\"round\"/>", lx + 22.0);
        out += &format!("<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12\" fill=\"#33404c\">{}</text>", lx + 30.0, ly + 4.0, esc(t));
        lx += 30.0 + t.chars().count() as f64 * 6.6 + 22.0;
    }
    out += "</svg>";
    out
}

/// The box a label takes: x0, y0, x1, y1.
fn rect(at: P2, text: &str, size: f64) -> [f64; 4] {
    let w = text.chars().count() as f64 * size * 0.6 / 2.0;
    [at[0] - w, at[1] - size * 0.7, at[0] + w, at[1] + size * 0.7]
}

/// The first of `spots` where the label covers no other.
fn free_spot(placed: &[[f64; 4]], spots: &[P2], text: &str, size: f64) -> P2 {
    let hit = |r: [f64; 4]| placed.iter().any(|p| r[0] < p[2] && p[0] < r[2] && r[1] < p[3] && p[1] < r[3]);
    spots.iter().copied().find(|s| !hit(rect(*s, text, size))).unwrap_or(spots[0])
}

fn label(at: P2, text: &str, colour: &str, size: f64, bold: bool) -> String {
    format!(
        "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{size}\"{} text-anchor=\"middle\" dominant-baseline=\"middle\" fill=\"{colour}\" stroke=\"#ffffff\" stroke-width=\"3\" paint-order=\"stroke\">{}</text>",
        at[0],
        at[1],
        if bold { " font-weight=\"bold\"" } else { "" },
        esc(text)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survey::Saved;

    fn words() -> Words {
        Words { half: "ok".into(), within: "tol".into(), over: "over".into(), no_check: "none".into() }
    }

    #[test]
    fn a_wrong_side_is_red_and_named() {
        let room = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]];
        let survey = Survey::new(vec![room]);
        let mut saved = Saved {
            sides: vec![],
            others: vec![],
            h: 0.2,
            tol: 0.02,
            dims: true,
            table: true,
            csv: false,
            csv_path: String::new(),
            constraints: vec![],
            openings: vec![],
            unit: 0,
            fill: false,
            replace: true,
            outer: String::new(),
            outer_t: String::new(),
            outer_walls: vec![],
            inner_walls: vec![],
            heights: vec![],
            areas: true,
            look: Default::default(),
        };
        let (sides, others) = survey.initial(3, &|v, d| format!("{v:.d$}"));
        saved.sides = sides;
        // A-B read 4.20 instead of 4.00; both diagonals measured.
        for (row, v) in saved.sides.iter_mut().zip(["4.20", "3.00", "4.00", "3.00"]) {
            row.resize(3, String::new());
            row[2] = v.into();
        }
        saved.others = others;
        saved.others[0].resize(4, String::new());
        saved.others[0][3] = "5.00".into();
        let other = if saved.others[0][0] == "A" || saved.others[0][1] == "A" { ["B", "D"] } else { ["A", "C"] };
        saved.others.push(vec![other[0].into(), other[1].into(), String::new(), "5.00".into()]);
        let p = survey.parse(&saved, &|t: &str| t.trim().parse().ok()).unwrap();
        let meas: Vec<Meas> = p.measures.iter().map(|m| m.meas).collect();
        let w = vec![1.0; meas.len()];
        let sol = solve::solve_network_fixed(&survey.points, &meas, &w, meas.len(), &survey.datum(), &survey.fixed()).unwrap();
        assert!(sol.redundancy > 0);
        let text = svg(&survey, &sol, &p.measures, 0.02, &words(), &|k| format!("{:+.3}", sol.residuals[k]));
        assert!(text.starts_with("<svg") && text.ends_with("</svg>"));
        assert!(text.contains(RED));
        assert!(text.contains("A-B") || text.contains("A–B"), "{text}");
        std::fs::write(std::env::temp_dir().join("rv_sketch_test.svg"), &text).unwrap();
    }
}
