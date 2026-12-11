// SPDX-License-Identifier: GPL-3.0-only
//! Measures with the mouse: the sides of the rooms and their diagonals are
//! shown in brown; a click on one opens a small window asking for its
//! measure, and once given the segment turns green with the measure written
//! at its middle. A click near a corner starts a line to another corner: an
//! extra diagonal (or a measure between rooms), drawn on a layer of its own.
//!
//! The coloured segments are only a preview (nothing is drawn for them).
//! The measures written on the segments and the extra diagonals are real
//! entities on two provisional layers, deleted when the tool ends — with
//! Enter (back to the measures window) or with Esc.
//!
//! The geometry (segments, hits, where the texts go) is host-free and
//! unit-tested; the host side follows the usual hand-over: interactive
//! callbacks get no `HostApi`, so a step that has to touch the drawing
//! hands the tool to a one-word command that runs with full host access
//! and starts the tool again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ocs_plugin_api::dialog::{DialogControl, DialogDef, DialogResponse, DialogValue};
use ocs_plugin_api::host::codec;
use ocs_plugin_api::host::codec::entities::AttachmentPoint;
use ocs_plugin_api::host::codec::{EntityType, Handle};
use ocs_plugin_api::host::{CommandStep, HostApi, InteractiveCommand, InteractiveInputKind, NumberKind, PluginRequestSender, PreviewWire};
use ocs_plugin_api::ipc::protocol::PluginRequest;

use crate::commands;
use crate::solve::{self, P2};
use crate::survey::{self, Saved, Survey};
use crate::tools;

/// Provisional layer of the measures written on the segments.
pub const LAYER_TEXT: &str = "RILIEVO_PROVV_MISURE";
/// Provisional layer of the extra diagonals traced with the mouse.
pub const LAYER_DIAG: &str = "RILIEVO_PROVV_DIAGONALI";

/// Not measured yet.
const BROWN: [f32; 4] = [0.63, 0.40, 0.18, 1.0];
/// Measured.
const GREEN: [f32; 4] = [0.15, 0.72, 0.30, 1.0];
/// Under the cursor: what a click would take.
const HOVER: [f32; 4] = [0.25, 0.85, 1.0, 1.0];
/// True colour of the measures written on the drawing (same green).
const TEXT_RGB: (u8, u8, u8) = (38, 184, 77);
/// True colour of the extra diagonals (same brown as the preview).
const DIAG_RGB: (u8, u8, u8) = (161, 102, 46);

/// Text height: this share of the shortest measured segment…
const TEXT_SHARE: f64 = 0.10;
/// …but never less than this, in metres (short niches, door jambs).
const TEXT_MIN_M: f64 = 0.04;

// ── Segments (host-free) ────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegKind {
    /// Row of `Saved::sides`.
    Side,
    /// Row of `Saved::others` (a diagonal, or a measure between rooms).
    Other,
}

/// One segment that can be measured.
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub kind: SegKind,
    /// Row in `Saved::sides` or `Saved::others`.
    pub row: usize,
    /// Global points (see `Survey::points`).
    pub pa: usize,
    pub pb: usize,
    pub a: P2,
    pub b: P2,
    /// Room it runs along (sides) or inside (diagonals), when known.
    pub room: Option<usize>,
    /// Display name, "B–C".
    pub name: String,
    /// Not one of the diagonals the plugin proposes: drawn as a provisional
    /// line so it can be seen.
    pub extra: bool,
}

impl Seg {
    pub fn len(&self) -> f64 {
        solve::dist(self.a, self.b)
    }

    pub fn mid(&self) -> P2 {
        [(self.a[0] + self.b[0]) / 2.0, (self.a[1] + self.b[1]) / 2.0]
    }

    /// The measure typed for it, as typed ("" when none).
    pub fn typed<'a>(&self, saved: &'a Saved) -> &'a str {
        let (rows, col) = match self.kind {
            SegKind::Side => (&saved.sides, 2),
            SegKind::Other => (&saved.others, 3),
        };
        rows.get(self.row).and_then(|r| r.get(col)).map(|s| s.trim()).unwrap_or("")
    }

    pub fn measured(&self, saved: &Saved) -> Option<f64> {
        commands::parse_num(self.typed(saved)).filter(|v| *v > 0.0)
    }
}

/// First row of room `r` in the sides table.
fn offset(survey: &Survey, r: usize) -> usize {
    survey.rooms[..r].iter().map(|x| x.len()).sum()
}

/// Every side of every room, then every row of "other measures" whose two
/// ends are corners (diagonals, and measures between rooms).
pub fn segments(survey: &Survey, saved: &Saved) -> Vec<Seg> {
    let mut out = Vec::new();
    for (r, room) in survey.rooms.iter().enumerate() {
        let n = room.len();
        let off = offset(survey, r);
        for i in 0..n {
            let j = (i + 1) % n;
            let (pa, pb) = (survey.point_of[r][i], survey.point_of[r][j]);
            let name = saved
                .sides
                .get(off + i)
                .and_then(|row| row.first())
                .cloned()
                .unwrap_or_else(|| format!("{}–{}", survey.corner(r, i), survey.corner(r, j)));
            out.push(Seg { kind: SegKind::Side, row: off + i, pa, pb, a: room[i], b: room[j], room: Some(r), name, extra: false });
        }
    }
    let proposed: Vec<(usize, usize)> = survey
        .rooms
        .iter()
        .enumerate()
        .flat_map(|(r, room)| solve::suggested_diagonals(room).into_iter().map(move |(i, j)| (r, i, j)))
        .map(|(r, i, j)| (survey.point_of[r][i], survey.point_of[r][j]))
        .collect();
    for (k, row) in saved.others.iter().enumerate() {
        let (Some(ca), Some(cb)) = (row.first().and_then(|s| survey.parse_corner(s)), row.get(1).and_then(|s| survey.parse_corner(s))) else { continue };
        let (pa, pb) = (survey.point_of[ca.0][ca.1], survey.point_of[cb.0][cb.1]);
        if pa == pb {
            continue;
        }
        let room = (ca.0 == cb.0).then_some(ca.0);
        let extra = !proposed.iter().any(|&(x, y)| (x, y) == (pa, pb) || (y, x) == (pa, pb));
        out.push(Seg {
            kind: SegKind::Other,
            row: k,
            pa,
            pb,
            a: survey.points[pa],
            b: survey.points[pb],
            room,
            name: format!("{}–{}", row[0].trim(), row[1].trim()),
            extra,
        });
    }
    out
}

/// Distance from `p` to the segment a–b.
fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    solve::dist(p, tools::seg_foot(p, a, b))
}

/// Longest side of all the rooms.
fn longest(survey: &Survey) -> f64 {
    survey.rooms.iter().flat_map(|p| (0..p.len()).map(move |i| solve::dist(p[i], p[(i + 1) % p.len()]))).fold(0.0f64, f64::max)
}

/// The segment a click at `p` takes: the nearest, if near enough.
pub fn seg_at(segs: &[Seg], survey: &Survey, p: P2) -> Option<usize> {
    let reach = longest(survey) * 0.12;
    segs.iter()
        .enumerate()
        .map(|(k, s)| (k, seg_dist(p, s.a, s.b)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .map(|(k, _)| k)
}

/// How near a corner a click must be to start a line from it: a fifth of
/// the shortest side meeting there.
fn corner_reach(survey: &Survey, pt: usize) -> f64 {
    let mut best = f64::MAX;
    for (r, room) in survey.rooms.iter().enumerate() {
        let n = room.len();
        for i in 0..n {
            if survey.point_of[r][i] != pt {
                continue;
            }
            for j in [(i + 1) % n, (i + n - 1) % n] {
                best = best.min(solve::dist(room[i], room[j]));
            }
        }
    }
    if best == f64::MAX { 0.0 } else { best * 0.2 }
}

/// The corner (global point) a click at `p` is on, if near enough.
pub fn corner_at(survey: &Survey, p: P2) -> Option<usize> {
    (0..survey.points.len())
        .map(|k| (k, solve::dist(p, survey.points[k])))
        .filter(|&(k, d)| d <= corner_reach(survey, k))
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .map(|(k, _)| k)
}

/// The corner nearest `p` (for the end of a line), other than `not`.
pub fn nearest_corner(survey: &Survey, p: P2, not: usize) -> Option<usize> {
    (0..survey.points.len()).filter(|&k| k != not).min_by(|&x, &y| solve::dist(p, survey.points[x]).total_cmp(&solve::dist(p, survey.points[y])))
}

/// Height of the measures written on the segments: 10 % of the shortest
/// measured segment, never below 4 cm. `None` while nothing is measured.
pub fn text_height(segs: &[Seg], saved: &Saved) -> Option<f64> {
    let shortest = segs.iter().filter_map(|s| s.measured(saved)).fold(f64::MAX, f64::min);
    if shortest == f64::MAX {
        return None;
    }
    let min = TEXT_MIN_M / survey::unit_factor(saved.unit);
    Some((shortest * TEXT_SHARE).max(min))
}

/// Where the measure of `s` goes: at the middle of the segment, just beside
/// it (inside the room for a side), turned along it and readable (never
/// upside down). Returns (insertion point, rotation in radians).
pub fn text_place(s: &Seg, survey: &Survey, h: f64) -> (P2, f64) {
    let (dx, dy) = (s.b[0] - s.a[0], s.b[1] - s.a[1]);
    let l = dx.hypot(dy).max(1e-12);
    let (ux, uy) = (dx / l, dy / l);
    // Left of a→b.
    let mut n = [-uy, ux];
    if let (SegKind::Side, Some(r)) = (s.kind, s.room) {
        // A room drawn clockwise has its inside on the right.
        if solve::signed_area(&survey.rooms[r]) < 0.0 {
            n = [uy, -ux];
        }
    }
    let m = s.mid();
    let at = [m[0] + n[0] * h * 0.75, m[1] + n[1] * h * 0.75];
    let mut rot = uy.atan2(ux);
    if rot > std::f64::consts::FRAC_PI_2 + 1e-9 {
        rot -= std::f64::consts::PI;
    } else if rot <= -std::f64::consts::FRAC_PI_2 + 1e-9 {
        rot += std::f64::consts::PI;
    }
    (at, rot)
}

// ── The tool ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Click a segment (or a corner to start a line).
    Pick,
    /// A line from this corner: click the other end.
    Line(usize),
    /// The window asking the measure of this segment.
    Value(usize),
}

pub struct MouseTool {
    handles: Vec<Handle>,
    survey: Survey,
    saved: Saved,
    z: f64,
    segs: Vec<Seg>,
    phase: Phase,
    msg: Option<String>,
    /// The provisional entities on the drawing now.
    temp: Vec<Handle>,
    /// To delete them when the tool is dropped by Esc (no `HostApi` then).
    sender: Option<Arc<dyn PluginRequestSender>>,
    /// Handed over to a command that starts it again: keep the entities.
    handed: bool,
    /// Command-line mode: `?` typed, the window asks this one measure.
    window: bool,
}

impl Clone for MouseTool {
    fn clone(&self) -> Self {
        MouseTool {
            handles: self.handles.clone(),
            survey: self.survey.clone(),
            saved: self.saved.clone(),
            z: self.z,
            segs: self.segs.clone(),
            phase: self.phase,
            msg: self.msg.clone(),
            temp: self.temp.clone(),
            sender: self.sender.clone(),
            handed: false,
            window: self.window,
        }
    }
}

impl Drop for MouseTool {
    fn drop(&mut self) {
        if self.handed || self.temp.is_empty() {
            return;
        }
        // Esc (or another command): delete the provisional measures and
        // lines. The runner is answering the host right now, so the
        // requests go from a thread of their own.
        let Some(sender) = self.sender.take() else { return };
        let hs = std::mem::take(&mut self.temp);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            for h in hs {
                let _ = sender.request(PluginRequest::RemoveEntity { handle: h });
            }
            let _ = sender.request(PluginRequest::BumpGeometry);
        });
    }
}

static RESUME: Mutex<Option<MouseTool>> = Mutex::new(None);

fn take_resume() -> Option<MouseTool> {
    RESUME.lock().unwrap_or_else(|e| e.into_inner()).take()
}

impl MouseTool {
    pub fn new(handles: Vec<Handle>, survey: Survey, saved: Saved, z: f64) -> Self {
        let segs = segments(&survey, &saved);
        MouseTool { handles, survey, saved, z, segs, phase: Phase::Pick, msg: None, temp: Vec::new(), sender: None, handed: false, window: false }
    }

    /// Hand a copy of the tool to `verb`, which starts it again with host
    /// access; this one is dropped without touching the drawing.
    fn hand_over(&mut self, next: MouseTool, verb: &str) -> CommandStep {
        self.handed = true;
        *RESUME.lock().unwrap_or_else(|e| e.into_inner()) = Some(next);
        tools::deferred(verb, String::new())
    }

    /// The measure of this step is typed on the command line (option of
    /// the measures window), unless `?` asked for the window.
    fn typing(&self) -> bool {
        self.saved.look.mouse_cmdline && !self.window
    }

    fn dec(&self) -> usize {
        commands::decimals(self.saved.tol)
    }

    fn line3(&self, a: P2, b: P2, col: [f32; 4]) -> PreviewWire {
        PreviewWire::line([a[0], a[1], self.z], [b[0], b[1], self.z], Some(col))
    }

    /// A short "+" across the segment's middle, to make the hovered one
    /// stand out even when it is short.
    fn tick(&self, s: &Seg) -> PreviewWire {
        let m = s.mid();
        let r = (s.len() * 0.06).max(1e-9);
        PreviewWire::circle([m[0], m[1], self.z], r, Some(HOVER))
    }

    fn colour(&self, s: &Seg) -> [f32; 4] {
        if s.measured(&self.saved).is_some() { GREEN } else { BROWN }
    }

    /// The segments in their colours, with the one at `hover` highlighted.
    fn wires(&self, hover: Option<usize>) -> Vec<PreviewWire> {
        let mut w: Vec<PreviewWire> = self.segs.iter().map(|s| self.line3(s.a, s.b, self.colour(s))).collect();
        if let Some(k) = hover {
            let s = &self.segs[k];
            w.push(self.line3(s.a, s.b, HOVER));
            w.push(self.tick(s));
        }
        w
    }

    /// An existing segment between two corners, either way round.
    fn seg_between(&self, pa: usize, pb: usize) -> Option<usize> {
        self.segs.iter().position(|s| (s.pa, s.pb) == (pa, pb) || (s.pa, s.pb) == (pb, pa))
    }

    fn pick(&mut self, pt: [f64; 3]) -> CommandStep {
        let p = [pt[0], pt[1]];
        match self.phase {
            Phase::Pick => {
                if let Some(c) = corner_at(&self.survey, p) {
                    self.phase = Phase::Line(c);
                    self.msg = None;
                    return CommandStep::NeedPoint;
                }
                match seg_at(&self.segs, &self.survey, p) {
                    Some(k) => {
                        let mut next = self.clone();
                        next.phase = Phase::Value(k);
                        next.msg = None;
                        self.hand_over(next, "RV_MISURELATO")
                    }
                    None => {
                        self.msg = Some(no_segment_here());
                        CommandStep::NeedPoint
                    }
                }
            }
            Phase::Line(from) => {
                let Some(to) = nearest_corner(&self.survey, p, from) else { return CommandStep::NeedPoint };
                let mut next = self.clone();
                next.msg = None;
                let k = match self.seg_between(from, to) {
                    Some(k) => k,
                    None => {
                        let dec = self.dec();
                        let (a, b) = (self.survey.points[from], self.survey.points[to]);
                        next.saved.others.push(vec![
                            self.survey.names[from].clone(),
                            self.survey.names[to].clone(),
                            commands::fmt_num(solve::dist(a, b), dec),
                            String::new(),
                        ]);
                        next.segs = segments(&next.survey, &next.saved);
                        next.segs.len() - 1
                    }
                };
                next.phase = Phase::Value(k);
                self.hand_over(next, "RV_MISURELATO")
            }
            Phase::Value(_) if self.typing() => {
                // Typing: a click goes on to another segment.
                self.phase = Phase::Pick;
                self.pick(pt)
            }
            Phase::Value(_) => CommandStep::NeedPoint,
        }
    }

    /// The measure typed on the command line: `?` opens the window, a
    /// number (the host has already worked out `=2*4`) is kept.
    fn typed(&mut self, k: usize, text: &str) -> CommandStep {
        let text = text.trim();
        let mut next = self.clone();
        if text == "?" {
            next.window = true;
            return self.hand_over(next, "RV_MISURELATO");
        }
        match next.set_measure(k, text) {
            Ok(()) => {
                next.phase = Phase::Pick;
                next.msg = None;
                self.hand_over(next, "RV_MISUREAPPLY")
            }
            Err(e) => {
                self.msg = Some(e);
                CommandStep::NeedPoint
            }
        }
    }

    /// The measure typed in the window, into its row.
    fn set_measure(&mut self, k: usize, typed: &str) -> Result<(), String> {
        let typed = typed.trim();
        if !typed.is_empty() && commands::parse_num(typed).filter(|v| *v > 0.0).is_none() {
            return Err(tr!(
                format!("\"{typed}\" non è una misura valida"),
                format!("\"{typed}\" is not a valid measure"),
                format!("\"{typed}\" no es una medida válida"),
                format!("« {typed} » n'est pas une mesure valable"),
                format!("\"{typed}\" geçerli bir ölçü değil"),
                format!("\"{typed}\" não é uma medida válida"),
                format!("„{typed}” nie jest poprawnym pomiarem"),
            ));
        }
        let s = &self.segs[k];
        let (rows, col, width) = match s.kind {
            SegKind::Side => (&mut self.saved.sides, 2, 3),
            SegKind::Other => (&mut self.saved.others, 3, 4),
        };
        if let Some(row) = rows.get_mut(s.row) {
            while row.len() < width {
                row.push(String::new());
            }
            row[col] = typed.to_string();
        }
        Ok(())
    }

    /// The provisional entities: the measures written on the segments and
    /// the extra diagonals.
    pub fn temp_entities(&self) -> Vec<EntityType> {
        let mut out = Vec::new();
        for s in self.segs.iter().filter(|s| s.extra) {
            let mut l = commands::pline(&[s.a, s.b], self.z, false, LAYER_DIAG);
            let (r, g, b) = DIAG_RGB;
            l.common_mut().color = codec::types::Color::from_rgb(r, g, b);
            out.push(l);
        }
        let Some(h) = text_height(&self.segs, &self.saved) else { return out };
        for s in &self.segs {
            if s.measured(&self.saved).is_none() {
                continue;
            }
            let (at, rot) = text_place(s, &self.survey, h);
            let mut t = commands::mtext(s.typed(&self.saved), at, self.z, h, AttachmentPoint::MiddleCenter, LAYER_TEXT);
            if let EntityType::MText(m) = &mut t {
                m.rotation = rot;
            }
            let (r, g, b) = TEXT_RGB;
            t.common_mut().color = codec::types::Color::from_rgb(r, g, b);
            out.push(t);
        }
        out
    }

    fn counts(&self) -> (usize, usize) {
        (self.segs.iter().filter(|s| s.measured(&self.saved).is_some()).count(), self.segs.len())
    }

    fn value_dialog(&self, k: usize) -> DialogDef {
        let s = &self.segs[k];
        let dec = self.dec();
        let drawn = commands::fmt_num(s.len(), dec);
        let name = &s.name;
        let what = match s.kind {
            SegKind::Side => tr!(format!("Lato {name}"), format!("Side {name}"), format!("Lado {name}"), format!("Côté {name}"), format!("Kenar {name}"), format!("Lado {name}"), format!("Bok {name}")),
            SegKind::Other => tr!(format!("Diagonale {name}"), format!("Diagonal {name}"), format!("Diagonal {name}"), format!("Diagonale {name}"), format!("Köşegen {name}"), format!("Diagonal {name}"), format!("Przekątna {name}")),
        };
        DialogDef::new(what.clone())
            .with_control(tools::info(tr!(
                format!("{what}: lunghezza disegnata {drawn}. Scrivi la misura rilevata (lascia vuoto per toglierla)."),
                format!("{what}: drawn length {drawn}. Type the measure taken (leave empty to remove it)."),
                format!("{what}: longitud dibujada {drawn}. Escriba la medida tomada (déjela vacía para quitarla)."),
                format!("{what} : longueur dessinée {drawn}. Saisissez la mesure relevée (laissez vide pour l'enlever)."),
                format!("{what}: çizilen uzunluk {drawn}. Alınan ölçüyü yazın (kaldırmak için boş bırakın)."),
                format!("{what}: comprimento desenhado {drawn}. Escreva a medida tirada (deixe vazio para a retirar)."),
                format!("{what}: długość narysowana {drawn}. Wpisz zmierzoną wartość (zostaw puste, aby ją usunąć)."),
            )))
            .with_control(DialogControl::Text {
                id: "m".into(),
                label: tr!("Misura", "Measure", "Medida", "Mesure", "Ölçü", "Medida", "Pomiar").into(),
                default: s.typed(&self.saved).to_string(),
            })
            .submit_label("OK")
            .cancel_label(tr!("Annulla", "Cancel", "Cancelar", "Annuler", "İptal", "Cancelar", "Anuluj"))
            .width(420.0)
    }
}

fn no_segment_here() -> String {
    tr!(
        "lì non c'è un lato né una diagonale",
        "no side or diagonal there",
        "ahí no hay ningún lado ni diagonal",
        "pas de côté ni de diagonale à cet endroit",
        "orada kenar ya da köşegen yok",
        "não há aí nenhum lado nem diagonal",
        "nie ma tu boku ani przekątnej",
    )
    .into()
}

fn text_of(m: &HashMap<String, DialogValue>, id: &str) -> String {
    match m.get(id) {
        Some(DialogValue::Text(s)) => s.trim().to_string(),
        Some(DialogValue::Number(v)) => v.to_string(),
        _ => String::new(),
    }
}

impl InteractiveCommand for MouseTool {
    fn prompt(&self) -> String {
        let (done, all) = self.counts();
        let p = match self.phase {
            Phase::Pick => tr!(
                format!("Misure col mouse ({done}/{all}): clicca un lato o una diagonale (marrone = da misurare, verde = misurato). Clic vicino a uno spigolo per tracciare una diagonale in più. Invio per tornare alla finestra, Esc per uscire"),
                format!("Measures with the mouse ({done}/{all}): click a side or a diagonal (brown = to measure, green = measured). Click near a corner to trace an extra diagonal. Enter to go back to the window, Esc to leave"),
                format!("Medidas con el ratón ({done}/{all}): haga clic en un lado o una diagonal (marrón = por medir, verde = medido). Clic junto a una esquina para trazar una diagonal más. Intro para volver a la ventana, Esc para salir"),
                format!("Mesures à la souris ({done}/{all}) : cliquez un côté ou une diagonale (marron = à mesurer, vert = mesuré). Clic près d'un angle pour tracer une diagonale de plus. Entrée pour revenir à la fenêtre, Échap pour sortir"),
                format!("Fareyle ölçüler ({done}/{all}): bir kenara veya köşegene tıklayın (kahverengi = ölçülecek, yeşil = ölçüldü). Ek köşegen çizmek için bir köşenin yanına tıklayın. Pencereye dönmek için Enter, çıkmak için Esc"),
                format!("Medidas com o rato ({done}/{all}): clique num lado ou numa diagonal (castanho = por medir, verde = medido). Clique junto a um canto para traçar uma diagonal a mais. Enter para voltar à janela, Esc para sair"),
                format!("Pomiary myszą ({done}/{all}): kliknij bok lub przekątną (brązowy = do zmierzenia, zielony = zmierzony). Kliknij przy narożniku, aby wyrysować dodatkową przekątną. Enter, aby wrócić do okna, Esc, aby wyjść"),
            ),
            Phase::Line(c) => {
                let from = &self.survey.names[c];
                tr!(
                    format!("Diagonale in più da {from}: clicca l'altro spigolo. Invio per annullarla"),
                    format!("Extra diagonal from {from}: click the other corner. Enter to drop it"),
                    format!("Diagonal adicional desde {from}: haga clic en la otra esquina. Intro para anularla"),
                    format!("Diagonale en plus depuis {from} : cliquez l'autre angle. Entrée pour l'annuler"),
                    format!("{from} köşesinden ek köşegen: diğer köşeye tıklayın. İptal için Enter"),
                    format!("Diagonal a mais desde {from}: clique no outro canto. Enter para a anular"),
                    format!("Dodatkowa przekątna od {from}: kliknij drugi narożnik. Enter, aby ją anulować"),
                )
            }
            Phase::Value(k) if self.typing() && k < self.segs.len() => {
                let s = &self.segs[k];
                let drawn = commands::fmt_num(s.len(), self.dec());
                let name = &s.name;
                let what = match s.kind {
                    SegKind::Side => tr!(format!("Lato {name}"), format!("Side {name}"), format!("Lado {name}"), format!("Côté {name}"), format!("Kenar {name}"), format!("Lado {name}"), format!("Bok {name}")),
                    SegKind::Other => tr!(format!("Diagonale {name}"), format!("Diagonal {name}"), format!("Diagonal {name}"), format!("Diagonale {name}"), format!("Köşegen {name}"), format!("Diagonal {name}"), format!("Przekątna {name}")),
                };
                tr!(
                    format!("{what} (disegnato {drawn}): scrivi la misura e Invio (anche =2*4). ? = finestra, Invio da solo = salta, clic = altro lato"),
                    format!("{what} (drawn {drawn}): type the measure and Enter (=2*4 too). ? = window, Enter alone = skip, click = another side"),
                    format!("{what} (dibujado {drawn}): escriba la medida e Intro (también =2*4). ? = ventana, Intro solo = saltar, clic = otro lado"),
                    format!("{what} (dessiné {drawn}) : saisissez la mesure et Entrée (=2*4 aussi). ? = fenêtre, Entrée seule = passer, clic = autre côté"),
                    format!("{what} (çizilen {drawn}): ölçüyü yazıp Enter (=2*4 de olur). ? = pencere, yalnız Enter = atla, tıklama = başka kenar"),
                    format!("{what} (desenhado {drawn}): escreva a medida e Enter (também =2*4). ? = janela, só Enter = saltar, clique = outro lado"),
                    format!("{what} (narysowany {drawn}): wpisz pomiar i Enter (też =2*4). ? = okno, sam Enter = pomiń, klik = inny bok"),
                )
            }
            Phase::Value(_) => tr!(
                "Misure col mouse: scrivi la misura nella finestra",
                "Measures with the mouse: type the measure in the window",
                "Medidas con el ratón: escriba la medida en la ventana",
                "Mesures à la souris : saisissez la mesure dans la fenêtre",
                "Fareyle ölçüler: ölçüyü pencereye yazın",
                "Medidas com o rato: escreva a medida na janela",
                "Pomiary myszą: wpisz pomiar w oknie",
            )
            .to_string(),
        };
        match &self.msg {
            Some(m) => format!("⚠ {m}  |  {p}"),
            None => p,
        }
    }

    fn on_point(&mut self, pt: [f64; 3]) -> CommandStep {
        self.pick(pt)
    }

    fn on_cursor_move(&mut self, pt: [f64; 3]) -> Vec<PreviewWire> {
        let p = [pt[0], pt[1]];
        match self.phase {
            Phase::Pick => {
                if let Some(c) = corner_at(&self.survey, p) {
                    let mut w = self.wires(None);
                    let q = self.survey.points[c];
                    w.push(PreviewWire::circle([q[0], q[1], self.z], corner_reach(&self.survey, c), Some(HOVER)));
                    return w;
                }
                self.wires(seg_at(&self.segs, &self.survey, p))
            }
            Phase::Line(from) => {
                let mut w = self.wires(None);
                let a = self.survey.points[from];
                let b = nearest_corner(&self.survey, p, from).map_or(p, |k| self.survey.points[k]);
                w.push(self.line3(a, b, HOVER));
                w.push(PreviewWire::circle([b[0], b[1], self.z], corner_reach(&self.survey, from).max(1e-9), Some(HOVER)));
                w
            }
            Phase::Value(k) => {
                let mut w = self.wires(None);
                let s = &self.segs[k];
                w.push(self.line3(s.a, s.b, HOVER));
                w
            }
        }
    }

    fn input_kind(&self) -> InteractiveInputKind {
        match self.phase {
            Phase::Value(_) if self.typing() => InteractiveInputKind::Number(NumberKind::Real),
            _ => InteractiveInputKind::Point,
        }
    }

    fn on_text_input(&mut self, text: &str) -> CommandStep {
        match self.phase {
            Phase::Value(k) if self.typing() && k < self.segs.len() => self.typed(k, text),
            _ => CommandStep::NeedPoint,
        }
    }

    fn modal_dialog(&self) -> Option<DialogDef> {
        match self.phase {
            Phase::Value(_) if self.typing() => None,
            Phase::Value(k) if k < self.segs.len() => Some(self.value_dialog(k)),
            _ => None,
        }
    }

    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        let Phase::Value(k) = self.phase else { return CommandStep::NeedPoint };
        match response {
            DialogResponse::Submitted(m) => {
                let mut next = self.clone();
                next.phase = Phase::Pick;
                next.window = false;
                next.msg = next.set_measure(k, &text_of(&m, "m")).err();
                self.hand_over(next, "RV_MISUREAPPLY")
            }
            _ => {
                // Cancelled: back to the drawing. A new extra diagonal left
                // without a measure stays, brown, to be measured later.
                self.phase = Phase::Pick;
                self.window = false;
                CommandStep::NeedPoint
            }
        }
    }

    fn on_enter(&mut self) -> CommandStep {
        match self.phase {
            Phase::Line(_) => {
                self.phase = Phase::Pick;
                CommandStep::NeedPoint
            }
            Phase::Value(_) if self.typing() => {
                // Enter alone: no measure for this one, on to the next.
                self.phase = Phase::Pick;
                self.msg = None;
                CommandStep::NeedPoint
            }
            Phase::Value(_) => CommandStep::NeedPoint,
            Phase::Pick => {
                let next = self.clone();
                self.hand_over(next, "RV_MISUREFINE")
            }
        }
    }
}

// ── Host side ───────────────────────────────────────────────────────────────

/// Delete everything on the two provisional layers.
pub fn clear_temp(host: &mut dyn HostApi) -> usize {
    let hs: Vec<Handle> = host
        .document()
        .entities()
        .filter(|e| {
            let l = &e.common().layer;
            l.eq_ignore_ascii_case(LAYER_TEXT) || l.eq_ignore_ascii_case(LAYER_DIAG)
        })
        .map(|e| e.common().handle)
        .collect();
    let n = hs.len();
    for h in hs {
        host.remove_entity(h);
    }
    n
}

/// Write the provisional entities again from the tool's state.
fn sync_temp(host: &mut dyn HostApi, tool: &mut MouseTool) {
    clear_temp(host);
    let ents = tool.temp_entities();
    if !ents.is_empty() {
        commands::ensure_layer(host, LAYER_TEXT, 3);
        commands::ensure_layer(host, LAYER_DIAG, 34);
    }
    tool.temp = host.add_entities(ents);
    if tool.sender.is_none() {
        tool.sender = host.plugin_request_sender().map(Arc::from);
    }
    host.bump_geometry();
}

/// `RV_MISUREMOUSE <rooms>`: start the tool on the rooms of the measures
/// window.
pub fn start(host: &mut dyn HostApi, hs: &[Handle]) {
    let Some(rooms) = commands::fetch_rooms(host, hs) else {
        host.push_error(tr!("RV_VANO: un vano scelto non è più nel disegno.", "RV_VANO: a chosen room is no longer in the drawing.", "RV_VANO: una estancia elegida ya no está en el dibujo.", "RV_VANO : une pièce choisie n'est plus dans le dessin.", "RV_VANO: seçilen bir oda artık çizimde yok.", "RV_VANO: um compartimento escolhido já não está no desenho.", "RV_VANO: wybranego pomieszczenia nie ma już na rysunku."));
        return;
    };
    let z = rooms.first().map_or(0.0, |r| r.z);
    let survey = Survey::new(rooms.iter().map(|r| r.pts.clone()).collect());
    let saved = commands::saved_or_new(host, hs, &rooms, &survey);
    let mut tool = MouseTool::new(hs.to_vec(), survey, saved, z);
    let _ = host.set_selection(&[]);
    sync_temp(host, &mut tool);
    host.start_interactive(Box::new(tool));
}

/// `RV_MISURELATO`: the window asking for a measure (and, for a new extra
/// diagonal, its line on the drawing).
pub fn picked(host: &mut dyn HostApi) {
    let Some(mut tool) = take_resume() else { return };
    sync_temp(host, &mut tool);
    host.start_interactive(Box::new(tool));
}

/// `RV_MISUREAPPLY`: keep the measure typed, write it on the drawing, and
/// on to the next segment.
pub fn apply(host: &mut dyn HostApi) {
    let Some(mut tool) = take_resume() else { return };
    commands::remember(&tool.handles, tool.saved.clone());
    sync_temp(host, &mut tool);
    host.start_interactive(Box::new(tool));
}

/// `RV_MISUREFINE`: delete the provisional entities and open the measures
/// window again, with the measures typed.
pub fn finish(host: &mut dyn HostApi) {
    let Some(mut tool) = take_resume() else { return };
    tool.handed = true;
    commands::remember(&tool.handles, tool.saved.clone());
    clear_temp(host);
    host.bump_geometry();
    let hs = tool.handles.clone();
    drop(tool);
    commands::reopen_dialog(host, &hs);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved_with(sides: Vec<Vec<String>>, others: Vec<Vec<String>>) -> Saved {
        Saved { sides, others, h: 0.2, tol: 0.01, dims: true, table: true, csv: false, csv_path: String::new(), constraints: vec![], openings: vec![], unit: 0, fill: true, replace: false, outer: String::new(), outer_t: String::new(), outer_walls: vec![], inner_walls: vec![], heights: vec![], areas: true, look: Default::default() }
    }

    fn square_room() -> (Survey, Saved) {
        // 4 × 3 rectangle, counter-clockwise.
        let room = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]];
        let survey = Survey::new(vec![room]);
        let (sides, others) = survey.initial(2, &|v, d| format!("{v:.d$}"));
        let saved = saved_with(sides, others);
        (survey, saved)
    }

    #[test]
    fn sides_and_the_proposed_diagonal() {
        let (survey, saved) = square_room();
        let segs = segments(&survey, &saved);
        assert_eq!(segs.iter().filter(|s| s.kind == SegKind::Side).count(), 4);
        let diags: Vec<&Seg> = segs.iter().filter(|s| s.kind == SegKind::Other).collect();
        assert_eq!(diags.len(), 1);
        assert!(!diags[0].extra, "the proposed diagonal is not an extra one");
        assert!((diags[0].len() - 5.0).abs() < 1e-9);
    }

    #[test]
    fn a_click_takes_the_nearest_segment_and_corners_start_lines() {
        let (survey, saved) = square_room();
        let segs = segments(&survey, &saved);
        let k = seg_at(&segs, &survey, [2.0, 0.1]).unwrap();
        assert_eq!(segs[k].name, "A–B");
        assert_eq!(corner_at(&survey, [3.9, 2.95]), Some(2));
        assert_eq!(corner_at(&survey, [2.0, 1.5]), None);
        assert!(seg_at(&segs, &survey, [20.0, 20.0]).is_none());
    }

    #[test]
    fn a_measure_turns_the_segment_green_and_sets_the_text_height() {
        let (survey, saved) = square_room();
        let mut t = MouseTool::new(vec![Handle::new(0x10)], survey, saved, 0.0);
        assert!(text_height(&t.segs, &t.saved).is_none());
        let k = t.segs.iter().position(|s| s.name == "B–C").unwrap();
        t.set_measure(k, "3,02").unwrap();
        assert_eq!(t.segs[k].measured(&t.saved), Some(3.02));
        assert_eq!(t.colour(&t.segs[k]), GREEN);
        assert!((text_height(&t.segs, &t.saved).unwrap() - 0.302).abs() < 1e-9);
        // A short one sets a smaller height, but never below 4 cm.
        let j = t.segs.iter().position(|s| s.name == "A–B").unwrap();
        t.set_measure(j, "0.2").unwrap();
        assert!((text_height(&t.segs, &t.saved).unwrap() - 0.04).abs() < 1e-9);
        assert!(t.set_measure(j, "abc").is_err());
        t.set_measure(j, "").unwrap();
        assert_eq!(t.colour(&t.segs[j]), BROWN);
        // One text per measured segment.
        let texts = t.temp_entities().into_iter().filter(|e| e.common().layer == LAYER_TEXT).count();
        assert_eq!(texts, 1);
        t.handed = true;
    }

    #[test]
    fn texts_sit_inside_the_room_and_read_the_right_way_up() {
        let (survey, saved) = square_room();
        let segs = segments(&survey, &saved);
        // Top side C→D runs right to left: the text is turned to read left
        // to right and sits below it, inside the room.
        let s = segs.iter().find(|s| s.name == "C–D").unwrap();
        let (at, rot) = text_place(s, &survey, 0.2);
        assert!(rot.abs() < 1e-9, "{rot}");
        assert!(at[1] < 3.0 && (at[0] - 2.0).abs() < 1e-9);
        // Left side D→A: vertical, readable from the right.
        let s = segs.iter().find(|s| s.name == "D–A").unwrap();
        let (at, rot) = text_place(s, &survey, 0.2);
        assert!((rot - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{rot}");
        assert!(at[0] > 0.0);
    }

    #[test]
    fn an_extra_diagonal_is_added_and_drawn() {
        let room = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [2.0, 4.0], [0.0, 3.0]];
        let survey = Survey::new(vec![room]);
        let (sides, others) = survey.initial(2, &|v, d| format!("{v:.d$}"));
        let saved = saved_with(sides, others);
        let mut t = MouseTool::new(vec![Handle::new(0x10)], survey, saved, 0.0);
        let before = t.segs.len();
        // Click on corner A, then near the corner that has no diagonal yet.
        let free = (2..=3).map(|c| c).find(|&c| t.seg_between(0, c).is_none()).unwrap();
        assert!(matches!(t.pick([0.05, 0.05, 0.0]), CommandStep::NeedPoint));
        assert_eq!(t.phase, Phase::Line(0));
        let q = t.survey.points[free];
        let step = t.pick([q[0] + 0.1, q[1], 0.0]);
        assert!(matches!(step, CommandStep::Dispatch(ref v) if v == "RV_MISURELATO"));
        let next = take_resume().unwrap();
        assert_eq!(next.segs.len(), before + 1);
        assert!(next.segs.last().unwrap().extra);
        assert_eq!(next.phase, Phase::Value(before));
        assert_eq!(next.temp_entities().iter().filter(|e| e.common().layer == LAYER_DIAG).count(), 1);
        let _ = tools::take_deferred("RV_MISURELATO");
        let mut next = next;
        next.handed = true;
    }

    #[test]
    fn on_the_command_line_the_measure_is_typed_and_question_mark_opens_the_window() {
        let (survey, mut saved) = square_room();
        // The window, as before, unless the option says otherwise.
        let mut t = MouseTool::new(vec![Handle::new(0x10)], survey.clone(), saved.clone(), 0.0);
        t.phase = Phase::Value(0);
        assert!(t.modal_dialog().is_some());
        assert_eq!(t.input_kind(), InteractiveInputKind::Point);
        t.handed = true;

        saved.look.mouse_cmdline = true;
        let mut t = MouseTool::new(vec![Handle::new(0x10)], survey, saved, 0.0);
        let k = t.segs.iter().position(|s| s.name == "B–C").unwrap();
        t.phase = Phase::Value(k);
        assert!(t.modal_dialog().is_none());
        assert_eq!(t.input_kind(), InteractiveInputKind::Number(NumberKind::Real));
        assert!(t.prompt().contains("B–C"));
        // Not a number: the step stays, with the reason.
        assert!(matches!(t.on_text_input("abc"), CommandStep::NeedPoint));
        assert!(t.msg.is_some());
        // A number: kept, and the tool goes back to picking.
        t.on_text_input("3,02");
        let next = take_resume().unwrap();
        assert_eq!(next.segs[k].measured(&next.saved), Some(3.02));
        assert_eq!(next.phase, Phase::Pick);
        let mut next = next;
        next.handed = true;
        // `?`: this one measure in the window.
        t.handed = false;
        t.on_text_input("?");
        let mut w = take_resume().unwrap();
        assert!(w.modal_dialog().is_some());
        w.handed = true;
        // Enter alone skips it.
        t.phase = Phase::Value(k);
        t.on_enter();
        assert_eq!(t.phase, Phase::Pick);
        t.handed = true;
    }
}
