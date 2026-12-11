// SPDX-License-Identifier: GPL-3.0-only
//! Interactive steps: picking rooms, the measures dialog, the measures-book
//! dialog and the guide. Interactive callbacks get no host access, so each
//! step ends by handing the host a one-word apply command that comes back
//! to [`crate::commands`] with full `HostApi` access.
//!
//! Every dialog carries its own short help, and a fold-out "How to measure"
//! section, so the user never has to leave it to know what to type.

use std::collections::HashMap;
use std::sync::Mutex;

use ocs_plugin_api::dialog::{CadColor, DialogActionResponse, DialogControl, DialogDef, DialogEvent, DialogResponse, DialogValue, HostTable, TextStyle};
use ocs_plugin_api::host::codec::Handle;
use ocs_plugin_api::host::{CommandStep, InteractiveCommand, PreviewWire};

use crate::commands::{self, Room};
use crate::solve::{self, P2};
use crate::survey::{self, Saved, Survey};

const GREEN: [f32; 4] = [0.45, 0.85, 0.45, 1.0];
/// The fixed perimeter, while choosing the rooms.
const ORANGE: [f32; 4] = [0.95, 0.55, 0.2, 1.0];
/// A wall measured towards the outside of the perimeter.
const CYAN: [f32; 4] = [0.4, 0.75, 0.95, 1.0];

/// Arguments of a command handed to the host as a bare verb (see
/// [`deferred`]).
static DEFERRED: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Hand `verb args` to the host as the bare `verb`, keeping `args` here.
///
/// The host runs a multi-word line by dispatching it and then feeding the
/// words after the verb — and a final Enter — to whatever command is active,
/// which would be the dialog the verb opens; that Enter would close it at
/// once. A single word is dispatched with nothing fed after it.
pub fn deferred(verb: &str, args: String) -> CommandStep {
    *DEFERRED.lock().unwrap_or_else(|e| e.into_inner()) = Some((verb.to_string(), args));
    CommandStep::Dispatch(verb.to_string())
}

/// The arguments [`deferred`] kept for `verb`, once.
pub fn take_deferred(verb: &str) -> Option<String> {
    let mut slot = DEFERRED.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|(v, _)| v.eq_ignore_ascii_case(verb)) {
        return slot.take().map(|(_, a)| a);
    }
    None
}

fn with_msg(msg: &Option<String>, prompt: String) -> String {
    match msg {
        Some(m) => format!("{m}  |  {prompt}"),
        None => prompt,
    }
}

fn ring3(pts: &[P2], z: f64) -> Vec<[f64; 3]> {
    let mut v: Vec<[f64; 3]> = pts.iter().map(|p| [p[0], p[1], z]).collect();
    if let Some(&f) = v.first() {
        v.push(f);
    }
    v
}

// ── Pick rooms (closed polylines) ───────────────────────────────────────────

/// Choose the rooms with the CAD's own selection: single picks, or a window
/// / crossing box dragged over many rooms at once. The CAD highlights what
/// is selected, and the chosen rooms are also outlined in green, so they
/// stand out from the ones not chosen yet. Enter confirms.
/// The point of segment a–b nearest p.
pub(crate) fn seg_foot(p: P2, a: P2, b: P2) -> P2 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    if l2 <= 0.0 {
        return a;
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
    [a[0] + t * dx, a[1] + t * dy]
}

/// Steps of [`PickRoomTool`]: the optional fixed perimeter first (asked in a
/// window, then clicked on the drawing), then the rooms.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PickPhase {
    Ask,
    Outer,
    Rooms,
}

pub struct PickRoomTool {
    phase: PickPhase,
    /// The fixed perimeter chosen (index in `rooms`): never taken as a room.
    outer: Option<usize>,
    rooms: Vec<Room>,
    /// Chosen rooms, in the order that gives their numbers.
    chosen: Vec<usize>,
    /// Command dispatched (deferred) with the rooms' handles.
    verb: &'static str,
    title: &'static str,
    msg: Option<String>,
}

impl PickRoomTool {
    pub fn new(rooms: Vec<Room>, verb: &'static str, title: &'static str) -> Self {
        PickRoomTool { phase: PickPhase::Rooms, outer: None, rooms, chosen: Vec::new(), verb, title, msg: None }
    }

    /// Ask first for the fixed perimeter of the building (optional).
    pub fn asking_outer(mut self) -> Self {
        self.phase = PickPhase::Ask;
        self
    }

    /// The closed polyline whose outline passes nearest a click.
    fn outline_at(&self, pt: [f64; 3]) -> Option<usize> {
        let p = [pt[0], pt[1]];
        self.rooms
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let n = r.pts.len();
                let d = (0..n).map(|k| solve::dist(p, seg_foot(p, r.pts[k], r.pts[(k + 1) % n]))).fold(f64::MAX, f64::min);
                (i, d)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    fn choose_outer(&mut self, idx: Option<usize>) -> CommandStep {
        match idx {
            Some(i) => {
                self.outer = Some(i);
                self.chosen.retain(|&c| c != i);
                commands::set_pre_outer(Some(format!("{:X}", self.rooms[i].handle.value())));
                self.phase = PickPhase::Rooms;
                self.msg = Some(tr!(
                    format!("perimetro fisso scelto ({} vertici, in arancione)", self.rooms[i].pts.len()),
                    format!("fixed perimeter chosen ({} corners, in orange)", self.rooms[i].pts.len()),
                    format!("perímetro fijo elegido ({} vértices, en naranja)", self.rooms[i].pts.len()),
                    format!("périmètre fixe choisi ({} sommets, en orange)", self.rooms[i].pts.len()),
                    format!("sabit çevre seçildi ({} köşe, turuncu)", self.rooms[i].pts.len()),
                    format!("perímetro fixo escolhido ({} vértices, a laranja)", self.rooms[i].pts.len()),
                    format!("wybrano stały obrys ({} wierzchołków, na pomarańczowo)", self.rooms[i].pts.len()),
                ));
            }
            None => self.msg = Some(tr!("lì non c'è una polilinea chiusa", "no closed polyline there", "ahí no hay ninguna polilínea cerrada", "pas de polyligne fermée à cet endroit", "orada kapalı çoklu çizgi yok", "não há nenhuma polilinha fechada aí", "nie ma tu zamkniętej polilinii").into()),
        }
        CommandStep::NeedPoint
    }

    /// The smallest room containing a point.
    fn room_at(&self, pt: [f64; 3]) -> Option<usize> {
        self.rooms
            .iter()
            .enumerate()
            .filter(|(_, r)| commands::point_in_polygon(&r.pts, [pt[0], pt[1]]))
            .min_by(|a, b| solve::signed_area(&a.1.pts).abs().total_cmp(&solve::signed_area(&b.1.pts).abs()))
            .map(|(i, _)| i)
    }

    fn toggle(&mut self, idx: Option<usize>) -> CommandStep {
        match idx {
            Some(i) if Some(i) == self.outer => {}
            Some(i) => {
                if let Some(k) = self.chosen.iter().position(|&c| c == i) {
                    self.chosen.remove(k);
                } else {
                    self.chosen.push(i);
                }
                self.msg = None;
            }
            None => self.msg = Some(tr!("lì non c'è una polilinea chiusa", "no closed polyline there", "ahí no hay ninguna polilínea cerrada", "pas de polyligne fermée à cet endroit", "orada kapalı çoklu çizgi yok", "não há nenhuma polilinha fechada aí", "nie ma tu zamkniętej polilinii").into()),
        }
        CommandStep::NeedPoint
    }

    /// Centre of a room's bounding box.
    fn centre(&self, i: usize) -> P2 {
        let p = &self.rooms[i].pts;
        let (x0, x1) = p.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[0]), a.1.max(q[0])));
        let (y0, y1) = p.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[1]), a.1.max(q[1])));
        [(x0 + x1) / 2.0, (y0 + y1) / 2.0]
    }

    /// Bring the choice in step with the CAD's selection: rooms no longer
    /// selected are dropped, the others keep their place, and the new ones
    /// follow — those taken together by a box from the top down, left to
    /// right, like reading a page.
    fn sync(&mut self, handles: &[Handle]) {
        let selected: Vec<usize> = (0..self.rooms.len()).filter(|&i| Some(i) != self.outer && handles.contains(&self.rooms[i].handle)).collect();
        self.chosen.retain(|i| selected.contains(i));
        let mut new: Vec<usize> = selected.into_iter().filter(|i| !self.chosen.contains(i)).collect();
        let band = new
            .iter()
            .map(|&i| {
                let p = &self.rooms[i].pts;
                let (y0, y1) = p.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[1]), a.1.max(q[1])));
                y1 - y0
            })
            .fold(f64::MAX, f64::min)
            * 0.5;
        new.sort_by(|&a, &b| {
            let (ca, cb) = (self.centre(a), self.centre(b));
            if (ca[1] - cb[1]).abs() > band {
                cb[1].total_cmp(&ca[1])
            } else {
                ca[0].total_cmp(&cb[0])
            }
        });
        self.chosen.extend(new);
        let others = handles.len().saturating_sub(self.chosen.len());
        self.msg = (others > 0 && self.chosen.is_empty())
            .then(|| tr!("nessuna polilinea chiusa tra gli oggetti selezionati", "no closed polyline among the selected objects", "ninguna polilínea cerrada entre los objetos seleccionados", "aucune polyligne fermée parmi les objets sélectionnés", "seçilen nesneler arasında kapalı çoklu çizgi yok", "nenhuma polilinha fechada entre os objetos selecionados", "brak zamkniętej polilinii wśród zaznaczonych obiektów").into());
    }
}

impl InteractiveCommand for PickRoomTool {
    fn prompt(&self) -> String {
        match self.phase {
            PickPhase::Ask => return perimeter_prompt_answer(),
            PickPhase::Outer => return with_msg(&self.msg, perimeter_click_prompt()),
            PickPhase::Rooms => {}
        }
        let p = if self.chosen.is_empty() {
            tr!(
                format!(
                    "{}: seleziona i vani (polilinee chiuse): un clic sulla linea, oppure una finestra trascinando il mouse \
                     per prenderne tanti insieme. Invio per continuare, Esc per annullare",
                    self.title
                ),
                format!(
                    "{}: select the rooms (closed polylines): click a line, or drag a window to take many at once. \
                     Enter to go on, Esc to cancel",
                    self.title
                ),
                format!(
                    "{}: seleccione las estancias (polilíneas cerradas): un clic en una línea, o arrastre una ventana para tomar muchas a la vez. Intro para continuar, Esc para cancelar",
                    self.title
                ),
                format!(
                    "{} : sélectionnez les pièces (polylignes fermées) : un clic sur une ligne, ou tracez une fenêtre pour en prendre plusieurs d'un coup. Entrée pour continuer, Échap pour annuler",
                    self.title
                ),
                format!(
                    "{}: odaları (kapalı çoklu çizgiler) seçin: bir çizgiye tıklayın veya birçoğunu birden almak için pencere çekin. Devam için Enter, iptal için Esc",
                    self.title
                ),
                format!(
                    "{}: selecione os compartimentos (polilinhas fechadas): um clique numa linha, ou arraste uma janela para apanhar muitos de uma vez. Enter para continuar, Esc para cancelar",
                    self.title
                ),
                format!(
                    "{}: zaznacz pomieszczenia (zamknięte polilinie): kliknij linię albo przeciągnij okno, aby wziąć wiele naraz. Enter, aby kontynuować, Esc, aby anulować",
                    self.title
                ),
            )
        } else {
            tr!(
                format!(
                    "{}: {} vani selezionati (evidenziati, bordo verde). Aggiungine altri con clic o finestra, Maiusc+clic \
                     per toglierne uno, Invio per continuare",
                    self.title,
                    self.chosen.len()
                ),
                format!(
                    "{}: {} rooms selected (highlighted, green outline). Add more by click or window, Shift+click to drop \
                     one, Enter to go on",
                    self.title,
                    self.chosen.len()
                ),
                format!(
                    "{}: {} estancias seleccionadas (resaltadas, contorno verde). Añada más con clic o ventana, Mayús+clic para quitar una, Intro para continuar",
                    self.title,
                    self.chosen.len()
                ),
                format!(
                    "{} : {} pièces sélectionnées (en surbrillance, contour vert). Ajoutez-en d'autres par clic ou fenêtre, Maj+clic pour en retirer une, Entrée pour continuer",
                    self.title,
                    self.chosen.len()
                ),
                format!(
                    "{}: {} oda seçildi (vurgulu, yeşil kontur). Tıklama veya pencereyle ekleyin, birini çıkarmak için Shift+tık, devam için Enter",
                    self.title,
                    self.chosen.len()
                ),
                format!(
                    "{}: {} compartimentos selecionados (realçados, contorno verde). Acrescente mais com clique ou janela, Shift+clique para retirar um, Enter para continuar",
                    self.title,
                    self.chosen.len()
                ),
                format!(
                    "{}: zaznaczono {} pomieszczeń (podświetlone, zielony obrys). Dodaj kolejne kliknięciem lub oknem, Shift+klik, aby usunąć jedno, Enter, aby kontynuować",
                    self.title,
                    self.chosen.len()
                ),
            )
        };
        with_msg(&self.msg, p)
    }
    fn is_selection_gathering(&self) -> bool {
        self.phase == PickPhase::Rooms
    }
    fn accepts_drag_selection(&self) -> bool {
        self.phase == PickPhase::Rooms
    }
    fn needs_object_pick(&self) -> bool {
        self.phase == PickPhase::Outer
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        (self.phase == PickPhase::Ask).then(perimeter_ask_def)
    }
    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        let DialogResponse::Submitted(m) = response else {
            return CommandStep::Cancel;
        };
        self.phase = if get_choice(&m, "do", 0) == 1 { PickPhase::Outer } else { PickPhase::Rooms };
        CommandStep::NeedPoint
    }
    fn on_selection_complete(&mut self, handles: Vec<Handle>) -> CommandStep {
        if self.phase == PickPhase::Outer {
            let i = self.rooms.iter().position(|r| handles.contains(&r.handle));
            return self.choose_outer(i);
        }
        self.sync(&handles);
        CommandStep::NeedPoint
    }
    // Hosts that send plain clicks instead of selections: a click inside a
    // room, or on its polyline, toggles it.
    fn on_point(&mut self, pt: [f64; 3]) -> CommandStep {
        match self.phase {
            PickPhase::Ask => CommandStep::NeedPoint,
            PickPhase::Outer => {
                let i = self.outline_at(pt);
                self.choose_outer(i)
            }
            PickPhase::Rooms => {
                let i = self.room_at(pt);
                self.toggle(i)
            }
        }
    }
    fn on_object_pick(&mut self, handle: Handle, pt: [f64; 3]) -> CommandStep {
        if self.phase == PickPhase::Outer {
            let i = self.rooms.iter().position(|r| r.handle == handle).or_else(|| self.outline_at(pt));
            return self.choose_outer(i);
        }
        let i = self.rooms.iter().position(|r| r.handle == handle).or_else(|| self.room_at(pt));
        self.toggle(i)
    }
    fn on_cursor_move(&mut self, _pt: [f64; 3]) -> Vec<PreviewWire> {
        let mut w: Vec<PreviewWire> = self.chosen.iter().map(|&i| PreviewWire::with_color(ring3(&self.rooms[i].pts, self.rooms[i].z), GREEN)).collect();
        if let Some(o) = self.outer {
            w.push(PreviewWire::with_color(ring3(&self.rooms[o].pts, self.rooms[o].z), ORANGE));
        }
        w
    }
    fn on_enter(&mut self) -> CommandStep {
        match self.phase {
            PickPhase::Ask => return CommandStep::NeedPoint,
            // No perimeter: go on to the rooms.
            PickPhase::Outer => {
                self.phase = PickPhase::Rooms;
                self.msg = None;
                return CommandStep::NeedPoint;
            }
            PickPhase::Rooms => {}
        }
        if self.chosen.is_empty() {
            return CommandStep::Cancel;
        }
        let hs: Vec<String> = self.chosen.iter().map(|&i| format!("{:X}", self.rooms[i].handle.value())).collect();
        deferred(self.verb, hs.join(","))
    }
}

// ── Dialog helpers ──────────────────────────────────────────────────────────

pub(crate) fn info(text: String) -> DialogControl {
    DialogControl::InfoText { text, align_h: None }
}

pub(crate) fn number(id: &str, label: &str, default: f64) -> DialogControl {
    DialogControl::Number { id: id.into(), label: label.into(), default, min: Some(0.0), max: None, step: None }
}

pub(crate) fn checkbox(id: &str, label: &str, default: bool) -> DialogControl {
    DialogControl::Checkbox { id: id.into(), label: label.into(), default }
}

/// A fold-out section of help texts (closed at first).
fn help_section(id: &str, title: &str, paragraphs: Vec<String>) -> DialogControl {
    DialogControl::Fields { id: id.into(), title: Some(title.into()), controls: paragraphs.into_iter().map(info).collect(), collapsed: true }
}

pub(crate) fn get_num(m: &HashMap<String, DialogValue>, id: &str) -> Option<f64> {
    match m.get(id)? {
        DialogValue::Number(v) => Some(*v),
        DialogValue::Text(s) => commands::parse_num(s),
        _ => None,
    }
}

pub(crate) fn get_bool(m: &HashMap<String, DialogValue>, id: &str, default: bool) -> bool {
    match m.get(id) {
        Some(DialogValue::Bool(b)) => *b,
        _ => default,
    }
}

fn get_path(m: &HashMap<String, DialogValue>, id: &str) -> Option<String> {
    match m.get(id)? {
        DialogValue::FilePath(s) | DialogValue::Text(s) => {
            let s = s.trim().trim_matches('"').to_string();
            (!s.is_empty()).then_some(s)
        }
        _ => None,
    }
}

fn csv_picker(default: &str) -> DialogControl {
    DialogControl::FilePicker {
        id: "csv_path".into(),
        label: tr!("File del libretto", "Book file", "Archivo del libro", "Fichier du carnet", "Defter dosyası", "Ficheiro do caderno", "Plik dziennika").into(),
        default_path: default.into(),
        filter_name: tr!("Libretto misure (CSV)", "Measures book (CSV)", "Libro de medidas (CSV)", "Carnet de mesures (CSV)", "Ölçü defteri (CSV)", "Caderno de medidas (CSV)", "Dziennik pomiarów (CSV)").into(),
        extensions: vec!["csv".into()],
        save: true,
    }
}

/// The paragraphs of the fold-out help in the measures dialog.
fn how_to_measure(multi: bool) -> Vec<String> {
    let mut v = vec![
        tr!(
            "COME SI USA — la finestra contiene tutti i vani, uno sotto l'altro dal vano 1 all'ultimo: scorri con la \
             barra a destra e scrivi lati e diagonali di ciascuno. Poi premi Calcola: il disegno si aggiorna da solo. \
             Quello che scrivi resta memorizzato anche se chiudi la finestra.",
            "HOW IT WORKS — the window holds all the rooms, one below the other from room 1 to the last: scroll with \
             the bar on the right and type the sides and diagonals of each. Then press Compute: the drawing updates by \
             itself. What you type is kept even if you close the window.",
            "CÓMO FUNCIONA — la ventana contiene todas las estancias, una debajo de otra, de la 1 a la última: desplácese con la barra de la derecha y escriba lados y diagonales de cada una. Después pulse Calcular: el dibujo se actualiza solo. Lo que escribe se conserva aunque cierre la ventana.",
            "MODE D'EMPLOI — la fenêtre contient toutes les pièces, l'une sous l'autre de la pièce 1 à la dernière : faites défiler avec la barre de droite et saisissez côtés et diagonales de chacune. Puis appuyez sur Calculer : le dessin se met à jour tout seul. Ce que vous saisissez est conservé même si vous fermez la fenêtre.",
            "NASIL ÇALIŞIR — pencere tüm odaları 1. odadan sonuncusuna kadar alt alta içerir: sağdaki çubukla kaydırın ve her birinin kenarlarını ve köşegenlerini girin. Sonra Hesapla'ya basın: çizim kendiliğinden güncellenir. Yazdıklarınız pencereyi kapatsanız da saklanır.",
            "COMO FUNCIONA — a janela contém todos os compartimentos, um debaixo do outro, do 1 ao último: desloque com a barra à direita e escreva lados e diagonais de cada um. Depois prima Calcular: o desenho atualiza-se sozinho. O que escreve fica guardado mesmo que feche a janela.",
            "JAK TO DZIAŁA — okno zawiera wszystkie pomieszczenia, jedno pod drugim od 1 do ostatniego: przewijaj paskiem po prawej i wpisz boki i przekątne każdego. Potem naciśnij Oblicz: rysunek aktualizuje się sam. To, co wpiszesz, zostaje zapamiętane nawet po zamknięciu okna.",
        )
        .to_string(),
        tr!(
            "LATI E DIAGONALI — misura ogni parete da spigolo a spigolo, sempre alla stessa altezza. Un vano di n \
             spigoli vuole tutti i lati e almeno n−3 diagonali (1 per un rettangolo, 3 per una L): quelle proposte \
             passano dentro il vano. Una diagonale in più fa da controllo: è l'unico modo per accorgersi di una \
             cifra letta male.",
            "SIDES AND DIAGONALS — measure each wall from corner to corner, always at the same height. A room of n \
             corners needs all sides and at least n−3 diagonals (1 for a rectangle, 3 for an L): the proposed ones run \
             inside the room. One more diagonal is the check: the only way to notice a misread digit.",
            "LADOS Y DIAGONALES — mida cada pared de esquina a esquina, siempre a la misma altura. Una estancia de n esquinas necesita todos los lados y al menos n−3 diagonales (1 para un rectángulo, 3 para una L): las propuestas pasan por dentro de la estancia. Una diagonal más sirve de control: es la única forma de notar una cifra mal leída.",
            "CÔTÉS ET DIAGONALES — mesurez chaque mur d'angle à angle, toujours à la même hauteur. Une pièce de n angles demande tous les côtés et au moins n−3 diagonales (1 pour un rectangle, 3 pour un L) : celles proposées passent à l'intérieur de la pièce. Une diagonale de plus sert de contrôle : c'est le seul moyen de repérer un chiffre mal lu.",
            "KENARLAR VE KÖŞEGENLER — her duvarı köşeden köşeye, hep aynı yükseklikte ölçün. n köşeli bir oda tüm kenarları ve en az n−3 köşegeni gerektirir (dikdörtgen için 1, L için 3): önerilenler odanın içinden geçer. Bir köşegen fazlası kontrol işi görür: yanlış okunmuş bir rakamı fark etmenin tek yolu budur.",
            "LADOS E DIAGONAIS — meça cada parede de canto a canto, sempre à mesma altura. Um compartimento de n cantos precisa de todos os lados e de pelo menos n−3 diagonais (1 para um retângulo, 3 para um L): as propostas passam por dentro do compartimento. Uma diagonal a mais serve de controlo: é a única forma de dar por um algarismo mal lido.",
            "BOKI I PRZEKĄTNE — zmierz każdą ścianę od narożnika do narożnika, zawsze na tej samej wysokości. Pomieszczenie o n narożnikach wymaga wszystkich boków i co najmniej n−3 przekątnych (1 dla prostokąta, 3 dla kształtu L): proponowane przechodzą wewnątrz pomieszczenia. Jedna przekątna więcej służy jako kontrola: to jedyny sposób, by zauważyć źle odczytaną cyfrę.",
        )
        .to_string(),
        tr!(
            "VINCOLI — al posto di una diagonale: uno spigolo e il suo angolo (A, 90) oppure un lato orizzontale o \
             verticale (A-B, orizzontale). Ognuno vale una misura e riceve il suo scarto.",
            "CONSTRAINTS — instead of a diagonal: a corner and its angle (A, 90) or a horizontal or vertical side \
             (A-B, horizontal). Each counts as a measure and gets its residual.",
            "RESTRICCIONES — en lugar de una diagonal: una esquina y su ángulo (A, 90) o un lado horizontal o vertical (A-B, horizontal). Cada una cuenta como una medida y recibe su residuo.",
            "CONTRAINTES — à la place d'une diagonale : un angle et sa valeur (A, 90) ou un côté horizontal ou vertical (A-B, horizontal). Chacune compte comme une mesure et reçoit son résidu.",
            "KISITLAR — köşegen yerine: bir köşe ve açısı (A, 90) veya yatay ya da dikey bir kenar (A-B, yatay). Her biri bir ölçü sayılır ve kendi artığını alır.",
            "RESTRIÇÕES — em vez de uma diagonal: um canto e o seu ângulo (A, 90) ou um lado horizontal ou vertical (A-B, horizontal). Cada uma conta como uma medida e recebe o seu resíduo.",
            "WARUNKI — zamiast przekątnej: narożnik i jego kąt (A, 90) lub bok poziomy albo pionowy (A-B, poziomy). Każdy liczy się jako pomiar i otrzymuje swoją odchyłkę.",
        )
        .to_string(),
        tr!(
            "PORTE E FINESTRE — premi \"＋ Aggiungi porta o finestra\" e clicca sul disegno, sul muro, nel punto dove \
             si trova. Poi scrivi la distanza dallo spigolo allo stipite, la larghezza e lo spessore del muro \
             misurato nella porta.",
            "DOORS AND WINDOWS — press \"＋ Add a door or window\" and click on the drawing, on the wall, where it is. \
             Then type the distance from the corner to the jamb, the width and the wall thickness measured in the door.",
            "PUERTAS Y VENTANAS — elija \"Añadir puerta o ventana\" y haga clic en el dibujo, sobre el muro, donde se encuentra. Después escriba la distancia de la esquina a la jamba, la anchura y el espesor del muro medido en la puerta.",
            "PORTES ET FENÊTRES — choisissez \"Ajouter une porte ou une fenêtre\" et cliquez sur le dessin, sur le mur, à l'endroit où elle se trouve. Saisissez ensuite la distance de l'angle au tableau, la largeur et l'épaisseur du mur mesurée dans la porte.",
            "KAPILAR VE PENCERELER — \"Kapı veya pencere ekle\" seçin ve çizimde, duvarın üzerinde, bulunduğu yere tıklayın. Sonra köşeden kasaya uzaklığı, genişliği ve kapıda ölçülen duvar kalınlığını girin.",
            "PORTAS E JANELAS — escolha \"Acrescentar porta ou janela\" e clique no desenho, sobre a parede, onde ela se encontra. Depois escreva a distância do canto à ombreira, a largura e a espessura da parede medida na porta.",
            "DRZWI I OKNA — wybierz \"Dodaj drzwi lub okno\" i kliknij na rysunku, na ścianie, w miejscu, gdzie się znajdują. Następnie wpisz odległość od narożnika do ościeża, szerokość i grubość ściany zmierzoną w drzwiach.",
        )
        .to_string(),
    ];
    if multi {
        v.push(
            tr!(
                "NOMI DEGLI SPIGOLI — sul disegno ogni spigolo ha solo la sua lettera e il vano il suo numero: lo spigolo \
                 B del vano 3 si scrive 3B (nella scheda del vano 3 basta B).",
                "CORNER NAMES — on the drawing each corner has its letter only and the room its number: corner B of room 3 \
                 is written 3B (in room 3's page B is enough).",
                "NOMBRES DE LAS ESQUINAS — en el dibujo cada esquina lleva solo su letra y la estancia su número: la esquina B de la estancia 3 se escribe 3B (en la ficha de la estancia 3 basta B).",
                "NOMS DES ANGLES — sur le dessin chaque angle porte seulement sa lettre et la pièce son numéro : l'angle B de la pièce 3 s'écrit 3B (dans la fiche de la pièce 3, B suffit).",
                "KÖŞE ADLARI — çizimde her köşede yalnızca harfi, odada ise numarası yazar: 3. odanın B köşesi 3B olarak yazılır (3. odanın sayfasında B yeterlidir).",
                "NOMES DOS CANTOS — no desenho cada canto tem só a sua letra e o compartimento o seu número: o canto B do compartimento 3 escreve-se 3B (na ficha do compartimento 3 basta B).",
                "NAZWY NAROŻNIKÓW — na rysunku każdy narożnik ma tylko swoją literę, a pomieszczenie swój numer: narożnik B pomieszczenia 3 zapisuje się jako 3B (na karcie pomieszczenia 3 wystarczy B).",
            )
            .to_string(),
        );
        v.push(
            tr!(
                "COLLEGARE I VANI — una porta tra due vani li collega da sola: cliccando sul muro tra i due, il plugin \
                 riconosce i due lati; servono lo spessore del muro e la distanza della porta dallo spigolo misurata \
                 in tutti e due i vani. Senza porta, usa \"Altre misure tra vani\": due spigoli (1B, 2D) per una \
                 distanza, oppure un lato e uno spigolo (1B-1C, 2A) per lo spessore di un muro.",
                "LINKING ROOMS — a door between two rooms links them by itself: click the wall between them and the \
                 plugin finds both sides; it needs the wall thickness and the door's distance from the corner measured \
                 in both rooms. With no door, use \"Other measures between rooms\": two corners (1B, 2D) for a distance, \
                 or a side and a corner (1B-1C, 2A) for a wall thickness.",
                "ENLAZAR ESTANCIAS — una puerta entre dos estancias las enlaza por sí sola: haga clic en el muro entre ellas y el plugin encuentra los dos lados; necesita el espesor del muro y la distancia de la puerta a la esquina medida en las dos estancias. Sin puerta, use \"Otras medidas entre estancias\": dos esquinas (1B, 2D) para una distancia, o un lado y una esquina (1B-1C, 2A) para un espesor de muro.",
                "LIER LES PIÈCES — une porte entre deux pièces les lie à elle seule : cliquez sur le mur qui les sépare et le plugin trouve les deux côtés ; il faut l'épaisseur du mur et la distance de la porte à l'angle mesurée dans les deux pièces. Sans porte, utilisez \"Autres mesures entre pièces\" : deux angles (1B, 2D) pour une distance, ou un côté et un angle (1B-1C, 2A) pour une épaisseur de mur.",
                "ODALARI BAĞLAMAK — iki oda arasındaki kapı onları tek başına bağlar: aradaki duvara tıklayın, eklenti iki kenarı bulur; duvar kalınlığı ve iki odada ölçülen kapının köşeye uzaklığı gerekir. Kapı yoksa \"Odalar arası diğer ölçüler\" kullanın: uzaklık için iki köşe (1B, 2D) veya duvar kalınlığı için bir kenar ve bir köşe (1B-1C, 2A).",
                "LIGAR COMPARTIMENTOS — uma porta entre dois compartimentos liga-os por si só: clique na parede entre eles e o plugin encontra os dois lados; é precisa a espessura da parede e a distância da porta ao canto medida nos dois compartimentos. Sem porta, use \"Outras medidas entre compartimentos\": dois cantos (1B, 2D) para uma distância, ou um lado e um canto (1B-1C, 2A) para uma espessura de parede.",
                "WIĄZANIE POMIESZCZEŃ — drzwi między dwoma pomieszczeniami same je wiążą: kliknij ścianę między nimi, a wtyczka znajdzie oba boki; potrzebna jest grubość ściany i odległość drzwi od narożnika zmierzona w obu pomieszczeniach. Bez drzwi użyj \"Inne pomiary między pomieszczeniami\": dwa narożniki (1B, 2D) dla odległości albo bok i narożnik (1B-1C, 2A) dla grubości ściany.",
            )
            .to_string(),
        );
    }
    v.push(
        tr!(
            "MISURE MANCANTI E UNITÀ — una casella vuota non viene usata; se mancano misure (mobili, ostacoli) il \
             plugin completa la forma con gli angoli del disegno e lo segnala in rosso (si può spegnere nelle \
             Opzioni). Le misure vanno nelle unità del disegno; la virgola decimale va bene.",
            "MISSING MEASURES AND UNITS — an empty box is not used; if measures are missing (furniture, obstacles) the \
             plugin finishes the shape with the drawing's angles and says so in red (can be turned off in Options). \
             Type the measures in drawing units; a decimal comma is fine.",
            "MEDIDAS QUE FALTAN Y UNIDADES — una casilla vacía no se usa; si faltan medidas (muebles, obstáculos) el plugin completa la forma con los ángulos del dibujo y lo indica en rojo (se puede desactivar en Opciones). Escriba las medidas en unidades del dibujo; la coma decimal vale.",
            "MESURES MANQUANTES ET UNITÉS — une case vide n'est pas utilisée ; s'il manque des mesures (meubles, obstacles), le plugin complète la forme avec les angles du dessin et le signale en rouge (désactivable dans Options). Saisissez les mesures en unités du dessin ; la virgule décimale est acceptée.",
            "EKSİK ÖLÇÜLER VE BİRİMLER — boş bir kutu kullanılmaz; ölçü eksikse (mobilya, engeller) eklenti şekli çizimin açılarıyla tamamlar ve bunu kırmızıyla belirtir (Seçenekler'den kapatılabilir). Ölçüleri çizim biriminde girin; ondalık virgül kabul edilir.",
            "MEDIDAS EM FALTA E UNIDADES — uma caixa vazia não é usada; se faltarem medidas (móveis, obstáculos) o plugin completa a forma com os ângulos do desenho e assinala-o a vermelho (pode desativar-se em Opções). Escreva as medidas em unidades do desenho; a vírgula decimal é aceite.",
            "BRAKUJĄCE POMIARY I JEDNOSTKI — puste pole nie jest używane; jeśli brakuje pomiarów (meble, przeszkody), wtyczka uzupełnia kształt kątami z rysunku i zaznacza to na czerwono (można wyłączyć w Opcjach). Wpisuj pomiary w jednostkach rysunku; przecinek dziesiętny jest akceptowany.",
        )
        .to_string(),
    );
    v
}

// ── Doors by a click on the drawing ─────────────────────────────────────────

/// The wall a door or window was clicked on: a side of a room, from the
/// corner nearer the click, and — when another room lies just behind it —
/// the facing side of that room, from the corner facing the first one.
#[derive(Clone, Debug, PartialEq)]
pub struct DoorSpot {
    pub room: usize,
    pub from: usize,
    pub to: usize,
    pub other: Option<(usize, usize, usize)>,
}

impl DoorSpot {
    pub fn encode(&self) -> String {
        let o = match self.other {
            Some((q, k, l)) => format!("{q},{k},{l}"),
            None => "-".into(),
        };
        format!("{},{},{};{o}", self.room, self.from, self.to)
    }

    pub fn decode(s: &str) -> Option<Self> {
        let mut parts = s.split(';');
        let three = |t: &str| -> Option<(usize, usize, usize)> {
            let v: Vec<usize> = t.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            (v.len() == 3).then(|| (v[0], v[1], v[2]))
        };
        let (room, from, to) = three(parts.next()?)?;
        let other = parts.next().and_then(three);
        Some(DoorSpot { room, from, to, other })
    }

    /// Whether the indices exist in `survey` and name real sides.
    fn fits(&self, survey: &Survey) -> bool {
        let side = |r: usize, i: usize, j: usize| {
            survey.rooms.get(r).is_some_and(|room| {
                let n = room.len();
                i < n && j < n && (j == (i + 1) % n || i == (j + 1) % n)
            })
        };
        side(self.room, self.from, self.to) && self.other.is_none_or(|(q, k, l)| q != self.room && side(q, k, l))
    }
}

/// The side nearest to `pt` and, if any, the facing side of the room behind
/// that wall (roughly parallel, opposite the click, on the outside).
pub fn find_spot(rooms: &[Vec<P2>], pt: P2) -> Option<DoorSpot> {
    let longest = rooms
        .iter()
        .flat_map(|r| (0..r.len()).map(move |i| solve::dist(r[i], r[(i + 1) % r.len()])))
        .fold(0.0f64, f64::max);
    let mut best: Option<(f64, usize, usize)> = None;
    for (r, room) in rooms.iter().enumerate() {
        for i in 0..room.len() {
            let d = crate::labels::seg_dist(pt, room[i], room[(i + 1) % room.len()]);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, r, i));
            }
        }
    }
    let (d, r, i) = best?;
    if d > longest * 0.3 {
        return None;
    }
    let j = (i + 1) % rooms[r].len();
    let (a, b) = (rooms[r][i], rooms[r][j]);
    let len = solve::dist(a, b);
    if len <= 0.0 {
        return None;
    }
    let (from, to) = if solve::dist(pt, a) <= solve::dist(pt, b) { (i, j) } else { (j, i) };
    let u = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
    let on_first = solve::foot(pt, a, b);

    let mut other: Option<(f64, usize, usize, usize)> = None;
    for (q, room) in rooms.iter().enumerate() {
        if q == r {
            continue;
        }
        for k in 0..room.len() {
            let l = (k + 1) % room.len();
            let (c, e) = (room[k], room[l]);
            let le = solve::dist(c, e);
            if le <= 0.0 {
                continue;
            }
            let v = [(e[0] - c[0]) / le, (e[1] - c[1]) / le];
            if (u[0] * v[1] - u[1] * v[0]).abs() > 0.5 {
                continue; // not parallel enough
            }
            let t = ((pt[0] - c[0]) * v[0] + (pt[1] - c[1]) * v[1]) / le;
            if !(0.0..=1.0).contains(&t) {
                continue; // the click is not in front of this side
            }
            let on_second = solve::foot(pt, c, e);
            let gap = solve::dist(on_first, on_second);
            if gap > longest * 0.2 {
                continue;
            }
            // The wall lies outside both rooms.
            if gap > longest * 1e-6 {
                let mid = [(on_first[0] + on_second[0]) / 2.0, (on_first[1] + on_second[1]) / 2.0];
                if commands::point_in_polygon(&rooms[r], mid) || commands::point_in_polygon(room, mid) {
                    continue;
                }
            }
            if other.is_none_or(|o| gap < o.0) {
                let near = rooms[r][from];
                let (f2, t2) = if solve::dist(near, c) <= solve::dist(near, e) { (k, l) } else { (l, k) };
                other = Some((gap, q, f2, t2));
            }
        }
    }
    Some(DoorSpot { room: r, from, to, other: other.map(|o| (o.1, o.2, o.3)) })
}

/// Click on a wall to place a door or window; then the measures dialog
/// opens again on the door's page.
pub struct PickDoorTool {
    rooms: Vec<Vec<P2>>,
    z: f64,
    /// The rooms' handles, as the dialog commands take them.
    key: String,
    msg: Option<String>,
}

impl PickDoorTool {
    pub fn new(rooms: Vec<Vec<P2>>, z: f64, key: String) -> Self {
        PickDoorTool { rooms, z, key, msg: None }
    }

    fn pick(&mut self, pt: [f64; 3]) -> CommandStep {
        match find_spot(&self.rooms, [pt[0], pt[1]]) {
            Some(s) => deferred("RV_PORTAOPEN", format!("{}|{}", self.key, s.encode())),
            None => {
                self.msg = Some(tr!("lì non c'è il muro di un vano scelto", "no wall of a chosen room there", "ahí no hay ningún muro de una estancia elegida", "pas de mur d'une pièce choisie à cet endroit", "orada seçilen bir odanın duvarı yok", "não há aí nenhuma parede de um compartimento escolhido", "nie ma tu ściany wybranego pomieszczenia").into());
                CommandStep::NeedPoint
            }
        }
    }
}

impl InteractiveCommand for PickDoorTool {
    fn prompt(&self) -> String {
        with_msg(
            &self.msg,
            tr!(
                "Porta o finestra: clicca sul muro nel punto dove si trova (tra due vani il plugin riconosce i due lati, \
                 in verde). Invio per tornare alla finestra senza aggiungerla"
                    .to_string(),
                "Door or window: click the wall where it is (between two rooms the plugin finds both sides, in green). \
                 Enter to go back to the window without adding it"
                    .to_string(),
                "Puerta o ventana: haga clic en el muro donde se encuentra (entre dos estancias el plugin encuentra los dos lados, en verde). Intro para volver a la ventana sin añadirla"
                    .to_string(),
                "Porte ou fenêtre : cliquez sur le mur à l'endroit où elle se trouve (entre deux pièces le plugin trouve les deux côtés, en vert). Entrée pour revenir à la fenêtre sans l'ajouter"
                    .to_string(),
                "Kapı veya pencere: bulunduğu yerde duvara tıklayın (iki oda arasında eklenti iki kenarı bulur, yeşil). Eklemeden pencereye dönmek için Enter"
                    .to_string(),
                "Porta ou janela: clique na parede onde ela se encontra (entre dois compartimentos o plugin encontra os dois lados, a verde). Enter para voltar à janela sem a acrescentar"
                    .to_string(),
                "Drzwi lub okno: kliknij ścianę w miejscu, gdzie się znajdują (między dwoma pomieszczeniami wtyczka znajduje oba boki, na zielono). Enter, aby wrócić do okna bez dodawania"
                    .to_string(),
            ),
        )
    }
    fn on_point(&mut self, pt: [f64; 3]) -> CommandStep {
        self.pick(pt)
    }
    fn needs_object_pick(&self) -> bool {
        true
    }
    fn on_object_pick(&mut self, _handle: Handle, pt: [f64; 3]) -> CommandStep {
        self.pick(pt)
    }
    fn on_cursor_move(&mut self, pt: [f64; 3]) -> Vec<PreviewWire> {
        let Some(s) = find_spot(&self.rooms, [pt[0], pt[1]]) else { return Vec::new() };
        let seg = |r: usize, i: usize, j: usize| {
            let (a, b) = (self.rooms[r][i], self.rooms[r][j]);
            PreviewWire::with_color(vec![[a[0], a[1], self.z], [b[0], b[1], self.z]], GREEN)
        };
        let mut w = vec![seg(s.room, s.from, s.to)];
        if let Some((q, k, l)) = s.other {
            w.push(seg(q, k, l));
        }
        w
    }
    fn on_enter(&mut self) -> CommandStep {
        deferred("RV_VANOREOPEN", self.key.clone())
    }
}

/// Click on the outer outline surveyed exactly (a closed polyline); then
/// the measures dialog opens again on the outer walls page.
pub struct PickOuterTool {
    key: String,
    /// Asked right after choosing the rooms: optional, Enter goes on.
    first: bool,
}

impl PickOuterTool {
    pub fn new(key: String) -> Self {
        PickOuterTool { key, first: false }
    }

    pub fn first(key: String) -> Self {
        PickOuterTool { key, first: true }
    }
}

impl InteractiveCommand for PickOuterTool {
    fn prompt(&self) -> String {
        if self.first {
            return tr!(
                "Perimetro fisso dell'edificio (facoltativo): clicca la polilinea chiusa rilevata con la stazione totale, oppure premi Invio per continuare senza",
                "Fixed perimeter of the building (optional): click the closed polyline surveyed with the total station, or press Enter to go on without it",
                "Perímetro fijo del edificio (opcional): haga clic en la polilínea cerrada levantada con la estación total, o pulse Intro para seguir sin él",
                "Périmètre fixe du bâtiment (facultatif) : cliquez sur la polyligne fermée relevée à la station totale, ou appuyez sur Entrée pour continuer sans",
                "Binanın sabit çevresi (isteğe bağlı): total station ile ölçülen kapalı çoklu çizgiye tıklayın veya onsuz devam etmek için Enter'a basın",
                "Perímetro fixo do edifício (opcional): clique na polilinha fechada levantada com a estação total, ou prima Enter para continuar sem ele",
                "Stały obrys budynku (opcjonalnie): kliknij zamkniętą polilinię zmierzoną tachimetrem albo naciśnij Enter, aby kontynuować bez niego",
            )
            .to_string();
        }
        tr!(
            "Poligono esterno: clicca sulla polilinea chiusa rilevata con la stazione totale (resterà ferma). Invio per tornare alla finestra",
            "Outer outline: click the closed polyline surveyed with the total station (it will not move). Enter to go back to the window",
            "Polígono exterior: haga clic en la polilínea cerrada levantada con la estación total (no se moverá). Intro para volver a la ventana",
            "Polygone extérieur : cliquez sur la polyligne fermée relevée à la station totale (elle ne bougera pas). Entrée pour revenir à la fenêtre",
            "Dış poligon: total station ile ölçülen kapalı çoklu çizgiye tıklayın (yerinden oynamaz). Pencereye dönmek için Enter",
            "Polígono exterior: clique na polilinha fechada levantada com a estação total (não se moverá). Enter para voltar à janela",
            "Obrys zewnętrzny: kliknij zamkniętą polilinię zmierzoną tachimetrem (nie zostanie przesunięta). Enter, aby wrócić do okna",
        )
        .to_string()
    }
    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
    fn needs_object_pick(&self) -> bool {
        true
    }
    fn on_object_pick(&mut self, handle: Handle, _pt: [f64; 3]) -> CommandStep {
        if self.key.is_empty() {
            return deferred("RV_ESTERNOPREPICKED", format!("{:X}", handle.value()));
        }
        let tail = if self.first { "|first" } else { "" };
        deferred("RV_ESTERNOSET", format!("{}|{:X}{tail}", self.key, handle.value()))
    }
    fn on_enter(&mut self) -> CommandStep {
        if self.key.is_empty() {
            return deferred("RV_VANOPICK", String::new());
        }
        deferred(if self.first { "RV_VANOFIRST" } else { "RV_VANOREOPEN" }, self.key.clone())
    }
}

/// The window asking for the fixed perimeter of the building (optional).
pub fn perimeter_ask_def() -> DialogDef {
            DialogDef::new(tr!("Perimetro fisso dell'edificio", "Fixed perimeter of the building", "Perímetro fijo del edificio", "Périmètre fixe du bâtiment", "Binanın sabit çevresi", "Perímetro fixo do edifício", "Stały obrys budynku"))
                .with_control(info(
                    tr!(
                        "Facoltativo. Se il perimetro esterno dell'edificio è stato rilevato con la stazione totale ed è \
                         disegnato come polilinea chiusa, puoi usarlo come riferimento fisso: non verrà mai spostato e i vani \
                         si posizioneranno al suo interno, alla distanza dello spessore dei muri esterni. Si può aggiungere \
                         anche dopo, dalla finestra delle misure.",
                        "Optional. If the outer perimeter of the building was surveyed with a total station and is drawn as \
                         a closed polyline, you can use it as a fixed reference: it will never move and the rooms will place \
                         themselves inside it, at the thickness of the outer walls. It can also be added later, from the \
                         measures window.",
                        "Opcional. Si el perímetro exterior del edificio se ha levantado con la estación total y está dibujado como polilínea cerrada, puede usarlo como referencia fija: nunca se moverá y las estancias se colocarán dentro de él, a la distancia del espesor de los muros exteriores. También se puede añadir después, desde la ventana de medidas.",
                        "Facultatif. Si le périmètre extérieur du bâtiment a été relevé à la station totale et dessiné comme une polyligne fermée, vous pouvez l'utiliser comme référence fixe : il ne bougera jamais et les pièces se placeront à l'intérieur, à l'épaisseur des murs extérieurs. On peut aussi l'ajouter plus tard, depuis la fenêtre des mesures.",
                        "İsteğe bağlı. Binanın dış çevresi total station ile ölçüldüyse ve kapalı bir çoklu çizgi olarak çizildiyse, onu sabit referans olarak kullanabilirsiniz: asla yerinden oynamaz ve odalar dış duvar kalınlığı kadar içeride, onun içine yerleşir. Daha sonra ölçü penceresinden de eklenebilir.",
                        "Opcional. Se o perímetro exterior do edifício foi levantado com a estação total e está desenhado como polilinha fechada, pode usá-lo como referência fixa: nunca será movido e os compartimentos colocam-se dentro dele, à distância da espessura das paredes exteriores. Também se pode acrescentar depois, a partir da janela das medidas.",
                        "Opcjonalnie. Jeśli obrys zewnętrzny budynku zmierzono tachimetrem i narysowano jako zamkniętą polilinię, możesz użyć go jako stałego odniesienia: nigdy nie zostanie przesunięty, a pomieszczenia ustawią się w jego wnętrzu, w odległości grubości ścian zewnętrznych. Można go też dodać później w oknie pomiarów.",
                    )
                    .to_string(),
                ))
                .with_control(DialogControl::Choice {
                    id: "do".into(),
                    label: tr!("Cosa vuoi fare?", "What next?", "¿Qué quiere hacer?", "Que voulez-vous faire ?", "Ne yapmak istiyorsunuz?", "O que quer fazer?", "Co chcesz zrobić?").into(),
                    options: vec![
                        tr!("Continua senza perimetro fisso", "Go on without a fixed perimeter", "Seguir sin perímetro fijo", "Continuer sans périmètre fixe", "Sabit çevre olmadan devam et", "Continuar sem perímetro fixo", "Kontynuuj bez stałego obrysu").into(),
                        tr!("Scegli il perimetro: clic sulla sua polilinea nel disegno", "Choose the perimeter: click its polyline in the drawing", "Elegir el perímetro: clic en su polilínea en el dibujo", "Choisir le périmètre : clic sur sa polyligne dans le dessin", "Çevreyi seç: çizimde çoklu çizgisine tıkla", "Escolher o perímetro: clique na sua polilinha no desenho", "Wybierz obrys: kliknij jego polilinię na rysunku").into(),
                    ],
                    default_index: 0,
                })
                .submit_label(tr!("Continua ▸", "Continue ▸", "Continuar ▸", "Continuer ▸", "Devam ▸", "Continuar ▸", "Dalej ▸"))
                .cancel_label(tr!("Annulla", "Cancel", "Cancelar", "Annuler", "İptal", "Cancelar", "Anuluj"))
                .width(560.0)
}

fn perimeter_prompt_answer() -> String {
    tr!(
        "RV_VANO: rispondi nella finestra",
        "RV_VANO: answer in the window",
        "RV_VANO: responda en la ventana",
        "RV_VANO : répondez dans la fenêtre",
        "RV_VANO: pencerede yanıtlayın",
        "RV_VANO: responda na janela",
        "RV_VANO: odpowiedz w oknie",
    )
    .into()
}

fn perimeter_click_prompt() -> String {
    tr!(
        "Perimetro fisso dell'edificio (facoltativo): clicca la polilinea chiusa rilevata con la stazione totale, oppure premi Invio per continuare senza",
        "Fixed perimeter of the building (optional): click the closed polyline surveyed with the total station, or press Enter to go on without it",
        "Perímetro fijo del edificio (opcional): haga clic en la polilínea cerrada levantada con la estación total, o pulse Intro para seguir sin él",
        "Périmètre fixe du bâtiment (facultatif) : cliquez sur la polyligne fermée relevée à la station totale, ou appuyez sur Entrée pour continuer sans",
        "Binanın sabit çevresi (isteğe bağlı): total station ile ölçülen kapalı çoklu çizgiye tıklayın veya onsuz devam etmek için Enter'a basın",
        "Perímetro fixo do edifício (opcional): clique na polilinha fechada levantada com a estação total, ou prima Enter para continuar sem ele",
        "Stały obrys budynku (opcjonalnie): kliknij zamkniętą polilinię zmierzoną tachimetrem albo naciśnij Enter, aby kontynuować bez niego",
    )
    .into()
}

/// Asked in a window right after choosing the rooms: is there a fixed
/// perimeter of the building, surveyed with a total station? (Optional.)
pub struct PerimeterAskDialog {
    key: String,
    done: bool,
}

impl PerimeterAskDialog {
    pub fn new(key: String) -> Self {
        PerimeterAskDialog { key, done: false }
    }
}

impl InteractiveCommand for PerimeterAskDialog {
    fn prompt(&self) -> String {
        tr!(
            "RV_VANO: rispondi nella finestra",
            "RV_VANO: answer in the window",
            "RV_VANO: responda en la ventana",
            "RV_VANO : répondez dans la fenêtre",
            "RV_VANO: pencerede yanıtlayın",
            "RV_VANO: responda na janela",
            "RV_VANO: odpowiedz w oknie",
        )
        .into()
    }
    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
    fn on_enter(&mut self) -> CommandStep {
        CommandStep::Cancel
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.done {
            return None;
        }
        Some(perimeter_ask_def())
    }
    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        self.done = true;
        let DialogResponse::Submitted(m) = response else {
            return CommandStep::Cancel;
        };
        let pick = get_choice(&m, "do", 0) == 1;
        // No rooms yet: asked before choosing them.
        if self.key.is_empty() {
            return if pick { deferred("RV_ESTERNOPRE", String::new()) } else { deferred("RV_VANOPICK", String::new()) };
        }
        if pick {
            deferred("RV_ESTERNOFIRST", self.key.clone())
        } else {
            deferred("RV_VANOFIRST", self.key.clone())
        }
    }
}

/// The result of a calculation, in a window: the same lines as the command
/// line, which is easy to miss.
pub struct ReportDialog {
    lines: Vec<String>,
    /// The sketch of the result (SVG), shown under the first line.
    svg: Option<String>,
    done: bool,
    title: Option<String>,
    /// The command its OK button goes on to, with that button's label.
    next: Option<(String, String)>,
}

impl ReportDialog {
    pub fn new(lines: Vec<String>) -> Self {
        ReportDialog { lines, svg: None, done: false, title: None, next: None }
    }

    /// A short message in a window, with its own title.
    pub fn titled(title: String, lines: Vec<String>) -> Self {
        ReportDialog { lines, svg: None, done: false, title: Some(title), next: None }
    }

    /// The sketch of the result, under the first line.
    pub fn with_svg(mut self, svg: Option<String>) -> Self {
        self.svg = svg;
        self
    }

    /// OK goes on to `verb`, its button reading `label`.
    pub fn then(mut self, verb: &str, label: String) -> Self {
        self.next = Some((verb.to_string(), label));
        self
    }
}

impl InteractiveCommand for ReportDialog {
    fn prompt(&self) -> String {
        tr!("RV_VANO: risultato del calcolo", "RV_VANO: result of the calculation", "RV_VANO: resultado del cálculo", "RV_VANO : résultat du calcul", "RV_VANO: hesap sonucu", "RV_VANO: resultado do cálculo", "RV_VANO: wynik obliczenia").into()
    }
    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
    fn on_enter(&mut self) -> CommandStep {
        CommandStep::Cancel
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.done {
            return None;
        }
        let mut def = DialogDef::new(self.title.clone().unwrap_or_else(|| tr!("Risultato del calcolo", "Result of the calculation", "Resultado del cálculo", "Résultat du calcul", "Hesap sonucu", "Resultado do cálculo", "Wynik obliczenia").to_string()));
        for (i, l) in self.lines.iter().enumerate() {
            let t = l.replacen("RV_VANO: ", "", 1).replacen("RV_VANO : ", "", 1);
            def = def.with_control(info(t.trim().to_string()));
            if i == 0 {
                if let Some(svg) = &self.svg {
                    def = def.with_control(DialogControl::Svg { id: "sketch".into(), svg: svg.clone(), height: None });
                }
            }
        }
        let ok = self.next.as_ref().map_or_else(|| "OK".to_string(), |(_, l)| l.clone());
        Some(def.submit_label(&ok).cancel_label(tr!("Chiudi", "Close", "Cerrar", "Fermer", "Kapat", "Fechar", "Zamknij")).width(640.0))
    }
    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        self.done = true;
        match (&self.next, response) {
            (Some((verb, _)), DialogResponse::Submitted(_)) => deferred(verb, String::new()),
            _ => CommandStep::Cancel,
        }
    }
}

/// Shown after the fixed perimeter is clicked, before choosing the rooms.
pub struct OuterChosenDialog {
    corners: usize,
    done: bool,
}

impl OuterChosenDialog {
    pub fn new(corners: usize) -> Self {
        OuterChosenDialog { corners, done: false }
    }
}

impl InteractiveCommand for OuterChosenDialog {
    fn prompt(&self) -> String {
        tr!(
            "RV_VANO: rispondi nella finestra",
            "RV_VANO: answer in the window",
            "RV_VANO: responda en la ventana",
            "RV_VANO : répondez dans la fenêtre",
            "RV_VANO: pencerede yanıtlayın",
            "RV_VANO: responda na janela",
            "RV_VANO: odpowiedz w oknie",
        )
        .into()
    }
    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
    fn on_enter(&mut self) -> CommandStep {
        CommandStep::Cancel
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        if self.done {
            return None;
        }
        let n = self.corners;
        Some(
            DialogDef::new(tr!("Perimetro fisso dell'edificio", "Fixed perimeter of the building", "Perímetro fijo del edificio", "Périmètre fixe du bâtiment", "Binanın sabit çevresi", "Perímetro fixo do edifício", "Stały obrys budynku"))
                .with_control(info(tr!(
                    format!("Perimetro scelto ({n} vertici): resterà fermo. Ora seleziona i vani (non il perimetro) e premi Invio."),
                    format!("Perimeter chosen ({n} corners): it will stay still. Now select the rooms (not the perimeter) and press Enter."),
                    format!("Perímetro elegido ({n} vértices): quedará fijo. Ahora seleccione las estancias (no el perímetro) y pulse Intro."),
                    format!("Périmètre choisi ({n} sommets) : il restera fixe. Sélectionnez maintenant les pièces (pas le périmètre) et appuyez sur Entrée."),
                    format!("Çevre seçildi ({n} köşe): sabit kalacak. Şimdi odaları seçin (çevreyi değil) ve Enter'a basın."),
                    format!("Perímetro escolhido ({n} vértices): ficará fixo. Agora selecione os compartimentos (não o perímetro) e prima Enter."),
                    format!("Wybrano obrys ({n} wierzchołków): pozostanie nieruchomy. Teraz zaznacz pomieszczenia (nie obrys) i naciśnij Enter."),
                )))
                .submit_label(tr!("Seleziona i vani ▸", "Select the rooms ▸", "Seleccionar las estancias ▸", "Sélectionner les pièces ▸", "Odaları seç ▸", "Selecionar os compartimentos ▸", "Zaznacz pomieszczenia ▸"))
                .cancel_label(tr!("Annulla", "Cancel", "Cancelar", "Annuler", "İptal", "Cancelar", "Anuluj"))
                .width(520.0),
        )
    }
    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        self.done = true;
        match response {
            DialogResponse::Submitted(_) => deferred("RV_VANOPICK", String::new()),
            _ => CommandStep::Cancel,
        }
    }
}

// ── Fixed perimeter and its wall thicknesses ────────────────────────────────

/// Button 1: click the closed polyline of the building's outer perimeter
/// (surveyed with a total station). Enter: no perimeter.
pub struct PerimeterTool {
    rooms: Vec<Room>,
    msg: Option<String>,
}

impl PerimeterTool {
    pub fn new(rooms: Vec<Room>) -> Self {
        PerimeterTool { rooms, msg: None }
    }

    fn pick(&mut self, i: Option<usize>) -> CommandStep {
        match i {
            Some(i) => deferred("RV_PERIMETROSET", format!("{:X}", self.rooms[i].handle.value())),
            None => {
                self.msg = Some(tr!("lì non c'è una polilinea chiusa", "no closed polyline there", "ahí no hay ninguna polilínea cerrada", "pas de polyligne fermée à cet endroit", "orada kapalı çoklu çizgi yok", "não há nenhuma polilinha fechada aí", "nie ma tu zamkniętej polilinii").into());
                CommandStep::NeedPoint
            }
        }
    }

    fn nearest(&self, pt: [f64; 3]) -> Option<usize> {
        let p = [pt[0], pt[1]];
        self.rooms
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let n = r.pts.len();
                (i, (0..n).map(|k| solve::dist(p, seg_foot(p, r.pts[k], r.pts[(k + 1) % n]))).fold(f64::MAX, f64::min))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
}

impl InteractiveCommand for PerimeterTool {
    fn prompt(&self) -> String {
        with_msg(
            &self.msg,
            tr!(
                "Perimetro esterno: clicca la polilinea chiusa del perimetro dell'edificio, rilevata con la stazione totale (resterà ferma). Invio per non usare un perimetro fisso",
                "Outer perimeter: click the closed polyline of the building's perimeter, surveyed with the total station (it will not move). Enter for no fixed perimeter",
                "Perímetro exterior: haga clic en la polilínea cerrada del perímetro del edificio, levantada con la estación total (no se moverá). Intro para no usar perímetro fijo",
                "Périmètre extérieur : cliquez sur la polyligne fermée du périmètre du bâtiment, relevée à la station totale (elle ne bougera pas). Entrée pour ne pas utiliser de périmètre fixe",
                "Dış çevre: binanın total station ile ölçülen kapalı çevre çoklu çizgisine tıklayın (yerinden oynamaz). Sabit çevre kullanmamak için Enter",
                "Perímetro exterior: clique na polilinha fechada do perímetro do edifício, levantada com a estação total (não se moverá). Enter para não usar perímetro fixo",
                "Obrys zewnętrzny: kliknij zamkniętą polilinię obrysu budynku zmierzoną tachimetrem (nie zostanie przesunięta). Enter, aby nie używać stałego obrysu",
            )
            .to_string(),
        )
    }
    fn on_point(&mut self, pt: [f64; 3]) -> CommandStep {
        let i = self.nearest(pt);
        self.pick(i)
    }
    fn needs_object_pick(&self) -> bool {
        true
    }
    fn on_object_pick(&mut self, handle: Handle, pt: [f64; 3]) -> CommandStep {
        let i = self.rooms.iter().position(|r| r.handle == handle).or_else(|| self.nearest(pt));
        self.pick(i)
    }
    fn on_enter(&mut self) -> CommandStep {
        deferred("RV_PERIMETROSET", String::new())
    }
}

/// Button 2: click the sides of the fixed perimeter one by one and give each
/// the thickness of its wall, measured towards the inside.
///
/// The host asks a tool for its window only when the tool starts or after an
/// answer, never after a click: a click therefore hands the tool, with the
/// side to ask, to `RV_SPESSORILATO`, which starts it again with its window.
#[derive(Clone)]
pub struct ThicknessTool {
    pts: Vec<P2>,
    z: f64,
    thick: Vec<Option<f64>>,
    /// The side being asked, in its window.
    asking: Option<usize>,
    last: f64,
    msg: Option<String>,
}

static THICK_RESUME: Mutex<Option<ThicknessTool>> = Mutex::new(None);

/// The thickness tool a click handed over, with the side to ask, once.
pub fn take_thickness_resume() -> Option<ThicknessTool> {
    THICK_RESUME.lock().unwrap_or_else(|e| e.into_inner()).take()
}

impl ThicknessTool {
    /// The side whose window is open, if any.
    pub fn asking(&self) -> Option<usize> {
        self.asking
    }

    /// The perimeter's corners, height and thicknesses so far.
    pub fn state(&self) -> (&[P2], f64, &[Option<f64>]) {
        (&self.pts, self.z, &self.thick)
    }

    pub fn new(pts: Vec<P2>, z: f64, thick: Vec<Option<f64>>, default_t: f64) -> Self {
        let mut thick = thick;
        thick.resize(pts.len(), None);
        let last = thick.iter().flatten().map(|v| v.abs()).last().unwrap_or(default_t);
        ThicknessTool { pts, z, thick, asking: None, last, msg: None }
    }

    fn side_at(&self, pt: [f64; 3]) -> usize {
        let p = [pt[0], pt[1]];
        let n = self.pts.len();
        (0..n).min_by(|&a, &b| {
            let da = solve::dist(p, seg_foot(p, self.pts[a], self.pts[(a + 1) % n]));
            let db = solve::dist(p, seg_foot(p, self.pts[b], self.pts[(b + 1) % n]));
            da.total_cmp(&db)
        }).unwrap_or(0)
    }

    /// The offset of side `k` at thickness `t`: towards the centre of the
    /// perimeter for `t > 0`, towards the outside for `t < 0`.
    fn inner_line(&self, k: usize, t: f64) -> (P2, P2) {
        commands::offset_side(&self.pts, k, t)
    }

    fn side_name(&self, k: usize) -> String {
        format!("E{}–E{}", k + 1, (k + 1) % self.pts.len() + 1)
    }
}

impl InteractiveCommand for ThicknessTool {
    fn prompt(&self) -> String {
        let done = self.thick.iter().filter(|t| t.is_some()).count();
        let n = self.pts.len();
        with_msg(
            &self.msg,
            tr!(
                format!("Spessori muri esterni: clicca un lato del perimetro, poi scrivi spessore e verso: ne nasce la linea parallela ({done} di {n} lati fatti: verde = verso il centro, azzurro = verso l'esterno). Invio per finire"),
                format!("Outer wall thicknesses: click a side of the perimeter, then give thickness and direction: its parallel line is drawn ({done} of {n} sides done: green = towards the centre, light blue = towards the outside). Enter to finish"),
                format!("Espesores de muros exteriores: haga clic en un lado del perímetro y escriba espesor y sentido: se dibuja su línea paralela ({done} de {n} lados hechos: verde = hacia el centro, celeste = hacia el exterior). Intro para terminar"),
                format!("Épaisseurs des murs extérieurs : cliquez sur un côté du périmètre, puis saisissez épaisseur et sens : sa ligne parallèle est tracée ({done} sur {n} côtés faits : vert = vers le centre, bleu clair = vers l'extérieur). Entrée pour terminer"),
                format!("Dış duvar kalınlıkları: çevrenin bir kenarına tıklayın, sonra kalınlık ve yönü yazın: paralel çizgisi çizilir ({n} kenardan {done} tanesi tamam: yeşil = merkeze doğru, açık mavi = dışa doğru). Bitirmek için Enter"),
                format!("Espessuras das paredes exteriores: clique num lado do perímetro e indique espessura e sentido: é desenhada a sua linha paralela ({done} de {n} lados feitos: verde = para o centro, azul-claro = para o exterior). Enter para terminar"),
                format!("Grubości ścian zewnętrznych: kliknij bok obrysu, potem podaj grubość i kierunek: rysowana jest jego linia równoległa ({done} z {n} boków gotowe: zielony = do środka, jasnoniebieski = na zewnątrz). Enter, aby zakończyć"),
            ),
        )
    }
    fn on_point(&mut self, pt: [f64; 3]) -> CommandStep {
        if self.asking.is_some() {
            return CommandStep::NeedPoint;
        }
        let mut next = self.clone();
        next.asking = Some(self.side_at(pt));
        next.msg = None;
        *THICK_RESUME.lock().unwrap_or_else(|e| e.into_inner()) = Some(next);
        deferred("RV_SPESSORILATO", String::new())
    }
    fn needs_object_pick(&self) -> bool {
        self.asking.is_none()
    }
    fn on_object_pick(&mut self, _handle: Handle, pt: [f64; 3]) -> CommandStep {
        self.on_point(pt)
    }
    fn on_cursor_move(&mut self, _pt: [f64; 3]) -> Vec<PreviewWire> {
        let n = self.pts.len();
        let mut w = Vec::new();
        let lines = commands::wall_lines(&self.pts, &self.thick);
        for k in 0..n {
            let (a, b) = (self.pts[k], self.pts[(k + 1) % n]);
            let seg = vec![[a[0], a[1], self.z], [b[0], b[1], self.z]];
            match self.thick[k] {
                Some(t) => {
                    let col = if t < 0.0 { CYAN } else { GREEN };
                    w.push(PreviewWire::with_color(seg, col));
                    let (c, d) = lines[k].unwrap_or_else(|| self.inner_line(k, t));
                    w.push(PreviewWire::with_color(vec![[c[0], c[1], self.z], [d[0], d[1], self.z]], col));
                }
                None => w.push(PreviewWire::with_color(seg, ORANGE)),
            }
        }
        w
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        let k = self.asking?;
        let n = self.pts.len();
        let len = commands::fmt_num(solve::dist(self.pts[k], self.pts[(k + 1) % n]), 2);
        let name = self.side_name(k);
        Some(
            DialogDef::new(tr!(
                format!("Spessore del muro — lato {name}"),
                format!("Wall thickness — side {name}"),
                format!("Espesor del muro — lado {name}"),
                format!("Épaisseur du mur — côté {name}"),
                format!("Duvar kalınlığı — {name} kenarı"),
                format!("Espessura da parede — lado {name}"),
                format!("Grubość ściany — bok {name}"),
            ))
            .with_control(info(tr!(
                format!("Lato {name} del perimetro, lungo {len}. Scrivi lo spessore del muro (misurato nelle finestre o nelle porte) e scegli il verso: sul disegno nasce la linea parallela al lato, a quella distanza. Con il verso verso l'esterno la linea viene disegnata ma il lato non entra nel calcolo dei vani. 0 = nessuno spessore per questo lato."),
                format!("Side {name} of the perimeter, {len} long. Type the wall thickness (measured at the windows or doors) and choose the direction: the line parallel to the side is drawn at that distance. With the direction towards the outside the line is drawn but the side does not count in the rooms' calculation. 0 = no thickness for this side."),
                format!("Lado {name} del perímetro, de {len}. Escriba el espesor del muro (medido en las ventanas o puertas) y elija el sentido: en el dibujo se crea la línea paralela al lado, a esa distancia. Con el sentido hacia el exterior la línea se dibuja pero el lado no entra en el cálculo de las estancias. 0 = sin espesor para este lado."),
                format!("Côté {name} du périmètre, long de {len}. Saisissez l'épaisseur du mur (mesurée aux fenêtres ou aux portes) et choisissez le sens : la ligne parallèle au côté est tracée à cette distance. Avec le sens vers l'extérieur la ligne est tracée mais le côté n'entre pas dans le calcul des pièces. 0 = pas d'épaisseur pour ce côté."),
                format!("Çevrenin {name} kenarı, uzunluk {len}. Duvar kalınlığını yazın (pencerelerde veya kapılarda ölçülen) ve yönü seçin: kenara paralel çizgi o uzaklıkta çizilir. Dışa doğru yönde çizgi çizilir ancak kenar odaların hesabına girmez. 0 = bu kenar için kalınlık yok."),
                format!("Lado {name} do perímetro, com {len}. Escreva a espessura da parede (medida nas janelas ou portas) e escolha o sentido: no desenho nasce a linha paralela ao lado, a essa distância. Com o sentido para o exterior a linha é desenhada mas o lado não entra no cálculo dos compartimentos. 0 = sem espessura para este lado."),
                format!("Bok {name} obrysu, długość {len}. Wpisz grubość ściany (zmierzoną w oknach lub drzwiach) i wybierz kierunek: na rysunku powstaje linia równoległa do boku, w tej odległości. Przy kierunku na zewnątrz linia jest rysowana, ale bok nie wchodzi do obliczeń pomieszczeń. 0 = brak grubości dla tego boku."),
            )))
            .with_control(DialogControl::Number {
                id: "t".into(),
                label: tr!("Spessore", "Thickness", "Espesor", "Épaisseur", "Kalınlık", "Espessura", "Grubość").into(),
                default: self.thick[k].map(f64::abs).unwrap_or(self.last),
                min: Some(0.0),
                max: None,
                step: None,
            })
            .with_control(DialogControl::Choice {
                id: "dir".into(),
                label: tr!("Verso", "Direction", "Sentido", "Sens", "Yön", "Sentido", "Kierunek").into(),
                options: vec![
                    tr!(
                        "Verso il centro del perimetro (interno)",
                        "Towards the centre of the perimeter (inside)",
                        "Hacia el centro del perímetro (interior)",
                        "Vers le centre du périmètre (intérieur)",
                        "Çevrenin merkezine doğru (içeri)",
                        "Para o centro do perímetro (interior)",
                        "Do środka obrysu (do wewnątrz)",
                    )
                    .into(),
                    tr!(
                        "Verso l'esterno (solo disegno, non entra nel calcolo)",
                        "Towards the outside (drawing only, not in the calculation)",
                        "Hacia el exterior (solo dibujo, no entra en el cálculo)",
                        "Vers l'extérieur (dessin seul, hors calcul)",
                        "Dışa doğru (yalnızca çizim, hesaba girmez)",
                        "Para o exterior (só desenho, não entra no cálculo)",
                        "Na zewnątrz (tylko rysunek, poza obliczeniami)",
                    )
                    .into(),
                ],
                default_index: if self.thick[k].is_some_and(|v| v < 0.0) { 1 } else { 0 },
            })
            .with_control(checkbox(
                "all",
                tr!(
                    "Usa questo spessore anche per tutti i lati ancora senza spessore",
                    "Use this thickness also for every side without one yet",
                    "Usar este espesor también para todos los lados aún sin espesor",
                    "Utiliser cette épaisseur aussi pour tous les côtés encore sans épaisseur",
                    "Bu kalınlığı henüz kalınlığı olmayan tüm kenarlar için de kullan",
                    "Usar esta espessura também para todos os lados ainda sem espessura",
                    "Użyj tej grubości także dla wszystkich boków jeszcze bez grubości",
                ),
                false,
            ))
            .submit_label("OK")
            .cancel_label(tr!("Annulla", "Cancel", "Cancelar", "Annuler", "İptal", "Cancelar", "Anuluj"))
            .width(520.0),
        )
    }
    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        let Some(k) = self.asking.take() else {
            return CommandStep::NeedPoint;
        };
        if let DialogResponse::Submitted(m) = response {
            let t = match m.get("t") {
                Some(DialogValue::Number(v)) => *v,
                Some(DialogValue::Text(t)) => commands::parse_num(t).unwrap_or(self.last),
                _ => self.last,
            };
            if t > 0.0 && t.is_finite() {
                // Positive: towards the centre (used by the rooms); negative:
                // towards the outside (drawn only).
                let signed = if get_choice(&m, "dir", 0) == 1 { -t } else { t };
                self.thick[k] = Some(signed);
                self.last = t;
                if get_bool(&m, "all", false) {
                    for x in self.thick.iter_mut().filter(|x| x.is_none()) {
                        *x = Some(signed);
                    }
                }
            } else {
                self.thick[k] = None;
            }
            // Draw the side's offset line and value at once, so a forgotten
            // side shows up on the drawing: the host gives a tool no drawing
            // access, so hand the tool to a command that writes and resumes.
            let mut next = self.clone();
            next.msg = None;
            *THICK_RESUME.lock().unwrap_or_else(|e| e.into_inner()) = Some(next);
            return deferred("RV_SPESSORILATO", String::new());
        }
        CommandStep::NeedPoint
    }
    fn on_enter(&mut self) -> CommandStep {
        if self.asking.is_some() {
            return CommandStep::NeedPoint;
        }
        let list: Vec<String> = self.thick.iter().map(|t| t.map(|v| v.to_string()).unwrap_or_default()).collect();
        deferred("RV_SPESSORISET", list.join(";"))
    }
}

// ── Measures dialog ─────────────────────────────────────────────────────────

/// A page's controls appended to `def`, every id prefixed: several pages in
/// one window. The page's own title becomes nothing (the caller heads it).
fn embed(mut def: DialogDef, page: DialogDef, prefix: &str) -> DialogDef {
    for row in page.rows {
        for c in row.controls {
            def = def.with_control(prefix_ids(c, prefix));
        }
    }
    // What the page says about its controls (API 56–60) goes with them.
    let pre = |id: &String| format!("{prefix}{id}");
    def.disabled.extend(page.disabled.iter().map(pre));
    def.searchable.extend(page.searchable.iter().map(pre));
    def.placeholders.extend(page.placeholders.iter().map(|(k, v)| (pre(k), v.clone())));
    def.tooltips.extend(page.tooltips.iter().map(|(k, v)| (pre(k), v.clone())));
    def
}

fn prefix_ids(c: DialogControl, p: &str) -> DialogControl {
    let pre = |id: String| format!("{p}{id}");
    match c {
        DialogControl::Text { id, label, default } => DialogControl::Text { id: pre(id), label, default },
        DialogControl::Number { id, label, default, min, max, step } => DialogControl::Number { id: pre(id), label, default, min, max, step },
        DialogControl::Checkbox { id, label, default } => DialogControl::Checkbox { id: pre(id), label, default },
        DialogControl::Choice { id, label, options, default_index } => DialogControl::Choice { id: pre(id), label, options, default_index },
        DialogControl::FilePicker { id, label, default_path, filter_name, extensions, save } => DialogControl::FilePicker { id: pre(id), label, default_path, filter_name, extensions, save },
        DialogControl::HostPicker { id, label, table, default } => DialogControl::HostPicker { id: pre(id), label, table, default },
        DialogControl::CadColorPicker { id, label, default } => DialogControl::CadColorPicker { id: pre(id), label, default },
        DialogControl::Fields { id, title, controls, collapsed } => DialogControl::Fields { id: pre(id), title, controls: controls.into_iter().map(|c| prefix_ids(c, p)).collect(), collapsed },
        DialogControl::Row { controls, align_h, align_v } => DialogControl::Row { controls: controls.into_iter().map(|c| prefix_ids(c, p)).collect(), align_h, align_v },
        DialogControl::Column { controls, align_h, align_v } => DialogControl::Column { controls: controls.into_iter().map(|c| prefix_ids(c, p)).collect(), align_h, align_v },
        other => other,
    }
}

/// The values whose id starts with `prefix`, without it (looking inside
/// grouped fields too).
fn sub_map(m: &HashMap<String, DialogValue>, prefix: &str) -> HashMap<String, DialogValue> {
    let mut out = HashMap::new();
    for (k, v) in m {
        if let DialogValue::Fields(inner) = v {
            out.extend(sub_map(inner, prefix));
        }
        if let Some(rest) = k.strip_prefix(prefix) {
            out.insert(rest.to_string(), v.clone());
        }
    }
    out
}

/// The tip of the option «Measures with the mouse».
pub(crate) fn mouse_mode_tip() -> &'static str {
    tr!(
        "Riga di comando: clicca un lato, scrivi il numero e premi Invio (vale anche =2*4). Scrivi ? per aprire la finestrella.",
        "Command line: click a side, type the number and press Enter (=2*4 works too). Type ? to open the small window.",
        "Línea de comandos: haga clic en un lado, escriba el número y pulse Intro (también vale =2*4). Escriba ? para abrir la ventanita.",
        "Ligne de commande : cliquez un côté, saisissez le nombre et appuyez sur Entrée (=2*4 marche aussi). Tapez ? pour ouvrir la petite fenêtre.",
        "Komut satırı: bir kenara tıklayın, sayıyı yazın ve Enter'a basın (=2*4 de olur). Küçük pencereyi açmak için ? yazın.",
        "Linha de comandos: clique num lado, escreva o número e prima Enter (=2*4 também serve). Escreva ? para abrir a pequena janela.",
        "Wiersz poleceń: kliknij bok, wpisz liczbę i naciśnij Enter (działa też =2*4). Wpisz ?, aby otworzyć małe okno.",
    )
}

fn tf(id: String, label: String, default: String) -> DialogControl {
    DialogControl::Text { id, label, default }
}

/// Lay controls out `per_row` to a row; the last row is padded with empty
/// texts so every box keeps the same width.
fn grid(controls: Vec<DialogControl>, per_row: usize) -> Vec<DialogControl> {
    let mut out = Vec::new();
    let mut it = controls.into_iter().peekable();
    while it.peek().is_some() {
        let mut row: Vec<DialogControl> = it.by_ref().take(per_row).collect();
        while row.len() < per_row {
            row.push(info(String::new()));
        }
        out.push(DialogControl::row(row));
    }
    out
}

fn get_text(m: &HashMap<String, DialogValue>, id: &str) -> String {
    match m.get(id) {
        Some(DialogValue::Text(s)) => s.trim().to_string(),
        Some(DialogValue::Number(v)) => v.to_string(),
        _ => String::new(),
    }
}

pub(crate) fn get_choice(m: &HashMap<String, DialogValue>, id: &str, default: usize) -> usize {
    match m.get(id) {
        Some(DialogValue::Choice { index, .. }) => *index,
        _ => default,
    }
}

fn filled(row: &[String], cols: &[usize]) -> bool {
    cols.iter().any(|&c| row.get(c).is_some_and(|s| !s.trim().is_empty()))
}

fn cell(row: &[String], c: usize) -> String {
    row.get(c).cloned().unwrap_or_default()
}

/// Where the measures dialog opens.
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    Hub,
    Door(DoorSpot),
    Outer,
}

#[derive(Clone, Debug, PartialEq)]
enum Page {
    /// Everything in one window: the rooms one under the other, from room 1
    /// to the last, then doors, walls, links and options; Compute at the end.
    All,
    Hub,
    Room(usize),
    Links,
    Openings,
    Options,
    Door(DoorSpot),
    Outer,
    Inner,
    /// Closing without a calculation: delete the letters?
    AskClean,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Room(usize),
    AddDoor,
    Links,
    Openings,
    Options,
    PickOuter,
    Outer,
    Inner,
    Compute,
}

/// The measures dialog: a small hub listing the rooms with their state,
/// from which one room at a time is opened (its sides, diagonals and
/// constraints), doors and windows are added by a click on the drawing,
/// and the calculation is started. Each page stays small whatever the
/// number of rooms.
///
/// Plain text boxes rather than table controls: the host sizes its dialog
/// window to the content and measures a table's rows at their minimum
/// height, so a table opens squashed.
pub struct MeasureDialog {
    handles: Vec<Handle>,
    survey: Survey,
    msg: Option<String>,
    saved: Saved,
    page: Page,
    /// What was typed on the door page, kept when it has to be shown again.
    draft: HashMap<String, DialogValue>,
    /// "Add a door or window" was pressed: after the values are read, go to
    /// the drawing to click the wall.
    add_door: bool,
    /// "Measures with the mouse" was pressed: after the values are read, go
    /// to the drawing to click the sides and diagonals.
    mouse: bool,
}

impl MeasureDialog {
    /// `saved`: what the user typed last time for these rooms.
    pub fn new(handles: Vec<Handle>, survey: &Survey, saved: &Saved, msg: Option<String>) -> Self {
        MeasureDialog { handles, survey: survey.clone(), msg, saved: saved.clone(), page: Page::All, draft: HashMap::new(), add_door: false, mouse: false }
    }

    /// Open on the door page for a wall clicked on the drawing.
    pub fn starting(mut self, start: Start) -> Self {
        match start {
            Start::Door(spot) if spot.fits(&self.survey) => self.page = Page::Door(spot),
            Start::Outer if self.survey.outer >= 3 => self.page = Page::Outer,
            _ => {}
        }
        self
    }

    fn key(&self) -> String {
        self.handles.iter().map(|h| format!("{:X}", h.value())).collect::<Vec<_>>().join(",")
    }

    fn keep(&self) {
        commands::remember(&self.handles, self.saved.clone());
    }

    fn multi(&self) -> bool {
        self.survey.multi()
    }

    fn room_name(&self, r: usize) -> String {
        if self.multi() {
            tr!(format!("vano {}", r + 1), format!("room {}", r + 1), format!("estancia {}", r + 1), format!("pièce {}", r + 1), format!("oda {}", r + 1), format!("compartimento {}", r + 1), format!("pomieszczenie {}", r + 1))
        } else {
            tr!("vano".to_string(), "room".to_string(), "estancia".to_string(), "pièce".to_string(), "oda".to_string(), "compartimento".to_string(), "pomieszczenie".to_string())
        }
    }

    /// First row of room `r` in the sides table.
    fn offset(&self, r: usize) -> usize {
        self.survey.rooms[..r].iter().map(|x| x.len()).sum()
    }

    /// The room a diagonal row belongs to (both corners in it); with one
    /// room, every row.
    fn other_room(&self, row: &[String]) -> Option<usize> {
        if !self.multi() {
            return Some(0);
        }
        let a = self.survey.parse_corner(&cell(row, 0))?;
        let b = self.survey.parse_corner(&cell(row, 1))?;
        (a.0 == b.0).then_some(a.0)
    }

    /// The room a constraint row belongs to.
    fn con_room(&self, row: &[String]) -> usize {
        let at = cell(row, 0);
        self.survey
            .parse_corner(&at)
            .map(|c| c.0)
            .or_else(|| self.survey.parse_room_side(&at).map(|s| s.0))
            .or_else(|| self.survey.parse_side(&at).and_then(|(a, _)| self.survey.rooms_of(a).first().copied()))
            .unwrap_or(0)
    }

    /// Diagonal rows room by room, and the rows between rooms.
    fn split_others(&self) -> (Vec<Vec<Vec<String>>>, Vec<Vec<String>>) {
        let mut per = vec![Vec::new(); self.survey.rooms.len()];
        let mut links = Vec::new();
        for row in &self.saved.others {
            match self.other_room(row) {
                Some(r) => per[r].push(row.clone()),
                None => links.push(row.clone()),
            }
        }
        (per, links)
    }

    fn split_cons(&self) -> Vec<Vec<Vec<String>>> {
        let mut per = vec![Vec::new(); self.survey.rooms.len()];
        for row in &self.saved.constraints {
            per[self.con_room(row)].push(row.clone());
        }
        per
    }

    /// In room `r`'s page a bare letter means that room's corner: A → 3A.
    fn norm(&self, r: usize, s: &str) -> String {
        if !self.multi() {
            return s.trim().to_string();
        }
        s.split(['-', '–', '—', '/'])
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| {
                if p.chars().all(|c| c.is_ascii_alphabetic()) {
                    format!("{}{}", r + 1, p.to_ascii_uppercase())
                } else {
                    p.to_ascii_uppercase()
                }
            })
            .collect::<Vec<_>>()
            .join("-")
    }

    /// Whether room `r` has what it needs, and its state in words.
    fn room_status(&self, r: usize) -> (bool, String) {
        let n = self.survey.rooms[r].len();
        let off = self.offset(r);
        let sides = (0..n).filter(|i| self.saved.sides.get(off + i).is_some_and(|row| !cell(row, 2).is_empty())).count();
        let (per, _) = self.split_others();
        let diags = per[r].iter().filter(|row| !cell(row, 3).is_empty()).count();
        let cons = self.split_cons()[r].iter().filter(|row| !cell(row, 0).is_empty() && !cell(row, 1).is_empty()).count();
        // Sides along the fixed outline: two of them place the room and fix
        // its turn, so fewer diagonals are needed.
        let k = self.outer_rows_of(r);
        let need = if k >= 2 { n.saturating_sub(2 * k) } else { n.saturating_sub(3) };
        let have = diags + cons;
        if sides == n && have >= need {
            let extra = have - need;
            let s = if extra > 0 {
                tr!(format!("✔ completo, {extra} di controllo"), format!("✔ complete, {extra} as a check"), format!("✔ completa, {extra} de control"), format!("✔ complète, {extra} de contrôle"), format!("✔ tamam, {extra} kontrol"), format!("✔ completo, {extra} de controlo"), format!("✔ kompletne, {extra} kontrolnych"))
            } else {
                tr!("✔ completo (senza misura di controllo)".to_string(), "✔ complete (no check measure)".to_string(), "✔ completa (sin medida de control)".to_string(), "✔ complète (sans mesure de contrôle)".to_string(), "✔ tamam (kontrol ölçüsü yok)".to_string(), "✔ completo (sem medida de controlo)".to_string(), "✔ kompletne (bez pomiaru kontrolnego)".to_string())
            };
            (true, s)
        } else {
            let mut parts = Vec::new();
            if sides < n {
                parts.push(tr!(format!("{} lati", n - sides), format!("{} sides", n - sides), format!("{} lados", n - sides), format!("{} côtés", n - sides), format!("{} kenar", n - sides), format!("{} lados", n - sides), format!("{} boków", n - sides)));
            }
            if have < need {
                parts.push(tr!(format!("{} diagonali o vincoli", need - have), format!("{} diagonals or constraints", need - have), format!("{} diagonales o restricciones", need - have), format!("{} diagonales ou contraintes", need - have), format!("{} köşegen veya kısıt", need - have), format!("{} diagonais ou restrições", need - have), format!("{} przekątnych lub warunków", need - have)));
            }
            let and = tr!(" e ", " and ", " y ", " et ", " ve ", " e ", " i ");
            (false, tr!(format!("✘ mancano {}", parts.join(and)), format!("✘ missing {}", parts.join(and)), format!("✘ faltan {}", parts.join(and)), format!("✘ il manque {}", parts.join(and)), format!("✘ eksik {}", parts.join(and)), format!("✘ faltam {}", parts.join(and)), format!("✘ brakuje {}", parts.join(and))))
        }
    }

    /// Outer-wall rows on room `r`'s sides.
    fn outer_rows_of(&self, r: usize) -> usize {
        if self.survey.outer < 3 {
            return 0;
        }
        self.saved.outer_walls.iter().filter(|row| self.survey.parse_room_side(&cell(row, 0)).is_some_and(|x| x.0 == r)).count()
    }

    /// Rooms (1-based) the measures do not tie to room 1 yet.
    fn unlinked(&self) -> Result<Vec<usize>, String> {
        let p = self.survey.parse(&self.saved, &commands::parse_num)?;
        let meas: Vec<solve::Meas> = p.measures.iter().map(|m| m.meas).collect();
        let groups = solve::groups(self.survey.points.len(), &meas);
        let group_of = |r: usize| groups.iter().position(|g| g.contains(&self.survey.point_of[r][0]));
        let main = group_of(0);
        Ok((1..self.survey.rooms.len()).filter(|&r| group_of(r) != main).map(|r| r + 1).collect())
    }

    /// One line per door or window: "P1 porta: 1B-1C ↔ 2D-2A · 0,90 · muro 0,30".
    fn opening_lines(&self) -> Vec<String> {
        let mut out: Vec<(String, String)> = Vec::new();
        for row in self.saved.openings.iter().filter(|r| filled(r, &[0, 1, 2, 3, 4, 5])) {
            let name = cell(row, 0);
            if let Some(line) = out.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                line.1 = line.1.replacen(" · ", &format!(" ↔ {} · ", cell(row, 1)), 1);
                if !cell(row, 5).is_empty() && !line.1.contains(tr!("muro", "wall", "muro", "mur", "duvar", "parede", "ściana")) {
                    line.1 += &format!(" · {} {}", tr!("muro", "wall", "muro", "mur", "duvar", "parede", "ściana"), cell(row, 5));
                }
                continue;
            }
            let mut s = format!("{name} {}: {} · {}", cell(row, 2), cell(row, 1), cell(row, 4));
            if !cell(row, 5).is_empty() {
                s += &format!(" · {} {}", tr!("muro", "wall", "muro", "mur", "duvar", "parede", "ściana"), cell(row, 5));
            }
            out.push((name, s));
        }
        out.into_iter().map(|x| x.1).collect()
    }

    /// The hub's list: what each entry does, its label, and the one
    /// proposed (the first thing still to do).
    fn actions(&self) -> (Vec<Action>, Vec<String>, usize) {
        let mut acts = Vec::new();
        let mut labels = Vec::new();
        let mut first_open = None;
        for r in 0..self.survey.rooms.len() {
            let (ok, status) = self.room_status(r);
            if !ok && first_open.is_none() {
                first_open = Some(acts.len());
            }
            acts.push(Action::Room(r));
            labels.push(tr!(
                format!("Misure del {} — {status}", self.room_name(r)),
                format!("Measures of {} — {status}", self.room_name(r)),
                format!("Medidas de {} — {status}", self.room_name(r)),
                format!("Mesures de la {} — {status}", self.room_name(r)),
                format!("{} ölçüleri — {status}", self.room_name(r)),
                format!("Medidas do {} — {status}", self.room_name(r)),
                format!("Pomiary: {} — {status}", self.room_name(r)),
            ));
        }
        let door = acts.len();
        acts.push(Action::AddDoor);
        labels.push(tr!("Aggiungi porta o finestra (clic sul disegno)", "Add a door or window (click on the drawing)", "Añadir puerta o ventana (clic en el dibujo)", "Ajouter une porte ou une fenêtre (clic sur le dessin)", "Kapı veya pencere ekle (çizime tıkla)", "Acrescentar porta ou janela (clique no desenho)", "Dodaj drzwi lub okno (kliknij na rysunku)").to_string());
        if self.saved.openings.iter().any(|r| filled(r, &[0, 1, 2, 3, 4, 5])) {
            acts.push(Action::Openings);
            labels.push(tr!("Modifica o elimina porte e finestre", "Edit or delete doors and windows", "Modificar o borrar puertas y ventanas", "Modifier ou supprimer portes et fenêtres", "Kapı ve pencereleri düzenle veya sil", "Alterar ou apagar portas e janelas", "Zmień lub usuń drzwi i okna").to_string());
        }
        if self.survey.outer >= 3 {
            acts.push(Action::Outer);
            labels.push(tr!(
                "Muri esterni: spessore verso il poligono esterno fisso",
                "Outer walls: thickness towards the fixed outer outline",
                "Muros exteriores: espesor hacia el polígono exterior fijo",
                "Murs extérieurs : épaisseur vers le polygone extérieur fixe",
                "Dış duvarlar: sabit dış poligona olan kalınlık",
                "Paredes exteriores: espessura até ao polígono exterior fixo",
                "Ściany zewnętrzne: grubość do stałego obrysu zewnętrznego",
            )
            .to_string());
        } else {
            acts.push(Action::PickOuter);
            labels.push(tr!(
                "Poligono esterno fisso, da rilievo celerimetrico (clic sul disegno)",
                "Fixed outer outline, from a total-station survey (click on the drawing)",
                "Polígono exterior fijo, de levantamiento taquimétrico (clic en el dibujo)",
                "Polygone extérieur fixe, issu d'un relevé tachéométrique (clic sur le dessin)",
                "Sabit dış poligon, takeometrik ölçümden (çizime tıkla)",
                "Polígono exterior fixo, de levantamento taqueométrico (clique no desenho)",
                "Stały obrys zewnętrzny z pomiaru tachimetrem (kliknij na rysunku)",
            )
            .to_string());
        }
        if self.multi() {
            let n = self.saved.inner_walls.iter().filter(|r| filled(r, &[0, 1])).count();
            acts.push(Action::Inner);
            labels.push(tr!(
                format!("Muri pieni tra vani, dal retino ({n}): spessori"),
                format!("Solid walls between rooms, from the hatch ({n}): thicknesses"),
                format!("Muros macizos entre estancias, del sombreado ({n}): espesores"),
                format!("Murs pleins entre pièces, d'après la hachure ({n}) : épaisseurs"),
                format!("Odalar arası dolu duvarlar, taramadan ({n}): kalınlıklar"),
                format!("Paredes cheias entre compartimentos, da trama ({n}): espessuras"),
                format!("Pełne ściany między pomieszczeniami, z kreskowania ({n}): grubości"),
            ));
            acts.push(Action::Links);
            labels.push(tr!("Altre misure tra vani (senza porta)", "Other measures between rooms (no door)", "Otras medidas entre estancias (sin puerta)", "Autres mesures entre pièces (sans porte)", "Odalar arası diğer ölçüler (kapısız)", "Outras medidas entre compartimentos (sem porta)", "Inne pomiary między pomieszczeniami (bez drzwi)").to_string());
        }
        acts.push(Action::Options);
        labels.push(tr!("Opzioni (testi, tolleranza, quote, libretto…)", "Options (texts, tolerance, dimensions, book…)", "Opciones (textos, tolerancia, cotas, libro…)", "Options (textes, tolérance, cotes, carnet…)", "Seçenekler (yazılar, tolerans, ölçülendirme, defter…)", "Opções (textos, tolerância, cotas, caderno…)", "Opcje (teksty, tolerancja, wymiary, dziennik…)").to_string());
        let compute = acts.len();
        acts.push(Action::Compute);
        labels.push(tr!("▶ Calcola", "▶ Compute", "▶ Calcular", "▶ Calculer", "▶ Hesapla", "▶ Calcular", "▶ Oblicz").to_string());
        let default = first_open.unwrap_or_else(|| {
            if self.multi() && self.unlinked().is_ok_and(|u| !u.is_empty()) {
                door
            } else {
                compute
            }
        });
        (acts, labels, default)
    }

    /// One heading in the measures window.
    fn heading(text: String) -> DialogControl {
        DialogControl::StyledText { text, style: TextStyle::Heading, align_h: None }
    }

    /// The whole survey in one window, to scroll from room 1 down.
    fn all_page(&self) -> DialogDef {
        let n_rooms = self.survey.rooms.len();
        let mut def = DialogDef::new(if self.multi() {
            tr!(format!("Misure di {n_rooms} vani"), format!("Measures of {n_rooms} rooms"), format!("Medidas de {n_rooms} estancias"), format!("Mesures de {n_rooms} pièces"), format!("{n_rooms} odanın ölçüleri"), format!("Medidas de {n_rooms} compartimentos"), format!("Pomiary {n_rooms} pomieszczeń"))
        } else {
            tr!("Misure del vano".to_string(), "Measures of the room".to_string(), "Medidas de la estancia".to_string(), "Mesures de la pièce".to_string(), "Oda ölçüleri".to_string(), "Medidas do compartimento".to_string(), "Pomiary pomieszczenia".to_string())
        });
        if let Some(m) = &self.msg {
            def = def.with_control(DialogControl::StyledText {
                text: tr!(format!("⚠ Da correggere: {m}."), format!("⚠ To fix: {m}."), format!("⚠ Por corregir: {m}."), format!("⚠ À corriger : {m}."), format!("⚠ Düzeltilecek: {m}."), format!("⚠ A corrigir: {m}."), format!("⚠ Do poprawienia: {m}.")),
                style: TextStyle::Danger,
                align_h: None,
            });
        }
        def = def.with_control(info(
            tr!(
                "Scrivi le misure vano per vano, dal vano 1 all'ultimo: scorri la finestra con la barra a destra. Poi premi \
                 Calcola: le polilinee dei vani vengono portate nella forma calcolata e il disegno si aggiorna da solo. \
                 Le caselle vuote non contano; le misure restano anche se chiudi la finestra.",
                "Type the measures room by room, from room 1 to the last: scroll the window with the bar on the right. Then \
                 press Compute: the room polylines are moved to the computed shape and the drawing updates by itself. Empty \
                 boxes do not count; the measures stay even if you close the window.",
                "Escriba las medidas estancia por estancia, de la estancia 1 a la última: desplace la ventana con la barra de la derecha. Después pulse Calcular: las polilíneas de las estancias toman la forma calculada y el dibujo se actualiza solo. Las casillas vacías no cuentan; las medidas se conservan aunque cierre la ventana.",
                "Saisissez les mesures pièce par pièce, de la pièce 1 à la dernière : faites défiler la fenêtre avec la barre à droite. Puis appuyez sur Calculer : les polylignes des pièces prennent la forme calculée et le dessin se met à jour tout seul. Les cases vides ne comptent pas ; les mesures restent même si vous fermez la fenêtre.",
                "Ölçüleri oda oda, 1. odadan sonuncusuna kadar yazın: pencereyi sağdaki çubukla kaydırın. Sonra Hesapla'ya basın: odaların çoklu çizgileri hesaplanan şekle getirilir ve çizim kendiliğinden güncellenir. Boş kutular sayılmaz; ölçüler pencereyi kapatsanız da saklanır.",
                "Escreva as medidas compartimento a compartimento, do compartimento 1 ao último: desloque a janela com a barra à direita. Depois prima Calcular: as polilinhas dos compartimentos tomam a forma calculada e o desenho atualiza-se sozinho. As caixas vazias não contam; as medidas ficam guardadas mesmo que feche a janela.",
                "Wpisuj pomiary pomieszczenie po pomieszczeniu, od 1 do ostatniego: przewijaj okno paskiem po prawej. Potem naciśnij Oblicz: polilinie pomieszczeń przyjmują obliczony kształt, a rysunek aktualizuje się sam. Puste pola się nie liczą; pomiary zostają, nawet jeśli zamkniesz okno.",
            )
            .to_string(),
        ))
        .with_control(help_section("help", tr!("Come si misura (aiuto) ▸", "How to measure (help) ▸", "Cómo medir (ayuda) ▸", "Comment mesurer (aide) ▸", "Nasıl ölçülür (yardım) ▸", "Como medir (ajuda) ▸", "Jak mierzyć (pomoc) ▸"), how_to_measure(self.multi())));
        if self.survey.outer >= 3 {
            let n = self.saved.outer_walls.iter().filter(|r| !cell(r, 0).trim().is_empty()).count();
            let m = self.survey.outer;
            def = def.with_control(info(tr!(
                format!("Perimetro esterno fisso ({m} lati, non viene modificato): {n} lati dei vani lungo i muri esterni, con lo spessore dato a ogni lato del perimetro."),
                format!("Fixed outer perimeter ({m} sides, never changed): {n} room sides along the outer walls, with the thickness given to each side of the perimeter."),
                format!("Perímetro exterior fijo ({m} lados, no se modifica): {n} lados de estancias junto a los muros exteriores, con el espesor dado a cada lado del perímetro."),
                format!("Périmètre extérieur fixe ({m} côtés, jamais modifié) : {n} côtés de pièces le long des murs extérieurs, avec l'épaisseur donnée à chaque côté du périmètre."),
                format!("Sabit dış çevre ({m} kenar, değiştirilmez): dış duvarlar boyunca {n} oda kenarı, çevrenin her kenarına verilen kalınlıkla."),
                format!("Perímetro exterior fixo ({m} lados, não é alterado): {n} lados de compartimentos junto às paredes exteriores, com a espessura dada a cada lado do perímetro."),
                format!("Stały obrys zewnętrzny ({m} boków, nie jest zmieniany): {n} boków pomieszczeń wzdłuż ścian zewnętrznych, z grubością nadaną każdemu bokowi obrysu."),
            )));
        }
        if self.multi() {
            def = def.with_control(info(match self.unlinked() {
                Ok(u) if u.is_empty() => tr!("Collegamenti: ✔ tutti i vani sono collegati tra loro.".to_string(), "Links: ✔ all rooms are linked.".to_string(), "Enlaces: ✔ todas las estancias están enlazadas.".to_string(), "Liaisons : ✔ toutes les pièces sont liées.".to_string(), "Bağlantılar: ✔ tüm odalar bağlı.".to_string(), "Ligações: ✔ todos os compartimentos estão ligados.".to_string(), "Powiązania: ✔ wszystkie pomieszczenia są powiązane.".to_string()),
                Ok(u) => {
                    let list = u.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ");
                    tr!(
                        format!("Collegamenti: ✘ vani non ancora collegati al vano 1: {list}. Aggiungi una porta, un muro pieno o il perimetro fisso."),
                        format!("Links: ✘ rooms not yet linked to room 1: {list}. Add a door, a solid wall or the fixed perimeter."),
                        format!("Enlaces: ✘ estancias aún no enlazadas con la estancia 1: {list}. Añada una puerta, un muro macizo o el perímetro fijo."),
                        format!("Liaisons : ✘ pièces pas encore liées à la pièce 1 : {list}. Ajoutez une porte, un mur plein ou le périmètre fixe."),
                        format!("Bağlantılar: ✘ 1. odaya henüz bağlı olmayan odalar: {list}. Bir kapı, dolu bir duvar ya da sabit çevre ekleyin."),
                        format!("Ligações: ✘ compartimentos ainda não ligados ao compartimento 1: {list}. Acrescente uma porta, uma parede cheia ou o perímetro fixo."),
                        format!("Powiązania: ✘ pomieszczenia jeszcze niepowiązane z pomieszczeniem 1: {list}. Dodaj drzwi, pełną ścianę albo stały obrys."),
                    )
                }
                Err(e) => format!("⚠ {e}"),
            }));
        }
        def = def.with_control(DialogControl::Button {
            id: "mouse".into(),
            label: tr!(
                "🖱 Inserisci le misure col mouse (clic su lati e diagonali nel disegno)",
                "🖱 Enter the measures with the mouse (click sides and diagonals in the drawing)",
                "🖱 Introducir las medidas con el ratón (clic en lados y diagonales en el dibujo)",
                "🖱 Saisir les mesures à la souris (clic sur côtés et diagonales dans le dessin)",
                "🖱 Ölçüleri fareyle girin (çizimde kenarlara ve köşegenlere tıklayın)",
                "🖱 Introduzir as medidas com o rato (clique em lados e diagonais no desenho)",
                "🖱 Wprowadź pomiary myszą (kliknij boki i przekątne na rysunku)",
            )
            .into(),
            action: None,
            align_h: None,
            width: None,
        });
        // The rooms, one under the other.
        for r in 0..n_rooms {
            let n = self.survey.rooms[r].len();
            let name = self.room_name(r);
            let name = name[..1].to_uppercase() + &name[1..];
            let (ok, status) = self.room_status(r);
            def = def.with_control(Self::heading(tr!(
                format!("{name} — {n} spigoli"),
                format!("{name} — {n} corners"),
                format!("{name} — {n} esquinas"),
                format!("{name} — {n} angles"),
                format!("{name} — {n} köşe"),
                format!("{name} — {n} cantos"),
                format!("{name} — {n} narożników"),
            )));
            def = def.with_control(DialogControl::StyledText { text: status, style: if ok { TextStyle::Success } else { TextStyle::Warning }, align_h: None });
            def = embed(def, self.room_page(r), &format!("r{r}."));
        }
        // Doors and windows.
        def = def.with_control(Self::heading(tr!("Porte e finestre", "Doors and windows", "Puertas y ventanas", "Portes et fenêtres", "Kapılar ve pencereler", "Portas e janelas", "Drzwi i okna").to_string()));
        def = def.with_control(DialogControl::Button {
            id: "add_door".into(),
            label: tr!(
                "＋ Aggiungi porta o finestra (clic sul muro nel disegno)",
                "＋ Add a door or window (click the wall in the drawing)",
                "＋ Añadir puerta o ventana (clic en el muro en el dibujo)",
                "＋ Ajouter une porte ou une fenêtre (clic sur le mur dans le dessin)",
                "＋ Kapı veya pencere ekle (çizimde duvara tıkla)",
                "＋ Acrescentar porta ou janela (clique na parede no desenho)",
                "＋ Dodaj drzwi lub okno (kliknij ścianę na rysunku)",
            )
            .into(),
            action: None,
            align_h: None,
            width: None,
        });
        if self.saved.openings.iter().any(|r| filled(r, &[0, 1])) {
            def = embed(def, self.openings_page(), "op.");
        }
        if self.multi() {
            def = def.with_control(Self::heading(tr!("Muri pieni tra vani (dal retino)", "Solid walls between rooms (from the hatch)", "Muros macizos entre estancias (del sombreado)", "Murs pleins entre pièces (d'après la hachure)", "Odalar arası dolu duvarlar (taramadan)", "Paredes cheias entre compartimentos (da trama)", "Pełne ściany między pomieszczeniami (z kreskowania)").to_string()));
            def = embed(def, self.inner_page(), "iw.");
            def = def.with_control(Self::heading(tr!("Altre misure tra vani", "Other measures between rooms", "Otras medidas entre estancias", "Autres mesures entre pièces", "Odalar arası diğer ölçüler", "Outras medidas entre compartimentos", "Inne pomiary między pomieszczeniami").to_string()));
            def = embed(def, self.links_page(), "lk.");
        }
        def = def.with_control(Self::heading(tr!("Opzioni", "Options", "Opciones", "Options", "Seçenekler", "Opções", "Opcje").to_string()));
        def = embed(def, self.options_page(), "opt.");
        def = def
            .tooltip("mouse", tr!(
                "Clicca un lato o una diagonale nel disegno e scrivi la sua misura; Invio per tornare qui.",
                "Click a side or a diagonal in the drawing and type its measure; Enter to come back here.",
                "Haga clic en un lado o una diagonal en el dibujo y escriba su medida; Intro para volver aquí.",
                "Cliquez un côté ou une diagonale dans le dessin et saisissez sa mesure ; Entrée pour revenir ici.",
                "Çizimde bir kenara veya köşegene tıklayıp ölçüsünü yazın; buraya dönmek için Enter.",
                "Clique num lado ou numa diagonal no desenho e escreva a sua medida; Enter para voltar aqui.",
                "Kliknij bok lub przekątną na rysunku i wpisz jej pomiar; Enter, aby tu wrócić.",
            ))
            .tooltip("add_door", tr!(
                "Clicca il muro dove sta la porta o la finestra, poi scrivi le distanze dagli spigoli.",
                "Click the wall where the door or window is, then type its distances from the corners.",
                "Haga clic en el muro donde está la puerta o la ventana y escriba sus distancias a las esquinas.",
                "Cliquez le mur où se trouve la porte ou la fenêtre, puis saisissez ses distances aux angles.",
                "Kapının veya pencerenin bulunduğu duvara tıklayın, sonra köşelere uzaklıklarını yazın.",
                "Clique na parede onde está a porta ou a janela e escreva as distâncias aos cantos.",
                "Kliknij ścianę, w której są drzwi lub okno, a potem wpisz odległości od narożników.",
            ));
        def.submit_label(tr!("▶ Calcola", "▶ Compute", "▶ Calcular", "▶ Calculer", "▶ Hesapla", "▶ Calcular", "▶ Oblicz"))
            .cancel_label(tr!("Chiudi", "Close", "Cerrar", "Fermer", "Kapat", "Fechar", "Zamknij"))
            .width(780.0)
    }

    /// Read the whole window back.
    fn read_all(&mut self, m: &HashMap<String, DialogValue>) {
        for r in 0..self.survey.rooms.len() {
            let sm = sub_map(m, &format!("r{r}."));
            if !sm.is_empty() {
                self.read_room(r, &sm);
            }
        }
        for (p, f) in [("op.", 0), ("iw.", 1), ("lk.", 2), ("opt.", 3)] {
            let sm = sub_map(m, p);
            if sm.is_empty() {
                continue;
            }
            match f {
                0 => self.read_openings(&sm),
                1 => self.read_inner(&sm),
                2 => self.read_links(&sm),
                _ => self.read_options(&sm),
            }
        }
        // The drawing is always brought to the result.
        self.saved.replace = true;
    }

    fn hub(&self) -> DialogDef {
        let n_rooms = self.survey.rooms.len();
        let mut def = DialogDef::new(if self.multi() {
            tr!(format!("Rilievo di {n_rooms} vani"), format!("Survey of {n_rooms} rooms"), format!("Levantamiento de {n_rooms} estancias"), format!("Relevé de {n_rooms} pièces"), format!("{n_rooms} odanın ölçümü"), format!("Levantamento de {n_rooms} compartimentos"), format!("Pomiar {n_rooms} pomieszczeń"))
        } else {
            tr!("Rilievo del vano".to_string(), "Room survey".to_string(), "Levantamiento de la estancia".to_string(), "Relevé de la pièce".to_string(), "Oda ölçümü".to_string(), "Levantamento do compartimento".to_string(), "Pomiar pomieszczenia".to_string())
        });
        if let Some(m) = &self.msg {
            def = def.with_control(info(tr!(format!("⚠ Da correggere: {m}."), format!("⚠ To fix: {m}."), format!("⚠ Por corregir: {m}."), format!("⚠ À corriger : {m}."), format!("⚠ Düzeltilecek: {m}."), format!("⚠ A corrigir: {m}."), format!("⚠ Do poprawienia: {m}."))));
        }
        let lines: Vec<DialogControl> = (0..n_rooms)
            .map(|r| {
                let n = self.survey.rooms[r].len();
                let name = self.room_name(r);
                let name = name[..1].to_uppercase() + &name[1..];
                info(tr!(
                    format!("{name} ({n} spigoli): {}", self.room_status(r).1),
                    format!("{name} ({n} corners): {}", self.room_status(r).1),
                    format!("{name} ({n} esquinas): {}", self.room_status(r).1),
                    format!("{name} ({n} angles) : {}", self.room_status(r).1),
                    format!("{name} ({n} köşe): {}", self.room_status(r).1),
                    format!("{name} ({n} cantos): {}", self.room_status(r).1),
                    format!("{name} ({n} narożników): {}", self.room_status(r).1),
                ))
            })
            .collect();
        for row in grid(lines, if n_rooms > 6 { 2 } else { 1 }) {
            def = def.with_control(row);
        }
        if self.multi() {
            def = def.with_control(info(match self.unlinked() {
                Ok(u) if u.is_empty() => tr!("Collegamenti: ✔ tutti i vani sono collegati tra loro.".to_string(), "Links: ✔ all rooms are linked.".to_string(), "Enlaces: ✔ todas las estancias están enlazadas.".to_string(), "Liaisons : ✔ toutes les pièces sont liées.".to_string(), "Bağlantılar: ✔ tüm odalar bağlı.".to_string(), "Ligações: ✔ todos os compartimentos estão ligados.".to_string(), "Powiązania: ✔ wszystkie pomieszczenia są powiązane.".to_string()),
                Ok(u) => {
                    let list = u.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ");
                    tr!(
                        format!("Collegamenti: ✘ vani non ancora collegati al vano 1: {list}. Aggiungi una porta sul muro che li separa."),
                        format!("Links: ✘ rooms not yet linked to room 1: {list}. Add a door on the wall between them."),
                        format!("Enlaces: ✘ estancias aún no enlazadas con la estancia 1: {list}. Añada una puerta en el muro que las separa."),
                        format!("Liaisons : ✘ pièces pas encore liées à la pièce 1 : {list}. Ajoutez une porte sur le mur qui les sépare."),
                        format!("Bağlantılar: ✘ 1. odaya henüz bağlı olmayan odalar: {list}. Onları ayıran duvara bir kapı ekleyin."),
                        format!("Ligações: ✘ compartimentos ainda não ligados ao compartimento 1: {list}. Acrescente uma porta na parede que os separa."),
                        format!("Powiązania: ✘ pomieszczenia jeszcze niepowiązane z pomieszczeniem 1: {list}. Dodaj drzwi w ścianie, która je dzieli."),
                    )
                }
                Err(e) => format!("⚠ {e}"),
            }));
        }
        if self.survey.outer >= 3 {
            let n = self.saved.outer_walls.iter().filter(|r| !cell(r, 0).trim().is_empty()).count();
            let t = if self.saved.outer_t.trim().is_empty() { "?".to_string() } else { self.saved.outer_t.trim().to_string() };
            let m = self.survey.outer;
            def = def.with_control(info(tr!(
                format!("Poligono esterno fisso ({m} vertici, non viene modificato): {n} lati dei vani lungo i muri esterni, spessore {t}."),
                format!("Fixed outer outline ({m} corners, never changed): {n} room sides along the outer walls, thickness {t}."),
                format!("Polígono exterior fijo ({m} vértices, no se modifica): {n} lados de estancias junto a los muros exteriores, espesor {t}."),
                format!("Polygone extérieur fixe ({m} sommets, jamais modifié) : {n} côtés de pièces le long des murs extérieurs, épaisseur {t}."),
                format!("Sabit dış poligon ({m} köşe, değiştirilmez): dış duvarlar boyunca {n} oda kenarı, kalınlık {t}."),
                format!("Polígono exterior fixo ({m} vértices, não é alterado): {n} lados de compartimentos junto às paredes exteriores, espessura {t}."),
                format!("Stały obrys zewnętrzny ({m} wierzchołków, nie jest zmieniany): {n} boków pomieszczeń wzdłuż ścian zewnętrznych, grubość {t}."),
            )));
        }
        let doors = self.opening_lines();
        if !doors.is_empty() {
            let shown: Vec<String> = doors.iter().take(8).cloned().collect();
            let more = doors.len() - shown.len();
            let mut text = format!("{}: {}", tr!("Porte e finestre", "Doors and windows", "Puertas y ventanas", "Portes et fenêtres", "Kapılar ve pencereler", "Portas e janelas", "Drzwi i okna"), shown.join("   |   "));
            if more > 0 {
                text += &tr!(format!("   … e altre {more}"), format!("   … and {more} more"), format!("   … y {more} más"), format!("   … et {more} de plus"), format!("   … ve {more} tane daha"), format!("   … e mais {more}"), format!("   … i {more} więcej"));
            }
            def = def.with_control(info(text));
        }
        let (_, labels, default) = self.actions();
        def.with_control(DialogControl::Choice {
            id: "do".into(),
            label: tr!("Cosa vuoi fare?", "What next?", "¿Qué quiere hacer?", "Que voulez-vous faire ?", "Ne yapmak istiyorsunuz?", "O que quer fazer?", "Co chcesz zrobić?").into(),
            options: labels,
            default_index: default,
        })
        .with_control(help_section("help", tr!("Come si usa (aiuto) ▸", "How it works (help) ▸", "Cómo funciona (ayuda) ▸", "Mode d'emploi (aide) ▸", "Nasıl çalışır (yardım) ▸", "Como funciona (ajuda) ▸", "Jak to działa (pomoc) ▸"), how_to_measure(self.multi())))
        .submit_label(tr!("Continua ▸", "Continue ▸", "Continuar ▸", "Continuer ▸", "Devam ▸", "Continuar ▸", "Dalej ▸"))
        .cancel_label(tr!("Chiudi", "Close", "Cerrar", "Fermer", "Kapat", "Fechar", "Zamknij"))
        .width(660.0)
    }

    /// The diagonal and constraint rows shown on room `r`'s page: the ones
    /// kept, then empty spare rows.
    fn room_view(&self, r: usize) -> (Vec<Vec<String>>, Vec<Vec<String>>) {
        let (per, _) = self.split_others();
        let mut others: Vec<Vec<String>> = per[r].iter().filter(|x| filled(x, &[0, 1, 3])).cloned().collect();
        others.extend(std::iter::repeat_n(vec![String::new(); 4], 2));
        let mut cons: Vec<Vec<String>> = self.split_cons()[r].iter().filter(|x| filled(x, &[0, 1])).cloned().collect();
        let total = (cons.len() + 1).max(3).div_ceil(3) * 3;
        cons.resize(total, vec![String::new(); 2]);
        (others, cons)
    }

    fn links_view(&self) -> Vec<Vec<String>> {
        let (_, links) = self.split_others();
        let mut v: Vec<Vec<String>> = links.into_iter().filter(|x| filled(x, &[0, 1, 3])).collect();
        v.extend(std::iter::repeat_n(vec![String::new(); 4], 4));
        v
    }

    fn openings_view(&self) -> Vec<Vec<String>> {
        let mut v: Vec<Vec<String>> = self.saved.openings.iter().filter(|x| filled(x, &[0, 1, 2, 3, 4, 5])).cloned().collect();
        v.extend(std::iter::repeat_n(vec![String::new(); 6], 2));
        v
    }

    fn distance_rows(rows: &[Vec<String>]) -> Vec<DialogControl> {
        let mut cells = Vec::new();
        for (k, r) in rows.iter().enumerate() {
            let drawn = r.get(2).filter(|d| !d.is_empty()).map(|d| format!(" ({d})")).unwrap_or_default();
            cells.push(tf(format!("o{k}a"), tr!("Da", "From", "Desde", "De", "Başlangıç", "De", "Od").into(), cell(r, 0)));
            cells.push(tf(format!("o{k}b"), tr!("A", "To", "Hasta", "À", "Bitiş", "Até", "Do").into(), cell(r, 1)));
            cells.push(tf(format!("o{k}m"), format!("{}{drawn}", tr!("Misurata", "Measured", "Medida", "Mesurée", "Ölçülen", "Medida", "Zmierzony")), cell(r, 3)));
        }
        grid(cells, 6)
    }

    fn room_page(&self, r: usize) -> DialogDef {
        let n = self.survey.rooms[r].len();
        let off = self.offset(r);
        let need = n.saturating_sub(3);
        let name = self.room_name(r);
        let name = name[..1].to_uppercase() + &name[1..];
        let (first, last) = (self.survey.corner(r, 0), self.survey.corner(r, n - 1));
        let mut def = DialogDef::new(tr!(format!("{name} — lati, diagonali, vincoli"), format!("{name} — sides, diagonals, constraints"), format!("{name} — lados, diagonales, restricciones"), format!("{name} — côtés, diagonales, contraintes"), format!("{name} — kenarlar, köşegenler, kısıtlar"), format!("{name} — lados, diagonais, restrições"), format!("{name} — boki, przekątne, warunki")))
            .with_control(info(tr!(
                format!("LATI — spigoli {first} … {last}. Scrivi la misura sotto ogni lato (tra parentesi la lunghezza disegnata)."),
                format!("SIDES — corners {first} … {last}. Type the measure under each side (the drawn length in brackets)."),
                format!("LADOS — esquinas {first} … {last}. Escriba la medida bajo cada lado (entre paréntesis la longitud dibujada)."),
                format!("CÔTÉS — angles {first} … {last}. Saisissez la mesure sous chaque côté (entre parenthèses la longueur dessinée)."),
                format!("KENARLAR — köşeler {first} … {last}. Her kenarın altına ölçüyü girin (parantez içinde çizilen uzunluk)."),
                format!("LADOS — cantos {first} … {last}. Escreva a medida sob cada lado (entre parênteses o comprimento desenhado)."),
                format!("BOKI — narożniki {first} … {last}. Wpisz pomiar pod każdym bokiem (w nawiasie narysowana długość)."),
            )));
        let sides: Vec<DialogControl> = (0..n)
            .map(|i| {
                let row = self.saved.sides.get(off + i).cloned().unwrap_or_default();
                tf(format!("s{i}"), format!("{}  ({})", cell(&row, 0), cell(&row, 1)), cell(&row, 2))
            })
            .collect();
        for row in grid(sides, 4) {
            def = def.with_control(row);
        }
        let (others, cons) = self.room_view(r);
        def = def.with_control(info(if need == 0 {
            tr!(
                "DIAGONALI — un triangolo non ne ha bisogno.".to_string(),
                "DIAGONALS — a triangle needs none.".to_string(),
                "DIAGONALES — un triángulo no las necesita.".to_string(),
                "DIAGONALES — un triangle n'en a pas besoin.".to_string(),
                "KÖŞEGENLER — üçgenin köşegene ihtiyacı yoktur.".to_string(),
                "DIAGONAIS — um triângulo não precisa delas.".to_string(),
                "PRZEKĄTNE — trójkąt ich nie potrzebuje.".to_string(),
            )
        } else {
            tr!(
                format!(
                    "DIAGONALI — ne servono almeno {need} (contando anche i vincoli); una in più fa da controllo. Quelle \
                     proposte passano dentro il vano; nelle righe vuote puoi scriverne altre{}.",
                    if self.multi() { " (basta la lettera: A, C)" } else { "" }
                ),
                format!(
                    "DIAGONALS — at least {need} are needed (constraints count too); one more is a check. The proposed \
                     ones run inside the room; use the empty rows for more{}.",
                    if self.multi() { " (the letter is enough: A, C)" } else { "" }
                ),
                format!(
                    "DIAGONALES — se necesitan al menos {need} (las restricciones también cuentan); una más sirve de control. Las propuestas pasan por dentro de la estancia; use las filas vacías para otras{}.",
                    if self.multi() { " (the letter is enough: A, C)" } else { "" }
                ),
                format!(
                    "DIAGONALES — il en faut au moins {need} (les contraintes comptent aussi) ; une de plus sert de contrôle. Celles proposées passent à l'intérieur de la pièce ; utilisez les lignes vides pour d'autres{}.",
                    if self.multi() { " (the letter is enough: A, C)" } else { "" }
                ),
                format!(
                    "KÖŞEGENLER — en az {need} gerekli (kısıtlar da sayılır); bir fazlası kontrol işi görür. Önerilenler odanın içinden geçer; başkaları için boş satırları kullanın{}.",
                    if self.multi() { " (the letter is enough: A, C)" } else { "" }
                ),
                format!(
                    "DIAGONAIS — são precisas pelo menos {need} (as restrições também contam); uma a mais serve de controlo. As propostas passam por dentro do compartimento; use as linhas vazias para outras{}.",
                    if self.multi() { " (the letter is enough: A, C)" } else { "" }
                ),
                format!(
                    "PRZEKĄTNE — potrzeba co najmniej {need} (warunki też się liczą); jedna więcej służy jako kontrola. Proponowane przechodzą wewnątrz pomieszczenia; użyj pustych wierszy dla innych{}.",
                    if self.multi() { " (the letter is enough: A, C)" } else { "" }
                ),
            )
        }));
        for row in Self::distance_rows(&others) {
            def = def.with_control(row);
        }
        // An empty diagonal row shows how it is written.
        let (ca, cc) = (self.survey.corner(r, 0), self.survey.corner(r, 2.min(n - 1)));
        for (k, o) in others.iter().enumerate() {
            if cell(o, 0).is_empty() && cell(o, 1).is_empty() {
                def = def.placeholder(format!("o{k}a"), ca.clone()).placeholder(format!("o{k}b"), cc.clone());
            }
        }
        def = def.with_control(info(
            tr!(
                "VINCOLI (facoltativi) — uno spigolo e il suo angolo (A, 90), oppure un lato e orizzontale / verticale (A-B, orizzontale).",
                "CONSTRAINTS (optional) — a corner and its angle (A, 90), or a side and horizontal / vertical (A-B, horizontal).",
                "RESTRICCIONES (opcionales) — una esquina y su ángulo (A, 90), o un lado y horizontal / vertical (A-B, horizontal).",
                "CONTRAINTES (facultatives) — un angle et sa valeur (A, 90), ou un côté et horizontal / vertical (A-B, horizontal).",
                "KISITLAR (isteğe bağlı) — bir köşe ve açısı (A, 90) veya bir kenar ve yatay / dikey (A-B, yatay).",
                "RESTRIÇÕES (opcionais) — um canto e o seu ângulo (A, 90), ou um lado e horizontal / vertical (A-B, horizontal).",
                "WARUNKI (opcjonalne) — narożnik i jego kąt (A, 90) albo bok i poziomy / pionowy (A-B, poziomy).",
            )
            .to_string(),
        ));
        let mut cells = Vec::new();
        for (k, c) in cons.iter().enumerate() {
            cells.push(tf(format!("c{k}a"), tr!("Spigolo o lato", "Corner or side", "Esquina o lado", "Angle ou côté", "Köşe veya kenar", "Canto ou lado", "Narożnik lub bok").into(), cell(c, 0)));
            cells.push(tf(format!("c{k}b"), tr!("Vincolo", "Constraint", "Restricción", "Contrainte", "Kısıt", "Restrição", "Warunek").into(), cell(c, 1)));
            def = def
                .placeholder(format!("c{k}a"), format!("{ca}  /  {ca}-{}", self.survey.corner(r, 1.min(n - 1))))
                .placeholder(format!("c{k}b"), format!("90  /  {}", tr!("orizzontale", "horizontal", "horizontal", "horizontal", "yatay", "horizontal", "poziomy")));
        }
        for row in grid(cells, 6) {
            def = def.with_control(row);
        }
        // The room's height, for its volume in the table of areas.
        let height = self.saved.heights.get(r).cloned().unwrap_or_default();
        for row in grid(
            vec![tf(
                "ht".into(),
                tr!(
                    "Altezza del vano (facoltativa, per il volume)",
                    "Room height (optional, for the volume)",
                    "Altura de la estancia (opcional, para el volumen)",
                    "Hauteur de la pièce (facultative, pour le volume)",
                    "Oda yüksekliği (isteğe bağlı, hacim için)",
                    "Altura do compartimento (opcional, para o volume)",
                    "Wysokość pomieszczenia (opcjonalna, do kubatury)",
                )
                .into(),
                height,
            )],
            2,
        ) {
            def = def.with_control(row);
        }
        def.placeholder("ht", tr!("vuota: niente volume", "empty: no volume", "vacía: sin volumen", "vide : pas de volume", "boş: hacim yok", "vazia: sem volume", "puste: bez kubatury"))
            .submit_label("OK ▸")
            .cancel_label(tr!("◂ Indietro", "◂ Back", "◂ Atrás", "◂ Retour", "◂ Geri", "◂ Voltar", "◂ Wstecz"))
            .width(700.0)
    }

    fn links_page(&self) -> DialogDef {
        let mut def = DialogDef::new(tr!("Altre misure tra vani", "Other measures between rooms", "Otras medidas entre estancias", "Autres mesures entre pièces", "Odalar arası diğer ölçüler", "Outras medidas entre compartimentos", "Inne pomiary między pomieszczeniami")).with_control(info(
            tr!(
                "Servono solo dove non c'è una porta, o come controllo. Da e A: due spigoli di vani diversi (1B, 2D) per \
                 una distanza presa attraverso un'apertura, oppure un lato e uno spigolo (1B-1C, 2A) per lo spessore di un muro.",
                "Needed only where there is no door, or as a check. From and To: two corners of different rooms (1B, 2D) \
                 for a distance taken through an opening, or a side and a corner (1B-1C, 2A) for a wall thickness.",
                "Solo hacen falta donde no hay puerta, o como control. Desde y Hasta: dos esquinas de estancias distintas (1B, 2D) para una distancia tomada a través de una abertura, o un lado y una esquina (1B-1C, 2A) para un espesor de muro.",
                "Nécessaires seulement là où il n'y a pas de porte, ou comme contrôle. De et À : deux angles de pièces différentes (1B, 2D) pour une distance prise à travers une ouverture, ou un côté et un angle (1B-1C, 2A) pour une épaisseur de mur.",
                "Yalnızca kapı olmayan yerlerde veya kontrol olarak gerekir. Başlangıç ve Bitiş: bir açıklıktan geçen uzaklık için farklı odaların iki köşesi (1B, 2D) veya duvar kalınlığı için bir kenar ve bir köşe (1B-1C, 2A).",
                "Só são precisas onde não há porta, ou como controlo. De e Até: dois cantos de compartimentos diferentes (1B, 2D) para uma distância tomada através de uma abertura, ou um lado e um canto (1B-1C, 2A) para uma espessura de parede.",
                "Potrzebne tylko tam, gdzie nie ma drzwi, lub jako kontrola. Od i Do: dwa narożniki różnych pomieszczeń (1B, 2D) dla odległości mierzonej przez otwór albo bok i narożnik (1B-1C, 2A) dla grubości ściany.",
            )
            .to_string(),
        ));
        for row in Self::distance_rows(&self.links_view()) {
            def = def.with_control(row);
        }
        def.submit_label("OK ▸").cancel_label(tr!("◂ Indietro", "◂ Back", "◂ Atrás", "◂ Retour", "◂ Geri", "◂ Voltar", "◂ Wstecz")).width(700.0)
    }

    fn openings_page(&self) -> DialogDef {
        let mut def = DialogDef::new(tr!("Porte e finestre inserite", "Doors and windows", "Puertas y ventanas", "Portes et fenêtres", "Kapılar ve pencereler", "Portas e janelas", "Drzwi i okna")).with_control(info(
            tr!(
                "Correggi i valori, oppure svuota una riga per eliminare la porta o la finestra. Una porta tra due vani \
                 occupa due righe con lo stesso nome, una per vano. La distanza si misura dal primo spigolo scritto nel lato.",
                "Fix the values, or empty a row to delete the door or window. A door between two rooms takes two rows \
                 with the same name, one per room. The distance is taken from the first corner written in the side.",
                "Corrija los valores, o vacíe una fila para borrar la puerta o ventana. Una puerta entre dos estancias ocupa dos filas con el mismo nombre, una por estancia. La distancia se toma desde la primera esquina escrita en el lado.",
                "Corrigez les valeurs, ou videz une ligne pour supprimer la porte ou la fenêtre. Une porte entre deux pièces occupe deux lignes portant le même nom, une par pièce. La distance se prend depuis le premier angle écrit dans le côté.",
                "Değerleri düzeltin veya kapıyı ya da pencereyi silmek için bir satırı boşaltın. İki oda arasındaki kapı aynı adı taşıyan iki satır kaplar, her oda için bir tane. Uzaklık, kenarda yazılan ilk köşeden alınır.",
                "Corrija os valores, ou esvazie uma linha para apagar a porta ou janela. Uma porta entre dois compartimentos ocupa duas linhas com o mesmo nome, uma por compartimento. A distância toma-se a partir do primeiro canto escrito no lado.",
                "Popraw wartości albo opróżnij wiersz, aby usunąć drzwi lub okno. Drzwi między dwoma pomieszczeniami zajmują dwa wiersze o tej samej nazwie, po jednym na pomieszczenie. Odległość mierzy się od pierwszego narożnika wpisanego w boku.",
            )
            .to_string(),
        ));
        let labels = [
            tr!("Nome", "Name", "Nombre", "Nom", "Ad", "Nome", "Nazwa"),
            tr!("Lato", "Side", "Lado", "Côté", "Kenar", "Lado", "Bok"),
            tr!("Tipo", "Kind", "Tipo", "Type", "Tür", "Tipo", "Typ"),
            tr!("Distanza", "Distance", "Distancia", "Distance", "Uzaklık", "Distância", "Odległość"),
            tr!("Larghezza", "Width", "Anchura", "Largeur", "Genişlik", "Largura", "Szerokość"),
            tr!("Spessore muro", "Wall", "Muro", "Mur", "Duvar", "Parede", "Ściana"),
        ];
        let mut cells = Vec::new();
        for (k, r) in self.openings_view().iter().enumerate() {
            for (c, l) in labels.iter().enumerate() {
                cells.push(tf(format!("p{k}_{c}"), l.to_string(), cell(r, c)));
            }
        }
        for row in grid(cells, 6) {
            def = def.with_control(row);
        }
        def.submit_label("OK ▸").cancel_label(tr!("◂ Indietro", "◂ Back", "◂ Atrás", "◂ Retour", "◂ Geri", "◂ Voltar", "◂ Wstecz")).width(700.0)
    }

    fn options_page(&self) -> DialogDef {
        let saved = &self.saved;
        let look = &saved.look;
        let color = |t: &str, d: u8| t.parse::<CadColor>().unwrap_or(CadColor::Index(d));
        let mut def = DialogDef::new(tr!("Opzioni del rilievo", "Survey options", "Opciones del levantamiento", "Options du relevé", "Ölçüm seçenekleri", "Opções do levantamento", "Opcje pomiaru"))
            .with_control(DialogControl::row(vec![
                number("h", tr!("Altezza testi", "Text height", "Altura de texto", "Hauteur de texte", "Yazı yüksekliği", "Altura do texto", "Wysokość tekstu"), saved.h),
                number("tol", tr!("Tolleranza scarti", "Residual tolerance", "Tolerancia de residuos", "Tolérance des résidus", "Artık toleransı", "Tolerância dos resíduos", "Tolerancja odchyłek"), saved.tol),
                DialogControl::Choice {
                    id: "unit".into(),
                    label: tr!("Unità del disegno", "Drawing unit", "Unidad del dibujo", "Unité du dessin", "Çizim birimi", "Unidade do desenho", "Jednostka rysunku").into(),
                    options: vec![tr!("metri", "metres", "metros", "mètres", "metre", "metros", "metry").into(), tr!("centimetri", "centimetres", "centímetros", "centimètres", "santimetre", "centímetros", "centymetry").into(), tr!("millimetri", "millimetres", "milímetros", "millimètres", "milimetre", "milímetros", "milimetry").into()],
                    default_index: saved.unit.min(2),
                },
            ]))
            .with_control(checkbox(
                "fill",
                tr!(
                    "Se mancano misure (mobili, ostacoli), completa la forma con gli angoli del disegno",
                    "If measures are missing (furniture, obstacles), finish the shape with the drawing's angles",
                    "Si faltan medidas (muebles, obstáculos), completar la forma con los ángulos del dibujo",
                    "S'il manque des mesures (meubles, obstacles), compléter la forme avec les angles du dessin",
                    "Ölçü eksikse (mobilya, engeller), şekli çizimin açılarıyla tamamla",
                    "Se faltarem medidas (móveis, obstáculos), completar a forma com os ângulos do desenho",
                    "Jeśli brakuje pomiarów (meble, przeszkody), uzupełnij kształt kątami z rysunku",
                ),
                saved.fill,
            ))
            .with_control(DialogControl::row(vec![
                checkbox("dims", tr!("Quote", "Dimensions", "Cotas", "Cotes", "Ölçülendirmeler", "Cotas", "Wymiary"), saved.dims),
                checkbox("table", tr!("Tabella scarti", "Residuals table", "Tabla de residuos", "Tableau des résidus", "Artık tablosu", "Tabela de resíduos", "Tabela odchyłek"), saved.table),
                checkbox("areas", tr!("Tabella superfici", "Areas table", "Tabla de superficies", "Tableau des surfaces", "Alan tablosu", "Tabela de áreas", "Tabela powierzchni"), saved.areas),
                checkbox("csv", tr!("Salva libretto (CSV)", "Save book (CSV)", "Guardar libro (CSV)", "Enregistrer le carnet (CSV)", "Defteri kaydet (CSV)", "Guardar caderno (CSV)", "Zapisz dziennik (CSV)"), saved.csv),
            ]))
            .with_control(csv_picker(&saved.csv_path))
            .with_control(DialogControl::row(vec![
                DialogControl::HostPicker {
                    id: "text_style".into(),
                    label: tr!("Stile dei testi", "Text style", "Estilo de texto", "Style de texte", "Yazı stili", "Estilo de texto", "Styl tekstu").into(),
                    table: HostTable::TextStyle,
                    default: look.text_style.clone(),
                },
                DialogControl::CadColorPicker {
                    id: "room_color".into(),
                    label: tr!("Colore dei vani calcolati", "Colour of the computed rooms", "Color de las estancias calculadas", "Couleur des pièces calculées", "Hesaplanan odaların rengi", "Cor dos compartimentos calculados", "Kolor obliczonych pomieszczeń").into(),
                    default: color(&look.room_color, 3),
                },
                DialogControl::CadColorPicker {
                    id: "notes_color".into(),
                    label: tr!("Colore di quote e tabelle", "Colour of dimensions and tables", "Color de cotas y tablas", "Couleur des cotes et tableaux", "Ölçülendirme ve tabloların rengi", "Cor das cotas e tabelas", "Kolor wymiarów i tabel").into(),
                    default: color(&look.notes_color, 2),
                },
            ]))
            .with_control(DialogControl::Choice {
                id: "mouse_mode".into(),
                label: tr!("Misure col mouse: scrivi il valore", "Measures with the mouse: type the value", "Medidas con el ratón: escribir el valor", "Mesures à la souris : saisir la valeur", "Fareyle ölçüler: değeri yaz", "Medidas com o rato: escrever o valor", "Pomiary myszą: wpisz wartość").into(),
                options: vec![
                    tr!("in una finestrella", "in a small window", "en una ventanita", "dans une petite fenêtre", "küçük bir pencerede", "numa pequena janela", "w małym oknie").into(),
                    tr!("nella riga di comando", "on the command line", "en la línea de comandos", "dans la ligne de commande", "komut satırında", "na linha de comandos", "w wierszu poleceń").into(),
                ],
                default_index: usize::from(look.mouse_cmdline),
            })
            .tooltip("h", tr!("Altezza di numeri, quote e tabelle scritti dal plugin, in unità del disegno.", "Height of the numbers, dimensions and tables the plugin writes, in drawing units.", "Altura de los números, cotas y tablas que escribe el plugin, en unidades del dibujo.", "Hauteur des numéros, cotes et tableaux écrits par le plugin, en unités du dessin.", "Eklentinin yazdığı numara, ölçülendirme ve tabloların yüksekliği, çizim biriminde.", "Altura dos números, cotas e tabelas que o plugin escreve, em unidades do desenho.", "Wysokość numerów, wymiarów i tabel pisanych przez wtyczkę, w jednostkach rysunku."))
            .tooltip("tol", tr!("Uno scarto più grande di così è segnato in rosso: quella misura è probabilmente sbagliata.", "A residual larger than this is shown in red: that measure is probably wrong.", "Un residuo mayor que este se marca en rojo: esa medida probablemente está mal.", "Un résidu plus grand que celui-ci est marqué en rouge : cette mesure est probablement fausse.", "Bundan büyük bir artık kırmızıyla gösterilir: o ölçü büyük olasılıkla yanlıştır.", "Um resíduo maior do que este aparece a vermelho: essa medida está provavelmente errada.", "Odchyłka większa od tej jest zaznaczona na czerwono: ten pomiar jest prawdopodobnie błędny."))
            .tooltip("unit", tr!("Quanto vale un'unità del disegno: serve per le superfici in m² e i volumi in m³.", "What one drawing unit is: it gives the areas in m² and the volumes in m³.", "Cuánto vale una unidad del dibujo: sirve para las superficies en m² y los volúmenes en m³.", "Ce que vaut une unité du dessin : elle donne les surfaces en m² et les volumes en m³.", "Bir çizim biriminin değeri: alanları m², hacimleri m³ olarak verir.", "Quanto vale uma unidade do desenho: serve para as áreas em m² e os volumes em m³.", "Ile wynosi jednostka rysunku: służy do powierzchni w m² i kubatur w m³."))
            .tooltip("csv", tr!("Dopo il calcolo salva ogni misura con il suo scarto in un file CSV, che si apre con Excel.", "After the calculation, saves every measure with its residual in a CSV file, which opens in Excel.", "Tras el cálculo, guarda cada medida con su residuo en un archivo CSV, que se abre con Excel.", "Après le calcul, enregistre chaque mesure avec son résidu dans un fichier CSV, qui s'ouvre avec Excel.", "Hesaptan sonra her ölçüyü artığıyla birlikte Excel ile açılan bir CSV dosyasına kaydeder.", "Depois do cálculo, guarda cada medida com o seu resíduo num ficheiro CSV, que abre no Excel.", "Po obliczeniu zapisuje każdy pomiar z jego odchyłką w pliku CSV, który otwiera się w Excelu."))
            .tooltip("text_style", tr!("Stile dei numeri dei vani, delle quote scritte e delle misure. Vuoto: quello corrente del disegno.", "Style of the room numbers, written dimensions and measures. Empty: the drawing's current one.", "Estilo de los números de estancia, cotas escritas y medidas. Vacío: el actual del dibujo.", "Style des numéros de pièce, cotes écrites et mesures. Vide : celui du dessin.", "Oda numaraları, yazılı ölçüler ve ölçümlerin stili. Boş: çizimin geçerli stili.", "Estilo dos números dos compartimentos, cotas escritas e medidas. Vazio: o atual do desenho.", "Styl numerów pomieszczeń, opisów wymiarów i pomiarów. Puste: bieżący styl rysunku."))
            .tooltip("room_color", tr!("Colore del layer RILIEVO_CORRETTO, dato di nuovo a ogni Calcola.", "Colour of layer RILIEVO_CORRETTO, given again at every Compute.", "Color de la capa RILIEVO_CORRETTO, aplicado de nuevo en cada Calcular.", "Couleur du calque RILIEVO_CORRETTO, appliquée de nouveau à chaque Calculer.", "RILIEVO_CORRETTO katmanının rengi, her Hesapla'da yeniden verilir.", "Cor da camada RILIEVO_CORRETTO, aplicada de novo em cada Calcular.", "Kolor warstwy RILIEVO_CORRETTO, nadawany ponownie przy każdym Oblicz."))
            .tooltip("notes_color", tr!("Colore del layer RILIEVO_QUOTE, dato di nuovo a ogni Calcola.", "Colour of layer RILIEVO_QUOTE, given again at every Compute.", "Color de la capa RILIEVO_QUOTE, aplicado de nuevo en cada Calcular.", "Couleur du calque RILIEVO_QUOTE, appliquée de nouveau à chaque Calculer.", "RILIEVO_QUOTE katmanının rengi, her Hesapla'da yeniden verilir.", "Cor da camada RILIEVO_QUOTE, aplicada de novo em cada Calcular.", "Kolor warstwy RILIEVO_QUOTE, nadawany ponownie przy każdym Oblicz."))
            .tooltip("mouse_mode", mouse_mode_tip())
            .submit_label("OK ▸")
            .cancel_label(tr!("◂ Indietro", "◂ Back", "◂ Atrás", "◂ Retour", "◂ Geri", "◂ Voltar", "◂ Wstecz"))
            .width(660.0);
        if !saved.csv {
            def = def.disabled("csv_path");
        }
        def
    }

    /// The outer-wall rows shown: the ones kept, then three spare ones.
    fn outer_view(&self) -> Vec<Vec<String>> {
        let mut rows: Vec<Vec<String>> = self.saved.outer_walls.iter().filter(|r| filled(r, &[0, 1])).cloned().collect();
        let total = (rows.len() + 3).div_ceil(3) * 3;
        rows.resize(total, vec![String::new(); 2]);
        rows
    }

    fn outer_page(&self) -> DialogDef {
        let mut def = DialogDef::new(tr!("Muri esterni", "Outer walls", "Muros exteriores", "Murs extérieurs", "Dış duvarlar", "Paredes exteriores", "Ściany zewnętrzne")).with_control(info(
            tr!(
                "Il poligono esterno, rilevato con la stazione totale, resta fermo. I lati dei vani scritti qui sotto restano \
                 alla distanza dello spessore del muro dal lato del poligono esterno più vicino e parallelo: così i vani si \
                 posizionano da soli dentro l'edificio. Il plugin ha proposto i lati vicini al poligono esterno: controllali, \
                 svuota quelli sbagliati, aggiungi quelli mancanti. Uno spessore vuoto vale lo spessore dei muri esterni.",
                "The outer outline, surveyed with a total station, stays still. The room sides written below stay at the \
                 wall's thickness from the nearest parallel side of the outline: this way the rooms place themselves inside \
                 the building. The plugin proposed the sides near the outline: check them, empty the wrong ones, add the \
                 missing ones. An empty thickness means the thickness of the outer walls.",
                "El polígono exterior, levantado con la estación total, queda fijo. Los lados de estancias escritos abajo se mantienen a la distancia del espesor del muro del lado del polígono exterior más cercano y paralelo: así las estancias se colocan solas dentro del edificio. El plugin ha propuesto los lados cercanos al polígono exterior: compruébelos, vacíe los equivocados, añada los que falten. Un espesor vacío vale el espesor de los muros exteriores.",
                "Le polygone extérieur, relevé à la station totale, reste fixe. Les côtés de pièces écrits ci-dessous restent à l'épaisseur du mur du côté du polygone extérieur le plus proche et parallèle : ainsi les pièces se placent d'elles-mêmes dans le bâtiment. Le plugin a proposé les côtés proches du polygone extérieur : vérifiez-les, videz ceux qui sont faux, ajoutez ceux qui manquent. Une épaisseur vide vaut l'épaisseur des murs extérieurs.",
                "Total station ile ölçülen dış poligon sabit kalır. Aşağıda yazılı oda kenarları, dış poligonun en yakın ve paralel kenarından duvar kalınlığı kadar uzakta kalır: böylece odalar binanın içine kendiliğinden yerleşir. Eklenti dış poligona yakın kenarları önerdi: kontrol edin, yanlış olanları boşaltın, eksik olanları ekleyin. Boş bir kalınlık, dış duvarların kalınlığı demektir.",
                "O polígono exterior, levantado com a estação total, fica fixo. Os lados de compartimentos escritos abaixo ficam à distância da espessura da parede do lado do polígono exterior mais próximo e paralelo: assim os compartimentos colocam-se sozinhos dentro do edifício. O plugin propôs os lados próximos do polígono exterior: verifique-os, esvazie os errados, acrescente os que faltam. Uma espessura vazia vale a espessura das paredes exteriores.",
                "Obrys zewnętrzny zmierzony tachimetrem pozostaje nieruchomy. Wpisane niżej boki pomieszczeń pozostają w odległości grubości ściany od najbliższego równoległego boku obrysu: dzięki temu pomieszczenia same ustawiają się wewnątrz budynku. Wtyczka zaproponowała boki bliskie obrysu: sprawdź je, opróżnij błędne, dodaj brakujące. Pusta grubość oznacza grubość ścian zewnętrznych.",
            )
            .to_string(),
        ));
        def = def.with_control(tf(
            "outer_t".into(),
            tr!("Spessore dei muri esterni", "Thickness of the outer walls", "Espesor de los muros exteriores", "Épaisseur des murs extérieurs", "Dış duvarların kalınlığı", "Espessura das paredes exteriores", "Grubość ścian zewnętrznych").into(),
            self.saved.outer_t.clone(),
        ));
        let mut cells = Vec::new();
        for (k, r) in self.outer_view().iter().enumerate() {
            cells.push(tf(format!("o{k}_0"), tr!("Lato del vano", "Room side", "Lado de la estancia", "Côté de la pièce", "Oda kenarı", "Lado do compartimento", "Bok pomieszczenia").into(), cell(r, 0)));
            cells.push(tf(format!("o{k}_1"), tr!("Spessore", "Thickness", "Espesor", "Épaisseur", "Kalınlık", "Espessura", "Grubość").into(), cell(r, 1)));
            def = def.placeholder(format!("o{k}_1"), tr!("vuoto: muri esterni", "empty: outer walls", "vacío: muros exteriores", "vide : murs extérieurs", "boş: dış duvarlar", "vazio: paredes exteriores", "puste: ściany zewnętrzne"));
        }
        for row in grid(cells, 6) {
            def = def.with_control(row);
        }
        def.with_control(checkbox(
            "redo",
            tr!(
                "Proponi di nuovo i lati vicini al poligono esterno",
                "Propose the sides near the outer outline again",
                "Proponer de nuevo los lados cercanos al polígono exterior",
                "Proposer de nouveau les côtés proches du polygone extérieur",
                "Dış poligona yakın kenarları yeniden öner",
                "Propor de novo os lados próximos do polígono exterior",
                "Zaproponuj ponownie boki bliskie obrysu zewnętrznego",
            ),
            false,
        ))
        .with_control(checkbox(
            "drop",
            tr!(
                "Non usare più il poligono esterno (per sceglierne un altro)",
                "Stop using the outer outline (to choose another one)",
                "Dejar de usar el polígono exterior (para elegir otro)",
                "Ne plus utiliser le polygone extérieur (pour en choisir un autre)",
                "Dış poligonu artık kullanma (başka birini seçmek için)",
                "Deixar de usar o polígono exterior (para escolher outro)",
                "Nie używaj już obrysu zewnętrznego (aby wybrać inny)",
            ),
            false,
        ))
        .submit_label("OK ▸")
        .cancel_label(tr!("◂ Indietro", "◂ Back", "◂ Atrás", "◂ Retour", "◂ Geri", "◂ Voltar", "◂ Wstecz"))
        .width(700.0)
    }

    fn read_outer(&mut self, m: &HashMap<String, DialogValue>) {
        if get_bool(m, "drop", false) {
            self.saved.outer.clear();
            self.saved.outer_walls.clear();
            self.survey = Survey::new(self.survey.rooms.clone());
            return;
        }
        if m.contains_key("outer_t") {
            self.saved.outer_t = get_text(m, "outer_t");
        }
        if get_bool(m, "redo", false) {
            let t = commands::parse_num(&self.saved.outer_t).filter(|v| *v > 0.0).unwrap_or(0.30 / survey::unit_factor(self.saved.unit));
            let o = self.survey.outline();
            let longest = (0..o.len()).map(|i| solve::dist(o[i], o[(i + 1) % o.len()])).fold(0.0f64, f64::max);
            self.saved.outer_walls = self.survey.suggest_outer_walls((4.0 * t).max(longest * 0.05));
            return;
        }
        let mut rows = Vec::new();
        for (k, old) in self.outer_view().iter().enumerate() {
            let row: Vec<String> = (0..2).map(|c| if m.contains_key(&format!("o{k}_{c}")) { get_text(m, &format!("o{k}_{c}")) } else { cell(old, c) }).collect();
            if !row[0].is_empty() {
                // In a single room a bare "A-B" is enough; with several, "1A-1B".
                rows.push(row);
            }
        }
        self.saved.outer_walls = rows;
    }

    fn clean_page(&self) -> DialogDef {
        DialogDef::new(tr!("Chiudi senza calcolare", "Close without calculating", "Cerrar sin calcular", "Fermer sans calculer", "Hesaplamadan kapat", "Fechar sem calcular", "Zamknij bez obliczania"))
            .with_control(info(
                tr!(
                    "Vuoi cancellare dal disegno le lettere degli spigoli, i nomi dei vani e le linee di richiamo? Le misure \
                     scritte restano comunque in memoria fino alla chiusura di Open CAD Studio.",
                    "Delete the corner letters, the room names and the leader lines from the drawing? The measures typed are \
                     kept anyway until Open CAD Studio is closed.",
                    "¿Borrar del dibujo las letras de las esquinas, los nombres de las estancias y las líneas de referencia? Las medidas escritas se conservan de todos modos hasta cerrar Open CAD Studio.",
                    "Effacer du dessin les lettres des angles, les noms des pièces et les lignes de rappel ? Les mesures saisies sont gardées de toute façon jusqu'à la fermeture d'Open CAD Studio.",
                    "Köşe harfleri, oda adları ve kılavuz çizgileri çizimden silinsin mi? Yazılan ölçüler Open CAD Studio kapanana kadar yine de saklanır.",
                    "Apagar do desenho as letras dos cantos, os nomes dos compartimentos e as linhas de chamada? As medidas escritas ficam guardadas de qualquer modo até fechar o Open CAD Studio.",
                    "Usunąć z rysunku litery narożników, nazwy pomieszczeń i linie odniesienia? Wpisane pomiary i tak zostają zapamiętane do zamknięcia Open CAD Studio.",
                )
                .to_string(),
            ))
            .submit_label(tr!("Sì, cancellale", "Yes, delete them", "Sí, borrarlas", "Oui, les effacer", "Evet, sil", "Sim, apagar", "Tak, usuń"))
            .cancel_label(tr!("No, lasciale", "No, keep them", "No, dejarlas", "Non, les garder", "Hayır, kalsın", "Não, deixar", "Nie, zostaw"))
            .width(520.0)
    }

    /// The rows of solid walls shown: the ones kept, then two spare ones.
    fn inner_view(&self) -> Vec<Vec<String>> {
        let mut rows: Vec<Vec<String>> = self.saved.inner_walls.iter().filter(|r| filled(r, &[0, 1, 2])).cloned().collect();
        let total = (rows.len() + 2).div_ceil(2) * 2;
        rows.resize(total, vec![String::new(); 3]);
        rows
    }

    fn inner_page(&self) -> DialogDef {
        let mut def = DialogDef::new(tr!("Muri pieni tra vani", "Solid walls between rooms", "Muros macizos entre estancias", "Murs pleins entre pièces", "Odalar arası dolu duvarlar", "Paredes cheias entre compartimentos", "Pełne ściany między pomieszczeniami")).with_control(info(
            tr!(
                "Dove tra due vani c'è un retino, il muro è pieno: non si può attraversare per misurare, ma il suo \
                 spessore si misura nelle porte. Ogni riga tiene i due lati dei vani paralleli, alla distanza dello spessore: \
                 bastano due righe su muri non paralleli per collegare due vani. Uno spessore vuoto prende quello della porta \
                 comune sullo stesso muro, se c'è. Svuota le righe sbagliate, aggiungi quelle mancanti.",
                "Where there is a hatch between two rooms, the wall is solid: it cannot be crossed to measure, but its \
                 thickness is measured at the doors. Each row keeps the two room sides parallel, at the thickness apart: two \
                 rows on walls that are not parallel are enough to link two rooms. An empty thickness takes the one of the \
                 shared door in the same wall, if any. Empty the wrong rows, add the missing ones.",
                "Donde entre dos estancias hay un sombreado, el muro es macizo: no se puede atravesar para medir, pero su espesor se mide en las puertas. Cada fila mantiene los dos lados de las estancias paralelos, a la distancia del espesor: bastan dos filas en muros no paralelos para enlazar dos estancias. Un espesor vacío toma el de la puerta común en el mismo muro, si la hay. Vacíe las filas equivocadas, añada las que falten.",
                "Là où il y a une hachure entre deux pièces, le mur est plein : on ne peut pas le traverser pour mesurer, mais son épaisseur se mesure dans les portes. Chaque ligne garde les deux côtés des pièces parallèles, à l'épaisseur du mur : deux lignes sur des murs non parallèles suffisent pour lier deux pièces. Une épaisseur vide prend celle de la porte commune dans le même mur, s'il y en a une. Videz les lignes fausses, ajoutez celles qui manquent.",
                "İki oda arasında tarama varsa duvar doludur: ölçmek için içinden geçilemez, ama kalınlığı kapılarda ölçülür. Her satır iki oda kenarını kalınlık kadar arayla paralel tutar: paralel olmayan duvarlardaki iki satır iki odayı bağlamaya yeter. Boş bir kalınlık, aynı duvardaki ortak kapınınkini alır (varsa). Yanlış satırları boşaltın, eksik olanları ekleyin.",
                "Onde entre dois compartimentos há uma trama, a parede é cheia: não se pode atravessar para medir, mas a sua espessura mede-se nas portas. Cada linha mantém os dois lados dos compartimentos paralelos, à distância da espessura: bastam duas linhas em paredes não paralelas para ligar dois compartimentos. Uma espessura vazia toma a da porta comum na mesma parede, se houver. Esvazie as linhas erradas, acrescente as que faltam.",
                "Tam, gdzie między dwoma pomieszczeniami jest kreskowanie, ściana jest pełna: nie da się przez nią mierzyć, ale jej grubość mierzy się w drzwiach. Każdy wiersz utrzymuje dwa boki pomieszczeń równolegle, w odległości grubości: wystarczą dwa wiersze na nierównoległych ścianach, aby powiązać dwa pomieszczenia. Pusta grubość przyjmuje grubość wspólnych drzwi w tej samej ścianie, jeśli są. Opróżnij błędne wiersze, dodaj brakujące.",
            )
            .to_string(),
        ));
        let mut cells = Vec::new();
        for (k, r) in self.inner_view().iter().enumerate() {
            cells.push(tf(format!("w{k}_0"), tr!("Lato del vano", "Room side", "Lado de la estancia", "Côté de la pièce", "Oda kenarı", "Lado do compartimento", "Bok pomieszczenia").into(), cell(r, 0)));
            cells.push(tf(format!("w{k}_1"), tr!("Lato di fronte", "Facing side", "Lado de enfrente", "Côté en face", "Karşı kenar", "Lado em frente", "Bok naprzeciw").into(), cell(r, 1)));
            cells.push(tf(format!("w{k}_2"), tr!("Spessore", "Thickness", "Espesor", "Épaisseur", "Kalınlık", "Espessura", "Grubość").into(), cell(r, 2)));
        }
        for row in grid(cells, 6) {
            def = def.with_control(row);
        }
        def.with_control(checkbox(
            "redo",
            tr!(
                "Riconosci di nuovo i muri dal retino (gli spessori scritti restano)",
                "Find the walls from the hatch again (typed thicknesses are kept)",
                "Reconocer de nuevo los muros del sombreado (los espesores escritos se conservan)",
                "Reconnaître de nouveau les murs d'après la hachure (les épaisseurs saisies restent)",
                "Duvarları taramadan yeniden bul (yazılan kalınlıklar korunur)",
                "Reconhecer de novo as paredes pela trama (as espessuras escritas mantêm-se)",
                "Rozpoznaj ponownie ściany z kreskowania (wpisane grubości zostają)",
            ),
            false,
        ))
        .submit_label("OK ▸")
        .cancel_label(tr!("◂ Indietro", "◂ Back", "◂ Atrás", "◂ Retour", "◂ Geri", "◂ Voltar", "◂ Wstecz"))
        .width(700.0)
    }

    fn read_inner(&mut self, m: &HashMap<String, DialogValue>) {
        let mut rows = Vec::new();
        for (k, old) in self.inner_view().iter().enumerate() {
            let row: Vec<String> = (0..3).map(|c| if m.contains_key(&format!("w{k}_{c}")) { get_text(m, &format!("w{k}_{c}")) } else { cell(old, c) }).collect();
            if !row[0].is_empty() || !row[1].is_empty() {
                rows.push(row);
            }
        }
        if get_bool(m, "redo", false) {
            let reach = 1.2 / survey::unit_factor(self.saved.unit);
            let mut found = self.survey.suggest_inner_walls(reach);
            // Keep a thickness already typed for the same pair of sides.
            for f in &mut found {
                if let Some(old) = rows.iter().find(|r| r[0].eq_ignore_ascii_case(&f[0]) && r[1].eq_ignore_ascii_case(&f[1])) {
                    f[2] = old[2].clone();
                }
            }
            rows = found;
        }
        self.saved.inner_walls = rows;
    }

    /// A name not used yet: P1, P2 … (F1 … for windows).
    fn free_name(&self, prefix: &str) -> String {
        (1..)
            .map(|k| format!("{prefix}{k}"))
            .find(|n| !self.saved.openings.iter().any(|r| cell(r, 0).eq_ignore_ascii_case(n)))
            .unwrap_or_default()
    }

    fn door_page(&self, spot: &DoorSpot) -> DialogDef {
        let s = &self.survey;
        let d = |id: &str| get_text(&self.draft, id);
        let (c1, c2) = (s.corner(spot.room, spot.from), s.corner(spot.room, spot.to));
        let mut def = DialogDef::new(match spot.other {
            Some((q, _, _)) if self.multi() => tr!(
                format!("Porta tra il vano {} e il vano {}", spot.room + 1, q + 1),
                format!("Door between room {} and room {}", spot.room + 1, q + 1),
                format!("Puerta entre la estancia {} y la estancia {}", spot.room + 1, q + 1),
                format!("Porte entre la pièce {} et la pièce {}", spot.room + 1, q + 1),
                format!("{}. oda ile {}. oda arasındaki kapı", spot.room + 1, q + 1),
                format!("Porta entre o compartimento {} e o compartimento {}", spot.room + 1, q + 1),
                format!("Drzwi między pomieszczeniem {} a pomieszczeniem {}", spot.room + 1, q + 1),
            ),
            _ => tr!(format!("Porta o finestra sul lato {c1}–{c2}"), format!("Door or window on side {c1}–{c2}"), format!("Puerta o ventana en el lado {c1}–{c2}"), format!("Porte ou fenêtre sur le côté {c1}–{c2}"), format!("{c1}–{c2} kenarında kapı veya pencere"), format!("Porta ou janela no lado {c1}–{c2}"), format!("Drzwi lub okno na boku {c1}–{c2}")),
        });
        if let Some(m) = &self.msg {
            def = def.with_control(info(format!("⚠ {m}.")));
        }
        def = def.with_control(info(match spot.other {
            Some((q, k, l)) => tr!(
                format!(
                    "Muro tra il lato {c1}–{c2} (vano {}) e il lato {}–{} (vano {}). Con lo spessore del muro e le due distanze \
                     dagli spigoli, questa porta collega i due vani.",
                    spot.room + 1,
                    s.corner(q, k),
                    s.corner(q, l),
                    q + 1
                ),
                format!(
                    "Wall between side {c1}–{c2} (room {}) and side {}–{} (room {}). With the wall thickness and the two \
                     distances from the corners, this door links the two rooms.",
                    spot.room + 1,
                    s.corner(q, k),
                    s.corner(q, l),
                    q + 1
                ),
                format!(
                    "Muro entre el lado {c1}–{c2} (estancia {}) y el lado {}–{} (estancia {}). Con el espesor del muro y las dos distancias desde las esquinas, esta puerta enlaza las dos estancias.",
                    spot.room + 1,
                    s.corner(q, k),
                    s.corner(q, l),
                    q + 1
                ),
                format!(
                    "Mur entre le côté {c1}–{c2} (pièce {}) et le côté {}–{} (pièce {}). Avec l'épaisseur du mur et les deux distances depuis les angles, cette porte lie les deux pièces.",
                    spot.room + 1,
                    s.corner(q, k),
                    s.corner(q, l),
                    q + 1
                ),
                format!(
                    "{c1}–{c2} kenarı ({}. oda) ile {}–{} kenarı ({}. oda) arasındaki duvar. Duvar kalınlığı ve köşelerden iki uzaklıkla bu kapı iki odayı bağlar.",
                    spot.room + 1,
                    s.corner(q, k),
                    s.corner(q, l),
                    q + 1
                ),
                format!(
                    "Parede entre o lado {c1}–{c2} (compartimento {}) e o lado {}–{} (compartimento {}). Com a espessura da parede e as duas distâncias a partir dos cantos, esta porta liga os dois compartimentos.",
                    spot.room + 1,
                    s.corner(q, k),
                    s.corner(q, l),
                    q + 1
                ),
                format!(
                    "Ściana między bokiem {c1}–{c2} (pomieszczenie {}) a bokiem {}–{} (pomieszczenie {}). Z grubością ściany i dwiema odległościami od narożników te drzwi wiążą oba pomieszczenia.",
                    spot.room + 1,
                    s.corner(q, k),
                    s.corner(q, l),
                    q + 1
                ),
            ),
            None => tr!(
                format!("Lato {c1}–{c2}: dietro questo muro non c'è un altro vano scelto (finestra o porta verso l'esterno)."),
                format!("Side {c1}–{c2}: no other chosen room behind this wall (a window or an outside door)."),
                format!("Lado {c1}–{c2}: no hay otra estancia elegida detrás de este muro (una ventana o una puerta al exterior)."),
                format!("Côté {c1}–{c2} : aucune autre pièce choisie derrière ce mur (une fenêtre ou une porte vers l'extérieur)."),
                format!("{c1}–{c2} kenarı: bu duvarın arkasında seçilmiş başka oda yok (bir pencere veya dışarıya açılan kapı)."),
                format!("Lado {c1}–{c2}: não há outro compartimento escolhido atrás desta parede (uma janela ou uma porta para o exterior)."),
                format!("Bok {c1}–{c2}: za tą ścianą nie ma innego wybranego pomieszczenia (okno lub drzwi na zewnątrz)."),
            ),
        }));
        let kind_default = if spot.other.is_some() { 0 } else { 1 };
        let name_default = if d("name").is_empty() { self.free_name(if spot.other.is_some() { "P" } else { "F" }) } else { d("name") };
        def = def
            .with_control(DialogControl::row(vec![
                tf("name".into(), tr!("Nome", "Name", "Nombre", "Nom", "Ad", "Nome", "Nazwa").into(), name_default),
                DialogControl::Choice {
                    id: "kind".into(),
                    label: tr!("Tipo", "Kind", "Tipo", "Type", "Tür", "Tipo", "Typ").into(),
                    options: vec![tr!("porta", "door", "puerta", "porte", "kapı", "porta", "drzwi").into(), tr!("finestra", "window", "ventana", "fenêtre", "pencere", "janela", "okno").into(), tr!("apertura senza serramento", "plain opening", "abertura sin carpintería", "ouverture sans menuiserie", "doğramasız açıklık", "abertura sem caixilharia", "otwór bez stolarki").into()],
                    default_index: get_choice(&self.draft, "kind", kind_default),
                },
            ]))
            .with_control(DialogControl::row(vec![
                DialogControl::Choice {
                    id: "from1".into(),
                    label: tr!("Distanza misurata dallo spigolo", "Distance measured from corner", "Distancia medida desde la esquina", "Distance mesurée depuis l'angle", "Köşeden ölçülen uzaklık", "Distância medida a partir do canto", "Odległość mierzona od narożnika").into(),
                    options: vec![c1.clone(), c2.clone()],
                    default_index: get_choice(&self.draft, "from1", 0),
                },
                tf("d1".into(), tr!("Distanza dallo spigolo allo stipite", "Distance from corner to jamb", "Distancia de la esquina a la jamba", "Distance de l'angle au tableau", "Köşeden kasaya uzaklık", "Distância do canto à ombreira", "Odległość od narożnika do ościeża").into(), d("d1")),
                tf("w".into(), tr!("Larghezza", "Width", "Anchura", "Largeur", "Genişlik", "Largura", "Szerokość").into(), d("w")),
            ]))
            .with_control(tf(
                "t".into(),
                tr!("Spessore del muro, misurato nella porta", "Wall thickness, measured in the door", "Espesor del muro, medido en la puerta", "Épaisseur du mur, mesurée dans la porte", "Duvar kalınlığı, kapıda ölçülen", "Espessura da parede, medida na porta", "Grubość ściany, zmierzona w drzwiach").into(),
                d("t"),
            ));
        if let Some((q, k, l)) = spot.other {
            def = def
                .with_control(DialogControl::row(vec![
                    DialogControl::Choice {
                        id: "from2".into(),
                        label: tr!(format!("Nel vano {}: distanza dallo spigolo", q + 1), format!("In room {}: distance from corner", q + 1), format!("En la estancia {}: distancia desde la esquina", q + 1), format!("Dans la pièce {} : distance depuis l'angle", q + 1), format!("{}. odada: köşeden uzaklık", q + 1), format!("No compartimento {}: distância a partir do canto", q + 1), format!("W pomieszczeniu {}: odległość od narożnika", q + 1)),
                        options: vec![s.corner(q, k), s.corner(q, l)],
                        default_index: get_choice(&self.draft, "from2", 0),
                    },
                    tf(
                        "d2".into(),
                        tr!(format!("Distanza allo stipite, misurata nel vano {}", q + 1), format!("Distance to the jamb, measured in room {}", q + 1), format!("Distancia a la jamba, medida en la estancia {}", q + 1), format!("Distance au tableau, mesurée dans la pièce {}", q + 1), format!("Kasaya uzaklık, {}. odada ölçülen", q + 1), format!("Distância à ombreira, medida no compartimento {}", q + 1), format!("Odległość do ościeża, zmierzona w pomieszczeniu {}", q + 1)),
                        d("d2"),
                    ),
                ]))
                .with_control(info(
                    tr!(
                        "Se lasci vuota la seconda distanza, i vani restano legati dal solo spessore del muro e la loro posizione \
                         lungo il muro viene presa dal disegno.",
                        "If the second distance is left empty, the rooms are tied by the wall thickness only and their position \
                         along the wall is taken from the drawing.",
                        "Si la segunda distancia se deja vacía, las estancias quedan unidas solo por el espesor del muro y su posición a lo largo del muro se toma del dibujo.",
                        "Si la seconde distance est laissée vide, les pièces sont liées par la seule épaisseur du mur et leur position le long du mur est prise du dessin.",
                        "İkinci uzaklık boş bırakılırsa odalar yalnızca duvar kalınlığıyla bağlanır ve duvar boyunca konumları çizimden alınır.",
                        "Se a segunda distância ficar vazia, os compartimentos ficam ligados só pela espessura da parede e a sua posição ao longo da parede é tirada do desenho.",
                        "Jeśli druga odległość pozostanie pusta, pomieszczenia są powiązane tylko grubością ściany, a ich położenie wzdłuż ściany jest brane z rysunku.",
                    )
                    .to_string(),
                ));
        }
        def.submit_label(tr!("Aggiungi ▸", "Add ▸", "Añadir ▸", "Ajouter ▸", "Ekle ▸", "Acrescentar ▸", "Dodaj ▸")).cancel_label(tr!("◂ Indietro", "◂ Back", "◂ Atrás", "◂ Retour", "◂ Geri", "◂ Voltar", "◂ Wstecz")).width(700.0)
    }

    fn read_room(&mut self, r: usize, m: &HashMap<String, DialogValue>) {
        let off = self.offset(r);
        for i in 0..self.survey.rooms[r].len() {
            let id = format!("s{i}");
            if let (true, Some(row)) = (m.contains_key(&id), self.saved.sides.get_mut(off + i)) {
                row.resize(3, String::new());
                row[2] = get_text(m, &id);
            }
        }
        let (others, cons) = self.room_view(r);
        let rows = self.read_distances(Some(r), &others, m);
        let (mut per, links) = self.split_others();
        per[r] = rows;
        self.saved.others = per.into_iter().flatten().chain(links).collect();

        let mut mine = Vec::new();
        for (k, old) in cons.iter().enumerate() {
            let (a, b) = if m.contains_key(&format!("c{k}a")) {
                (self.norm(r, &get_text(m, &format!("c{k}a"))), get_text(m, &format!("c{k}b")))
            } else {
                (cell(old, 0), cell(old, 1))
            };
            if !(a.is_empty() && b.is_empty()) {
                mine.push(vec![a, b]);
            }
        }
        let mut per = self.split_cons();
        per[r] = mine;
        self.saved.constraints = per.into_iter().flatten().collect();
        if m.contains_key("ht") {
            let n_rooms = self.survey.rooms.len();
            if self.saved.heights.len() < n_rooms {
                self.saved.heights.resize(n_rooms, String::new());
            }
            self.saved.heights[r] = get_text(m, "ht");
        }
    }

    /// The Da / A / Misurata rows of a page, with the drawn value refreshed.
    fn read_distances(&self, room: Option<usize>, shown: &[Vec<String>], m: &HashMap<String, DialogValue>) -> Vec<Vec<String>> {
        let dec = commands::decimals(self.saved.tol);
        let mut rows = Vec::new();
        for (k, old) in shown.iter().enumerate() {
            let (a, b, v) = if m.contains_key(&format!("o{k}a")) {
                let (a, b) = (get_text(m, &format!("o{k}a")), get_text(m, &format!("o{k}b")));
                match room {
                    Some(r) => (self.norm(r, &a), self.norm(r, &b), get_text(m, &format!("o{k}m"))),
                    None => (a.to_ascii_uppercase(), b.to_ascii_uppercase(), get_text(m, &format!("o{k}m"))),
                }
            } else {
                (cell(old, 0), cell(old, 1), cell(old, 3))
            };
            if a.is_empty() && b.is_empty() && v.is_empty() {
                continue;
            }
            let drawn = self.survey.drawn_other(&a, &b).map(|d| commands::fmt_num(d, dec)).unwrap_or_default();
            rows.push(vec![a, b, drawn, v]);
        }
        rows
    }

    fn read_links(&mut self, m: &HashMap<String, DialogValue>) {
        let rows = self.read_distances(None, &self.links_view(), m);
        let (per, _) = self.split_others();
        self.saved.others = per.into_iter().flatten().chain(rows).collect();
    }

    fn read_openings(&mut self, m: &HashMap<String, DialogValue>) {
        let mut ops = Vec::new();
        for (k, old) in self.openings_view().iter().enumerate() {
            let row: Vec<String> =
                (0..6).map(|c| if m.contains_key(&format!("p{k}_{c}")) { get_text(m, &format!("p{k}_{c}")) } else { cell(old, c) }).collect();
            if row.iter().any(|x| !x.is_empty()) {
                ops.push(row);
            }
        }
        self.saved.openings = ops;
    }

    fn read_options(&mut self, m: &HashMap<String, DialogValue>) {
        let s = &mut self.saved;
        if let Some(v) = get_num(m, "h").filter(|v| *v > 0.0) {
            s.h = v;
        }
        if let Some(v) = get_num(m, "tol").filter(|v| *v >= 0.0) {
            s.tol = v;
        }
        s.unit = get_choice(m, "unit", s.unit);
        s.dims = get_bool(m, "dims", s.dims);
        s.table = get_bool(m, "table", s.table);
        s.areas = get_bool(m, "areas", s.areas);
        s.csv = get_bool(m, "csv", s.csv);
        s.fill = get_bool(m, "fill", s.fill);
        s.replace = get_bool(m, "replace", s.replace);
        if let Some(p) = get_path(m, "csv_path") {
            s.csv_path = p;
        }
        if let Some(DialogValue::Text(t)) = m.get("text_style") {
            s.look.text_style = t.trim().to_string();
        }
        for (id, field) in [("room_color", &mut s.look.room_color), ("notes_color", &mut s.look.notes_color)] {
            if let Some(DialogValue::CadColor(c)) = m.get(id) {
                *field = c.to_string();
            }
        }
        if m.contains_key("mouse_mode") {
            s.look.mouse_cmdline = get_choice(m, "mouse_mode", 0) == 1;
        }
    }

    /// Add the door or window typed on the door page; an error says what
    /// is missing and nothing is added.
    fn read_door(&mut self, spot: &DoorSpot, m: &HashMap<String, DialogValue>) -> Result<(), String> {
        let s = &self.survey;
        let num = |id: &str| commands::parse_num(&get_text(m, id));
        let name = match get_text(m, "name") {
            n if n.is_empty() => self.free_name("P"),
            n => n,
        };
        if self.saved.openings.iter().any(|r| cell(r, 0).eq_ignore_ascii_case(&name)) {
            return Err(tr!(format!("il nome {name} è già usato: scegline un altro"), format!("the name {name} is already used: choose another"), format!("el nombre {name} ya se usa: elija otro"), format!("le nom {name} est déjà utilisé : choisissez-en un autre"), format!("{name} adı zaten kullanılıyor: başka bir ad seçin"), format!("o nome {name} já está a ser usado: escolha outro"), format!("nazwa {name} jest już używana: wybierz inną")));
        }
        let (d1, w, t) = (get_text(m, "d1"), get_text(m, "w"), get_text(m, "t"));
        if !(num("d1").is_some_and(|v| v >= 0.0) && num("w").is_some_and(|v| v > 0.0)) {
            return Err(tr!(
                "scrivi la distanza dallo spigolo allo stipite e la larghezza".to_string(),
                "type the distance from the corner to the jamb and the width".to_string(),
                "escriba la distancia de la esquina a la jamba y la anchura".to_string(),
                "saisissez la distance de l'angle au tableau et la largeur".to_string(),
                "köşeden kasaya uzaklığı ve genişliği girin".to_string(),
                "escreva a distância do canto à ombreira e a largura".to_string(),
                "wpisz odległość od narożnika do ościeża i szerokość".to_string(),
            ));
        }
        if !t.is_empty() && !num("t").is_some_and(|v| v > 0.0) {
            return Err(tr!(format!("lo spessore \"{t}\" non è una misura valida"), format!("the thickness \"{t}\" is not a valid measure"), format!("el espesor \"{t}\" no es una medida válida"), format!("l'épaisseur \"{t}\" n'est pas une mesure valable"), format!("\"{t}\" kalınlığı geçerli bir ölçü değil"), format!("a espessura \"{t}\" não é uma medida válida"), format!("grubość \"{t}\" nie jest prawidłowym pomiarem")));
        }
        let kind = match get_choice(m, "kind", if spot.other.is_some() { 0 } else { 1 }) {
            0 => tr!("porta", "door", "puerta", "porte", "kapı", "porta", "drzwi"),
            1 => tr!("finestra", "window", "ventana", "fenêtre", "pencere", "janela", "okno"),
            _ => tr!("apertura", "opening", "abertura", "ouverture", "açıklık", "abertura", "otwór"),
        };
        let (i, j) = if get_choice(m, "from1", 0) == 0 { (spot.from, spot.to) } else { (spot.to, spot.from) };
        let side1 = format!("{}-{}", s.corner(spot.room, i), s.corner(spot.room, j));
        let mut second = None;
        let mut walls = Vec::new();
        if let Some((q, k, l)) = spot.other {
            let (k, l) = if get_choice(m, "from2", 0) == 0 { (k, l) } else { (l, k) };
            let d2 = get_text(m, "d2");
            if !d2.is_empty() {
                if !num("d2").is_some_and(|v| v >= 0.0) {
                    return Err(tr!(format!("la distanza \"{d2}\" non è una misura valida"), format!("the distance \"{d2}\" is not a valid measure"), format!("la distancia \"{d2}\" no es una medida válida"), format!("la distance \"{d2}\" n'est pas une mesure valable"), format!("\"{d2}\" uzaklığı geçerli bir ölçü değil"), format!("a distância \"{d2}\" não é uma medida válida"), format!("odległość \"{d2}\" nie jest prawidłowym pomiarem")));
                }
                if t.is_empty() {
                    return Err(tr!(
                        "per collegare i due vani scrivi lo spessore del muro, misurato nella porta".to_string(),
                        "to link the two rooms type the wall thickness, measured in the door".to_string(),
                        "para enlazar las dos estancias escriba el espesor del muro, medido en la puerta".to_string(),
                        "pour lier les deux pièces, saisissez l'épaisseur du mur, mesurée dans la porte".to_string(),
                        "iki odayı bağlamak için kapıda ölçülen duvar kalınlığını girin".to_string(),
                        "para ligar os dois compartimentos escreva a espessura da parede, medida na porta".to_string(),
                        "aby powiązać oba pomieszczenia, wpisz grubość ściany zmierzoną w drzwiach".to_string(),
                    ));
                }
                second = Some(vec![name.clone(), format!("{}-{}", s.corner(q, k), s.corner(q, l)), kind.to_string(), d2, w.clone(), String::new()]);
            } else if !t.is_empty() {
                let dec = commands::decimals(self.saved.tol);
                for c in [k, l] {
                    let b = s.corner(q, c);
                    if !self.saved.others.iter().any(|r| cell(r, 0).eq_ignore_ascii_case(&side1) && cell(r, 1).eq_ignore_ascii_case(&b)) {
                        let drawn = s.drawn_other(&side1, &b).map(|d| commands::fmt_num(d, dec)).unwrap_or_default();
                        walls.push(vec![side1.clone(), b, drawn, t.clone()]);
                    }
                }
            }
        }
        self.saved.openings.push(vec![name, side1, kind.to_string(), d1, w, t]);
        self.saved.openings.extend(second);
        self.saved.others.extend(walls);
        Ok(())
    }
}

impl InteractiveCommand for MeasureDialog {
    fn prompt(&self) -> String {
        tr!(
            "RV_VANO: scegli cosa fare nella finestra (apri \"Come si usa\" per l'aiuto)",
            "RV_VANO: choose what to do in the dialog (open \"How it works\" for help)",
            "RV_VANO: elija qué hacer en la ventana (abra \"Cómo funciona\" para la ayuda)",
            "RV_VANO : choisissez quoi faire dans la fenêtre (ouvrez \"Mode d'emploi\" pour l'aide)",
            "RV_VANO: pencerede ne yapılacağını seçin (yardım için \"Nasıl çalışır\" açın)",
            "RV_VANO: escolha o que fazer na janela (abra \"Como funciona\" para a ajuda)",
            "RV_VANO: wybierz w oknie, co zrobić (otwórz \"Jak to działa\", aby zobaczyć pomoc)",
        )
        .into()
    }
    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
    fn on_enter(&mut self) -> CommandStep {
        CommandStep::Cancel
    }
    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        // «Save book (CSV)»: its file field is usable only while it is ticked.
        if let (Some(prefix), Some(DialogValue::Bool(on))) = (event.control_id.strip_suffix("csv"), &event.value) {
            if prefix.is_empty() || prefix.ends_with('.') {
                return DialogActionResponse::UpdateValues(HashMap::from([(format!("{prefix}csv_path"), DialogValue::Enabled(*on))]));
            }
        }
        if self.page == Page::All && event.control_id == "add_door" {
            // Read what is typed, then go and click the wall.
            self.add_door = true;
            return DialogActionResponse::Submit;
        }
        if self.page == Page::All && event.control_id == "mouse" {
            // Read what is typed, then go and click the segments.
            self.mouse = true;
            return DialogActionResponse::Submit;
        }
        DialogActionResponse::None
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        match &self.page {
            Page::All => Some(self.all_page()),
            Page::Hub => Some(self.hub()),
            Page::Room(r) => Some(self.room_page(*r)),
            Page::Links => Some(self.links_page()),
            Page::Openings => Some(self.openings_page()),
            Page::Options => Some(self.options_page()),
            Page::Door(spot) => Some(self.door_page(spot)),
            Page::Outer => Some(self.outer_page()),
            Page::Inner => Some(self.inner_page()),
            Page::AskClean => Some(self.clean_page()),
            Page::Done => None,
        }
    }
    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        let page = self.page.clone();
        match (page, response) {
            (Page::Done, _) => CommandStep::Cancel,
            (Page::All, DialogResponse::Submitted(m)) => {
                self.read_all(&m);
                self.msg = None;
                self.keep();
                self.page = Page::Done;
                if std::mem::take(&mut self.add_door) {
                    return deferred("RV_PORTAPICK", self.key());
                }
                if std::mem::take(&mut self.mouse) {
                    return deferred("RV_MISUREMOUSE", self.key());
                }
                commands::set_pending(self.handles.clone(), self.saved.clone());
                CommandStep::Dispatch("RV_VANOAPPLY".into())
            }
            (Page::All, _) => {
                // Closed without calculating: offer to clear the drawing of
                // the corner letters and room numbers.
                self.keep();
                self.page = Page::AskClean;
                CommandStep::NeedPoint
            }
            (Page::Hub, DialogResponse::Submitted(m)) => {
                let (acts, _, default) = self.actions();
                let act = acts.get(get_choice(&m, "do", default)).copied().unwrap_or(Action::Compute);
                self.msg = None;
                self.keep();
                match act {
                    Action::Room(r) => self.page = Page::Room(r),
                    Action::Links => self.page = Page::Links,
                    Action::Openings => self.page = Page::Openings,
                    Action::Options => self.page = Page::Options,
                    Action::Outer => self.page = Page::Outer,
                    Action::Inner => self.page = Page::Inner,
                    Action::PickOuter => {
                        self.page = Page::Done;
                        return deferred("RV_ESTERNOPICK", self.key());
                    }
                    Action::AddDoor => {
                        self.page = Page::Done;
                        return deferred("RV_PORTAPICK", self.key());
                    }
                    Action::Compute => {
                        self.page = Page::Done;
                        commands::set_pending(self.handles.clone(), self.saved.clone());
                        return CommandStep::Dispatch("RV_VANOAPPLY".into());
                    }
                }
                CommandStep::NeedPoint
            }
            (Page::Hub, _) => {
                // Closed without calculating: offer to clear the drawing of
                // the corner letters, room names and leaders.
                self.keep();
                self.page = Page::AskClean;
                CommandStep::NeedPoint
            }
            (Page::AskClean, DialogResponse::Submitted(_)) => {
                self.page = Page::Done;
                deferred("RV_PULISCI", self.key())
            }
            (Page::AskClean, _) => {
                self.page = Page::Done;
                CommandStep::Cancel
            }
            (Page::Door(spot), DialogResponse::Submitted(m)) => {
                match self.read_door(&spot, &m) {
                    Ok(()) => {
                        self.msg = None;
                        self.draft.clear();
                        self.keep();
                        self.page = Page::All;
                    }
                    Err(e) => {
                        self.msg = Some(e);
                        self.draft = m;
                    }
                }
                CommandStep::NeedPoint
            }
            (page, DialogResponse::Submitted(m)) => {
                match page {
                    Page::Room(r) => self.read_room(r, &m),
                    Page::Links => self.read_links(&m),
                    Page::Openings => self.read_openings(&m),
                    Page::Options => self.read_options(&m),
                    Page::Outer => self.read_outer(&m),
                    Page::Inner => self.read_inner(&m),
                    _ => {}
                }
                self.keep();
                self.page = Page::Hub;
                CommandStep::NeedPoint
            }
            (_, _) => {
                // "Back": the host sends no values with it; nothing changes.
                self.msg = None;
                self.draft.clear();
                self.page = Page::All;
                CommandStep::NeedPoint
            }
        }
    }
}

// ── Letter size ─────────────────────────────────────────────────────────────

/// Asks the height of the corner letters before writing them. Texts in a
/// drawing have a height in drawing units: they grow with the zoom like the
/// lines. A smaller height keeps them apart where corners crowd together.
pub struct LetterSizeDialog {
    key: String,
    def: DialogDef,
    done: bool,
    /// The height shown, used when the box comes back empty or unreadable.
    h: f64,
}

impl LetterSizeDialog {
    pub fn new(key: String, h: f64, auto: f64) -> Self {
        let fmt = |v: f64| commands::fmt_num(v, 3);
        let def = DialogDef::new(tr!("Lettere vertici — dimensione", "Corner letters — size", "Letras de esquinas — tamaño", "Lettres des angles — taille", "Köşe harfleri — boyut", "Letras dos cantos — tamanho", "Litery narożników — rozmiar"))
            .with_control(info(tr!(
                format!("Le lettere sono già sul disegno, alte {}. Per cambiarle scrivi un'altra altezza e premi Riscrivi; altrimenti chiudi.", fmt(h)),
                format!("The letters are already on the drawing, {} high. To change them type another height and press Rewrite; otherwise close.", fmt(h)),
                format!("Las letras ya están en el dibujo, con altura {}. Para cambiarlas escriba otra altura y pulse Reescribir; si no, cierre.", fmt(h)),
                format!("Les lettres sont déjà sur le dessin, hautes de {}. Pour les changer, saisissez une autre hauteur et appuyez sur Réécrire ; sinon fermez.", fmt(h)),
                format!("Harfler çizimde zaten var, yükseklik {}. Değiştirmek için başka bir yükseklik yazıp Yeniden yaz'a basın; yoksa kapatın.", fmt(h)),
                format!("As letras já estão no desenho, com altura {}. Para as mudar escreva outra altura e prima Reescrever; caso contrário feche.", fmt(h)),
                format!("Litery są już na rysunku, wysokość {}. Aby je zmienić, wpisz inną wysokość i naciśnij Napisz ponownie; w przeciwnym razie zamknij.", fmt(h)),
            )))
            .with_control(info(tr!(
                format!(
                    "Altezza delle lettere, nelle unità del disegno. Proposta per questi vani: {}. Se le lettere si \
                     ammucchiano su riseghe e spigoli vicini, rimpiccioliscile (per esempio alla metà); se si leggono male \
                     stampate, ingrandiscile. Rieseguendo il comando le lettere vengono riscritte con la nuova altezza.",
                    fmt(auto)
                ),
                format!(
                    "Letter height, in drawing units. Proposed for these rooms: {}. If the letters crowd on recesses and \
                     close corners, make them smaller (for example half); if they read badly in print, make them bigger. \
                     Running the command again rewrites the letters at the new height.",
                    fmt(auto)
                ),
                format!(
                    "Altura de las letras, en unidades del dibujo. Propuesta para estas estancias: {}. Si las letras se amontonan en retranqueos y esquinas cercanas, hágalas más pequeñas (por ejemplo la mitad); si se leen mal impresas, hágalas más grandes. Al ejecutar de nuevo el comando las letras se reescriben con la nueva altura.",
                    fmt(auto)
                ),
                format!(
                    "Hauteur des lettres, en unités du dessin. Proposée pour ces pièces : {}. Si les lettres s'entassent sur les décrochements et les angles rapprochés, réduisez-les (par exemple de moitié) ; si elles se lisent mal à l'impression, agrandissez-les. En relançant la commande, les lettres sont réécrites à la nouvelle hauteur.",
                    fmt(auto)
                ),
                format!(
                    "Harflerin yüksekliği, çizim biriminde. Bu odalar için önerilen: {}. Harfler girinti ve yakın köşelerde üst üste biniyorsa küçültün (örneğin yarıya); baskıda zor okunuyorsa büyütün. Komut yeniden çalıştırıldığında harfler yeni yükseklikle yeniden yazılır.",
                    fmt(auto)
                ),
                format!(
                    "Altura das letras, em unidades do desenho. Proposta para estes compartimentos: {}. Se as letras se amontoam em reentrâncias e cantos próximos, reduza-as (por exemplo para metade); se se leem mal impressas, aumente-as. Ao executar de novo o comando, as letras são reescritas com a nova altura.",
                    fmt(auto)
                ),
                format!(
                    "Wysokość liter w jednostkach rysunku. Proponowana dla tych pomieszczeń: {}. Jeśli litery nakładają się na uskokach i bliskich narożnikach, zmniejsz je (np. o połowę); jeśli źle się czytają po wydruku, powiększ je. Po ponownym uruchomieniu polecenia litery zostaną napisane od nowa z nową wysokością.",
                    fmt(auto)
                ),
            )))
            .with_control(DialogControl::Number {
                id: "h".into(),
                label: tr!("Altezza lettere", "Letter height", "Altura de las letras", "Hauteur des lettres", "Harf yüksekliği", "Altura das letras", "Wysokość liter").into(),
                default: h,
                min: Some(0.0),
                max: None,
                step: Some(auto / 4.0),
            })
            .submit_label(tr!("Riscrivi", "Rewrite", "Reescribir", "Réécrire", "Yeniden yaz", "Reescrever", "Napisz ponownie"))
            .cancel_label(tr!("Chiudi", "Close", "Cerrar", "Fermer", "Kapat", "Fechar", "Zamknij"))
            .width(520.0);
        LetterSizeDialog { key, def, done: false, h }
    }
}

impl InteractiveCommand for LetterSizeDialog {
    fn prompt(&self) -> String {
        tr!("RV_ETICHETTE: scegli l'altezza delle lettere", "RV_ETICHETTE: choose the letter height", "RV_ETICHETTE: elija la altura de las letras", "RV_ETICHETTE : choisissez la hauteur des lettres", "RV_ETICHETTE: harf yüksekliğini seçin", "RV_ETICHETTE: escolha a altura das letras", "RV_ETICHETTE: wybierz wysokość liter").into()
    }
    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
    fn on_enter(&mut self) -> CommandStep {
        CommandStep::Cancel
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        (!self.done).then(|| self.def.clone())
    }
    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        self.done = true;
        let DialogResponse::Submitted(m) = response else {
            return CommandStep::Cancel;
        };
        // An empty or unreadable box (a decimal comma the number box does not
        // take, for instance) writes the letters at the height shown.
        let h = get_num(&m, "h").filter(|v| v.is_finite() && *v > 0.0).unwrap_or(self.h);
        // Same height: the letters on the drawing are already right.
        if (h - self.h).abs() <= self.h * 1e-9 {
            return CommandStep::Cancel;
        }
        if h > 0.0 && h.is_finite() {
            deferred("RV_ETICHETTEAPPLY", format!("{} {h}", self.key))
        } else {
            CommandStep::Cancel
        }
    }
}

// ── Measures book dialog ────────────────────────────────────────────────────

pub struct BookDialog {
    def: DialogDef,
    done: bool,
}

impl BookDialog {
    pub fn new(default_path: String) -> Self {
        let def = DialogDef::new(tr!("Libretto delle misure", "Measures book", "Libro de medidas", "Carnet de mesures", "Ölçü defteri", "Caderno de medidas", "Dziennik pomiarów"))
            .with_control(info(
                tr!(
                    "Salva l'ultimo calcolo come file CSV: misure con calcolate e scarti, σ₀, coordinate dei vertici, superfici \
                     e perimetri dei vani. Si apre con Excel o LibreOffice Calc.",
                    "Saves the last calculation as a CSV file: measures with computed values and residuals, σ₀, corner \
                     coordinates, room areas and perimeters. It opens in Excel or LibreOffice Calc.",
                    "Guarda el último cálculo como archivo CSV: medidas con valores calculados y residuos, σ₀, coordenadas de las esquinas, superficies y perímetros de las estancias. Se abre con Excel o LibreOffice Calc.",
                    "Enregistre le dernier calcul dans un fichier CSV : mesures avec valeurs calculées et résidus, σ₀, coordonnées des angles, surfaces et périmètres des pièces. Il s'ouvre avec Excel ou LibreOffice Calc.",
                    "Son hesabı CSV dosyası olarak kaydeder: hesaplanan değerler ve artıklarla ölçüler, σ₀, köşe koordinatları, odaların alanları ve çevreleri. Excel veya LibreOffice Calc ile açılır.",
                    "Guarda o último cálculo como ficheiro CSV: medidas com valores calculados e resíduos, σ₀, coordenadas dos cantos, áreas e perímetros dos compartimentos. Abre-se com Excel ou LibreOffice Calc.",
                    "Zapisuje ostatnie obliczenie jako plik CSV: pomiary z wartościami obliczonymi i odchyłkami, σ₀, współrzędne narożników, powierzchnie i obwody pomieszczeń. Otwiera się w Excelu lub LibreOffice Calc.",
                )
                .to_string(),
            ))
            .with_control(csv_picker(&default_path))
            .with_control(info(
                tr!(
                    "Le coordinate sono nel sistema del disegno, con il vertice A (o 1A) dove l'avevi disegnato.",
                    "Coordinates are in the drawing system, with corner A (or 1A) where you drew it.",
                    "Las coordenadas están en el sistema del dibujo, con la esquina A (o 1A) donde la dibujó.",
                    "Les coordonnées sont dans le système du dessin, avec l'angle A (ou 1A) là où vous l'avez dessiné.",
                    "Koordinatlar çizim sistemindedir; A (veya 1A) köşesi onu çizdiğiniz yerdedir.",
                    "As coordenadas estão no sistema do desenho, com o canto A (ou 1A) onde o desenhou.",
                    "Współrzędne są w układzie rysunku, z narożnikiem A (lub 1A) tam, gdzie go narysowano.",
                )
                .to_string(),
            ))
            .submit_label(tr!("Salva", "Save", "Guardar", "Enregistrer", "Kaydet", "Guardar", "Zapisz"))
            .cancel_label(tr!("Annulla", "Cancel", "Cancelar", "Annuler", "İptal", "Cancelar", "Anuluj"))
            .width(560.0);
        BookDialog { def, done: false }
    }
}

impl InteractiveCommand for BookDialog {
    fn prompt(&self) -> String {
        tr!("RV_LIBRETTO: scegli dove salvare il libretto", "RV_LIBRETTO: choose where to save the book", "RV_LIBRETTO: elija dónde guardar el libro", "RV_LIBRETTO : choisissez où enregistrer le carnet", "RV_LIBRETTO: defterin nereye kaydedileceğini seçin", "RV_LIBRETTO: escolha onde guardar o caderno", "RV_LIBRETTO: wybierz, gdzie zapisać dziennik").into()
    }
    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
    fn on_enter(&mut self) -> CommandStep {
        CommandStep::Cancel
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        (!self.done).then(|| self.def.clone())
    }
    fn on_dialog_response(&mut self, response: DialogResponse) -> CommandStep {
        self.done = true;
        let DialogResponse::Submitted(m) = response else {
            return CommandStep::Cancel;
        };
        match get_path(&m, "csv_path") {
            Some(p) => {
                commands::set_pending_book_path(p);
                CommandStep::Dispatch("RV_LIBRETTOAPPLY".into())
            }
            None => CommandStep::Cancel,
        }
    }
}

// ── Guide ───────────────────────────────────────────────────────────────────

pub fn guide_sections() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            tr!("Avvertenza", "Notice", "Aviso", "Avertissement", "Uyarı", "Aviso", "Uwaga"),
            tr!(
                "Progetto hobbistico, realizzato per divertimento e non adatto a un uso professionale: controlla sempre i \
                 risultati. L'autore non si assume responsabilità per il suo uso.",
                "Hobby project, made for fun and not suitable for professional use: always check the results. The author \
                 takes no responsibility for its use.",
                "Proyecto aficionado, hecho por diversión y no apto para uso profesional: compruebe siempre los resultados. El autor no asume ninguna responsabilidad por su uso.",
                "Projet amateur, réalisé pour le plaisir et non adapté à un usage professionnel : vérifiez toujours les résultats. L'auteur décline toute responsabilité quant à son utilisation.",
                "Hobi projesi, eğlence için yapılmıştır ve profesyonel kullanıma uygun değildir: sonuçları her zaman kontrol edin. Yazar, kullanımından doğacak hiçbir sorumluluğu kabul etmez.",
                "Projeto amador, feito por diversão e não adequado a uso profissional: verifique sempre os resultados. O autor não assume qualquer responsabilidade pelo seu uso.",
                "Projekt hobbystyczny, zrobiony dla zabawy i nieprzeznaczony do użytku zawodowego: zawsze sprawdzaj wyniki. Autor nie ponosi żadnej odpowiedzialności za jego użycie.",
            ),
        ),
        (
            tr!("Prima di iniziare", "Before you start", "Antes de empezar", "Avant de commencer", "Başlamadan önce", "Antes de começar", "Zanim zaczniesz"),
            tr!(
                "Disegna ogni vano come polilinea chiusa, a occhio, con i comandi del CAD (PLINEA … Chiudi). Contano solo \
                 il numero e l'ordine dei vertici: forma e dimensioni le sistema il plugin. Poi usa i pulsanti 1, 2 e 3 \
                 nell'ordine; 1 e 2 sono facoltativi.",
                "Draw each room as a closed polyline, by eye, with the CAD's commands (PLINE … Close). Only the number and \
                 order of the corners matter: the plugin fixes shape and size. Then use buttons 1, 2 and 3 in order; 1 and \
                 2 are optional.",
                "Dibuje cada estancia como polilínea cerrada, a ojo, con los comandos del CAD (PLINE … Cerrar). Solo importan el número y el orden de las esquinas: el plugin corrige forma y tamaño. Después use los botones 1, 2 y 3 en orden; 1 y 2 son opcionales.",
                "Dessinez chaque pièce comme une polyligne fermée, à main levée, avec les commandes du CAO (PLINE … Clore). Seuls le nombre et l'ordre des angles comptent : le plugin corrige forme et dimensions. Utilisez ensuite les boutons 1, 2 et 3 dans l'ordre ; 1 et 2 sont facultatifs.",
                "Her odayı CAD komutlarıyla (PLINE … Kapat) göz kararı kapalı bir çoklu çizgi olarak çizin. Yalnızca köşelerin sayısı ve sırası önemlidir: eklenti şekli ve boyutu düzeltir. Sonra 1, 2 ve 3 düğmelerini sırayla kullanın; 1 ve 2 isteğe bağlıdır.",
                "Desenhe cada compartimento como polilinha fechada, à mão, com os comandos do CAD (PLINE … Fechar). Só importam o número e a ordem dos cantos: o plugin corrige a forma e as dimensões. Depois use os botões 1, 2 e 3 por ordem; 1 e 2 são opcionais.",
                "Narysuj każde pomieszczenie jako zamkniętą polilinię, na oko, poleceniami CAD (PLINE … Zamknij). Liczą się tylko liczba i kolejność narożników: wtyczka poprawia kształt i wymiary. Następnie użyj przycisków 1, 2 i 3 po kolei; 1 i 2 są opcjonalne.",
            ),
        ),
        (
            tr!("1. Perimetro esterno (facoltativo)", "1. Outer perimeter (optional)", "1. Perímetro exterior (opcional)", "1. Périmètre extérieur (facultatif)", "1. Dış çevre (isteğe bağlı)", "1. Perímetro exterior (opcional)", "1. Obrys zewnętrzny (opcjonalnie)"),
            tr!(
                "Se il perimetro dell'edificio è stato rilevato con la stazione totale, disegnalo come polilinea chiusa e \
                 premi \"1. Perimetro esterno\": cliccalo e premi Invio. Resta fermo nel calcolo e i vani si posizionano \
                 da soli dentro l'edificio, con meno diagonali. Invio senza clic = nessun perimetro.",
                "If the building outline was surveyed with a total station, draw it as a closed polyline and press \
                 \"1. Outer perimeter\": click it and press Enter. It stays still in the calculation and the rooms place \
                 themselves inside the building, with fewer diagonals. Enter without a click = no perimeter.",
                "Si el perímetro del edificio se ha levantado con la estación total, dibújelo como polilínea cerrada y pulse \"1. Perímetro exterior\": haga clic en él y pulse Intro. Queda fijo en el cálculo y las estancias se colocan solas dentro del edificio, con menos diagonales. Intro sin clic = sin perímetro.",
                "Si le périmètre du bâtiment a été relevé à la station totale, dessinez-le comme une polyligne fermée et appuyez sur \"1. Périmètre extérieur\" : cliquez dessus et appuyez sur Entrée. Il reste fixe dans le calcul et les pièces se placent seules à l'intérieur du bâtiment, avec moins de diagonales. Entrée sans clic = pas de périmètre.",
                "Binanın çevresi total station ile ölçüldüyse, onu kapalı bir çoklu çizgi olarak çizin ve \"1. Dış çevre\" düğmesine basın: ona tıklayın ve Enter'a basın. Hesapta sabit kalır ve odalar binanın içine kendiliğinden, daha az köşegenle yerleşir. Tıklamadan Enter = çevre yok.",
                "Se o perímetro do edifício foi levantado com a estação total, desenhe-o como polilinha fechada e prima \"1. Perímetro exterior\": clique nele e prima Enter. Fica fixo no cálculo e os compartimentos colocam-se sozinhos dentro do edifício, com menos diagonais. Enter sem clique = sem perímetro.",
                "Jeśli obrys budynku zmierzono tachimetrem, narysuj go jako zamkniętą polilinię i naciśnij \"1. Obrys zewnętrzny\": kliknij go i naciśnij Enter. W obliczeniu pozostaje nieruchomy, a pomieszczenia same układają się wewnątrz budynku, z mniejszą liczbą przekątnych. Enter bez kliknięcia = brak obrysu.",
            ),
        ),
        (
            tr!("2. Spessori dei muri esterni", "2. Outer wall thicknesses", "2. Espesores de los muros exteriores", "2. Épaisseurs des murs extérieurs", "2. Dış duvar kalınlıkları", "2. Espessuras das paredes exteriores", "2. Grubości ścian zewnętrznych"),
            tr!(
                "Premi \"2. Spessori muri esterni\" e clicca i lati del perimetro uno alla volta. Per ognuno una finestra chiede lo spessore del muro e il verso: verso il centro (muro esterno normale, entra nel calcolo) o verso l'esterno (solo disegno). Appena premi OK, la linea parallela e il valore di quel lato compaiono sul disegno (layer RILIEVO_PERIMETRO): un lato senza linea è un lato dimenticato. La casella \"anche per tutti i lati\" riempie quelli ancora vuoti. Invio per finire: il riepilogo elenca i lati rimasti senza spessore. Gli spessori restano sul disegno e i lati dei vani lungo il perimetro restano a quella distanza.",
                "Press \"2. Outer wall thicknesses\" and click the perimeter sides one at a time. For each, a window asks the wall thickness and the direction: towards the centre (a normal outer wall, used in the calculation) or towards the outside (drawing only). As soon as you press OK, that side's parallel line and value appear on the drawing (layer RILIEVO_PERIMETRO): a side without a line is a forgotten side. The \"also for every side\" box fills the ones still empty. Enter to finish: the summary lists the sides left without a thickness. The thicknesses stay on the drawing and the room sides along the perimeter stay at that distance.",
                "Pulse \"2. Espesores de muros exteriores\" y haga clic en los lados del perímetro uno a uno. Para cada uno una ventana pide el espesor del muro y el sentido: hacia el centro (muro exterior normal, entra en el cálculo) o hacia el exterior (solo dibujo). Al pulsar Aceptar, la línea paralela y el valor de ese lado aparecen en el dibujo (capa RILIEVO_PERIMETRO): un lado sin línea es un lado olvidado. La casilla \"también para todos los lados\" rellena los que siguen vacíos. Intro para terminar: el resumen enumera los lados sin espesor. Los espesores quedan en el dibujo y los lados de las estancias a lo largo del perímetro quedan a esa distancia.",
                "Appuyez sur \"2. Épaisseurs des murs extérieurs\" et cliquez les côtés du périmètre un par un. Pour chacun une fenêtre demande l'épaisseur du mur et le sens : vers le centre (mur extérieur normal, pris dans le calcul) ou vers l'extérieur (dessin seul). Dès que vous appuyez sur OK, la ligne parallèle et la valeur de ce côté apparaissent sur le dessin (calque RILIEVO_PERIMETRO) : un côté sans ligne est un côté oublié. La case \"aussi pour tous les côtés\" remplit ceux encore vides. Entrée pour finir : le récapitulatif liste les côtés restés sans épaisseur. Les épaisseurs restent sur le dessin et les côtés des pièces le long du périmètre restent à cette distance.",
                "\"2. Dış duvar kalınlıkları\" düğmesine basın ve çevrenin kenarlarına tek tek tıklayın. Her biri için bir pencere duvar kalınlığını ve yönü sorar: merkeze doğru (normal dış duvar, hesaba girer) veya dışa doğru (yalnızca çizim). Tamam'a basar basmaz o kenarın paralel çizgisi ve değeri çizimde görünür (RILIEVO_PERIMETRO katmanı): çizgisi olmayan kenar unutulmuş bir kenardır. \"Tüm kenarlar için de\" kutusu henüz boş olanları doldurur. Bitirmek için Enter: özet, kalınlığı olmayan kenarları listeler. Kalınlıklar çizimde kalır ve çevre boyunca oda kenarları bu uzaklıkta kalır.",
                "Prima \"2. Espessuras das paredes exteriores\" e clique nos lados do perímetro um de cada vez. Para cada um uma janela pede a espessura da parede e o sentido: para o centro (parede exterior normal, entra no cálculo) ou para o exterior (só desenho). Logo que prime OK, a linha paralela e o valor desse lado aparecem no desenho (camada RILIEVO_PERIMETRO): um lado sem linha é um lado esquecido. A caixa \"também para todos os lados\" preenche os que ainda estão vazios. Enter para terminar: o resumo lista os lados sem espessura. As espessuras ficam no desenho e os lados dos compartimentos ao longo do perímetro ficam a essa distância.",
                "Naciśnij \"2. Grubości ścian zewnętrznych\" i klikaj boki obrysu po kolei. Dla każdego okno pyta o grubość ściany i kierunek: do środka (zwykła ściana zewnętrzna, wchodzi do obliczeń) lub na zewnątrz (tylko rysunek). Po naciśnięciu OK linia równoległa i wartość tego boku od razu pojawiają się na rysunku (warstwa RILIEVO_PERIMETRO): bok bez linii to bok zapomniany. Pole \"także dla wszystkich boków\" wypełnia te jeszcze puste. Enter, aby zakończyć: podsumowanie wymienia boki bez grubości. Grubości zostają na rysunku, a boki pomieszczeń wzdłuż obrysu zachowują tę odległość.",
            ),
        ),
        (
            tr!("2b. Vani sul perimetro interno e tramezze", "2b. Rooms on the inner perimeter and partitions", "2b. Estancias en el perímetro interior y tabiques", "2b. Pièces sur le périmètre intérieur et cloisons", "2b. İç çevrede odalar ve bölme duvarlar", "2b. Compartimentos no perímetro interior e tabiques", "2b. Pomieszczenia na obrysie wewnętrznym i ścianki działowe"),
            tr!(
                "Quando premi Invio in \"2. Spessori muri esterni\", ogni lato di vano vicino e quasi parallelo alla linea interna di un muro esterno viene portato sopra quella linea; gli spigoli si ricalcolano incrociando i lati vicini (Ctrl+Z annulla). Poi «Avanti: tramezze» (o il pulsante \"Spessori tramezze\"): seleziona prima la linea da spostare, il lato del vano (verde), poi la linea di fronte che resta ferma (arancione): il lato di un altro vano o una qualunque linea del disegno. Scrivi la distanza che hai misurato tra le due: la prima diventa parallela alla seconda, a quella distanza. Una tramezza alla volta, Invio per finire.",
                "When you press Enter in \"2. Outer wall thicknesses\", every room side near and nearly parallel to the inner line of an outer wall is moved onto that line; the corners are found again where the sides next to it cross (Ctrl+Z undoes it). Then «Next: partitions» (or the \"Partition thicknesses\" button): select first the line to move, the side of the room (green), then the facing line that stays put (orange): the side of another room or any line of the drawing. Type the distance you measured between the two: the first becomes parallel to the second, at that distance. One partition at a time, Enter to finish.",
                "Al pulsar Intro en \"2. Espesores de muros exteriores\", cada lado de estancia cercano y casi paralelo a la línea interior de un muro exterior se lleva sobre esa línea; las esquinas se recalculan cruzando los lados vecinos (Ctrl+Z deshace). Luego «Siguiente: tabiques» (o el botón \"Espesores de tabiques\"): seleccione primero la línea que se moverá, el lado de la estancia (verde), y luego la línea de enfrente que queda fija (naranja): el lado de otra estancia o cualquier línea del dibujo. Escriba la distancia que midió entre las dos: la primera queda paralela a la segunda, a esa distancia. Un tabique cada vez, Intro para terminar.",
                "Quand vous appuyez sur Entrée dans \"2. Épaisseurs des murs extérieurs\", chaque côté de pièce proche et presque parallèle à la ligne intérieure d'un mur extérieur est porté sur cette ligne ; les coins sont recalculés en croisant les côtés voisins (Ctrl+Z annule). Puis « Suivant : cloisons » (ou le bouton \"Épaisseurs des cloisons\") : sélectionnez d'abord la ligne à déplacer, le côté de la pièce (vert), puis la ligne d'en face qui reste fixe (orange) : le côté d'une autre pièce ou n'importe quelle ligne du dessin. Saisissez la distance que vous avez mesurée entre les deux : la première devient parallèle à la deuxième, à cette distance. Une cloison à la fois, Entrée pour finir.",
                "\"2. Dış duvar kalınlıkları\" içinde Enter'a bastığınızda, bir dış duvarın iç çizgisine yakın ve neredeyse paralel her oda kenarı o çizginin üzerine taşınır; köşeler komşu kenarların kesiştiği yerde yeniden bulunur (Ctrl+Z geri alır). Sonra «İleri: bölme duvarlar» (veya \"Bölme duvar kalınlıkları\" düğmesi): önce taşınacak çizgiyi, yani odanın kenarını (yeşil), sonra yerinde kalan karşıdaki çizgiyi (turuncu) seçin: başka bir odanın kenarı ya da çizimdeki herhangi bir çizgi. İkisi arasında ölçtüğünüz uzaklığı yazın: birincisi ikinciye bu uzaklıkta paralel olur. Her seferinde bir bölme duvar, bitirmek için Enter.",
                "Quando prime Enter em \"2. Espessuras das paredes exteriores\", cada lado de compartimento próximo e quase paralelo à linha interior de uma parede exterior é levado para cima dessa linha; os cantos são recalculados cruzando os lados vizinhos (Ctrl+Z anula). Depois «Seguinte: tabiques» (ou o botão \"Espessuras dos tabiques\"): selecione primeiro a linha a mover, o lado do compartimento (verde), e depois a linha da frente que fica parada (laranja): o lado de outro compartimento ou qualquer linha do desenho. Escreva a distância que mediu entre as duas: a primeira fica paralela à segunda, a essa distância. Um tabique de cada vez, Enter para terminar.",
                "Gdy naciśniesz Enter w \"2. Grubości ścian zewnętrznych\", każdy bok pomieszczenia blisko i prawie równolegle do wewnętrznej linii ściany zewnętrznej zostaje przeniesiony na tę linię; narożniki są wyznaczane na nowo z przecięcia sąsiednich boków (Ctrl+Z cofa). Potem «Dalej: ścianki działowe» (lub przycisk \"Grubości ścianek działowych\"): wybierz najpierw linię do przesunięcia, bok pomieszczenia (zielony), potem linię naprzeciwko, która zostaje na miejscu (pomarańczowa): bok innego pomieszczenia lub dowolną linię rysunku. Wpisz zmierzoną między nimi odległość: pierwsza staje się równoległa do drugiej, w tej odległości. Jedna ścianka naraz, Enter, aby zakończyć.",
            ),
        ),
        (
            tr!("3. Vani: numeri, lettere e misure", "3. Rooms: numbers, letters and measures", "3. Estancias: números, letras y medidas", "3. Pièces : numéros, lettres et mesures", "3. Odalar: numaralar, harfler ve ölçüler", "3. Compartimentos: números, letras e medidas", "3. Pomieszczenia: numery, litery i pomiary"),
            tr!(
                "Premi \"3. Vani\" e seleziona i vani (un clic sulla linea, o una finestra per prenderne tanti), poi Invio: \
                 al centro di ogni vano compare il suo numero, sugli angoli A, B, C … Si apre subito la finestra delle \
                 misure, divisa vano per vano dal vano 1 all'ultimo; scorrila con la barra a destra e scrivi lati e \
                 diagonali (un vano di n spigoli vuole tutti i lati e almeno n−3 diagonali o vincoli). Funziona anche \
                 senza perimetro esterno.",
                "Press \"3. Rooms\" and select the rooms (click a line, or drag a window for many), then Enter: each room's \
                 number appears in its middle, A, B, C … at the corners. The measures window opens at once, split room by \
                 room from room 1 to the last; scroll it with the bar on the right and type sides and diagonals (a room of \
                 n corners needs all sides and at least n−3 diagonals or constraints). It also works without an outer \
                 perimeter.",
                "Pulse \"3. Estancias\" y seleccione las estancias (clic en una línea, o una ventana para muchas), luego Intro: en el centro de cada estancia aparece su número, en las esquinas A, B, C … Se abre enseguida la ventana de medidas, dividida estancia por estancia de la 1 a la última; desplácela con la barra de la derecha y escriba lados y diagonales (una estancia de n esquinas necesita todos los lados y al menos n−3 diagonales o restricciones). Funciona también sin perímetro exterior.",
                "Appuyez sur \"3. Pièces\" et sélectionnez les pièces (clic sur une ligne, ou une fenêtre pour plusieurs), puis Entrée : le numéro de chaque pièce apparaît en son centre, A, B, C … aux angles. La fenêtre des mesures s'ouvre aussitôt, divisée pièce par pièce de la 1 à la dernière ; faites-la défiler avec la barre de droite et saisissez côtés et diagonales (une pièce de n angles demande tous les côtés et au moins n−3 diagonales ou contraintes). Cela fonctionne aussi sans périmètre extérieur.",
                "\"3. Odalar\" düğmesine basın ve odaları seçin (bir çizgiye tıklayın veya birçoğu için pencere), sonra Enter: her odanın ortasında numarası, köşelerde A, B, C … belirir. Ölçü penceresi hemen açılır, 1. odadan sonuncusuna kadar oda oda bölünmüştür; sağdaki çubukla kaydırın ve kenarları ve köşegenleri girin (n köşeli bir oda tüm kenarları ve en az n−3 köşegen veya kısıt ister). Dış çevre olmadan da çalışır.",
                "Prima \"3. Compartimentos\" e selecione os compartimentos (clique numa linha, ou uma janela para muitos), depois Enter: no centro de cada compartimento aparece o seu número, nos cantos A, B, C … Abre-se logo a janela das medidas, dividida compartimento a compartimento do 1 ao último; desloque-a com a barra à direita e escreva lados e diagonais (um compartimento de n cantos precisa de todos os lados e de pelo menos n−3 diagonais ou restrições). Funciona também sem perímetro exterior.",
                "Naciśnij \"3. Pomieszczenia\" i zaznacz pomieszczenia (kliknij linię albo okno dla wielu), potem Enter: w środku każdego pomieszczenia pojawia się jego numer, w narożnikach A, B, C … Od razu otwiera się okno pomiarów, podzielone pomieszczenie po pomieszczeniu od 1 do ostatniego; przewijaj je paskiem po prawej i wpisz boki i przekątne (pomieszczenie o n narożnikach wymaga wszystkich boków i co najmniej n−3 przekątnych lub warunków). Działa także bez obrysu zewnętrznego.",
            ),
        ),
        (
            tr!("Porte, finestre e muri tra i vani", "Doors, windows and walls between rooms", "Puertas, ventanas y muros entre estancias", "Portes, fenêtres et murs entre pièces", "Kapılar, pencereler ve odalar arası duvarlar", "Portas, janelas e paredes entre compartimentos", "Drzwi, okna i ściany między pomieszczeniami"),
            tr!(
                "In fondo ai vani, premi \"＋ Aggiungi porta o finestra\" e clicca sul disegno, sul muro, dove si trova. Tra \
                 due vani il plugin riconosce i due lati: scrivi la distanza dallo spigolo allo stipite nei due vani, la \
                 larghezza e lo spessore del muro misurato nella porta. Basta questo a collegare i due vani. Un angolo \
                 noto o un lato orizzontale / verticale può prendere il posto di una diagonale.",
                "Below the rooms, press \"＋ Add a door or window\" and click on the drawing, on the wall, where it is. \
                 Between two rooms the plugin finds both sides: type the distance from the corner to the jamb in both \
                 rooms, the width and the wall thickness measured in the door. That alone links the two rooms. A known \
                 angle or a horizontal / vertical side can take the place of a diagonal.",
                "Debajo de las estancias, pulse \"＋ Añadir puerta o ventana\" y haga clic en el dibujo, sobre el muro, donde se encuentra. Entre dos estancias el plugin encuentra los dos lados: escriba la distancia de la esquina a la jamba en las dos estancias, la anchura y el espesor del muro medido en la puerta. Basta con esto para enlazar las dos estancias. Un ángulo conocido o un lado horizontal / vertical puede sustituir a una diagonal.",
                "Sous les pièces, appuyez sur \"＋ Ajouter une porte ou une fenêtre\" et cliquez sur le dessin, sur le mur, à l'endroit où elle se trouve. Entre deux pièces, le plugin trouve les deux côtés : saisissez la distance de l'angle au tableau dans les deux pièces, la largeur et l'épaisseur du mur mesurée dans la porte. Cela suffit à lier les deux pièces. Un angle connu ou un côté horizontal / vertical peut remplacer une diagonale.",
                "Odaların altında \"＋ Kapı veya pencere ekle\" düğmesine basın ve çizimde, duvarın üzerinde, bulunduğu yere tıklayın. İki oda arasında eklenti iki kenarı bulur: iki odada köşeden kasaya uzaklığı, genişliği ve kapıda ölçülen duvar kalınlığını girin. İki odayı bağlamak için bu yeterlidir. Bilinen bir açı veya yatay / dikey bir kenar bir köşegenin yerini alabilir.",
                "Por baixo dos compartimentos, prima \"＋ Acrescentar porta ou janela\" e clique no desenho, sobre a parede, onde ela se encontra. Entre dois compartimentos o plugin encontra os dois lados: escreva a distância do canto à ombreira nos dois compartimentos, a largura e a espessura da parede medida na porta. Basta isto para ligar os dois compartimentos. Um ângulo conhecido ou um lado horizontal / vertical pode substituir uma diagonal.",
                "Pod pomieszczeniami naciśnij \"＋ Dodaj drzwi lub okno\" i kliknij na rysunku, na ścianie, w miejscu, gdzie się znajdują. Między dwoma pomieszczeniami wtyczka znajduje oba boki: wpisz odległość od narożnika do ościeża w obu pomieszczeniach, szerokość i grubość ściany zmierzoną w drzwiach. To wystarczy, by powiązać oba pomieszczenia. Znany kąt lub bok poziomy / pionowy może zastąpić przekątną.",
            ),
        ),
        (
            tr!("4. Calcola", "4. Compute", "4. Calcular", "4. Calculer", "4. Hesapla", "4. Calcular", "4. Oblicz"),
            tr!(
                "Premi \"▶ Calcola\": le polilinee dei vani vengono portate nella forma calcolata e il disegno si aggiorna \
                 da solo (Ctrl+Z annulla). Porte e finestre vanno su RILIEVO_APERTURE; su RILIEVO_QUOTE quote dei lati, \
                 diagonali, collegamenti e la tabella misurata / calcolata / scarto, con in rosso gli scarti oltre la \
                 tolleranza. Una finestra riassume superfici e scarti. Se le misure non bastano o non tornano, la finestra \
                 delle misure si riapre con il motivo.",
                "Press \"▶ Compute\": the room polylines are moved to the computed shape and the drawing updates by itself \
                 (Ctrl+Z undoes it). Doors and windows go on RILIEVO_APERTURE; on RILIEVO_QUOTE side dimensions, \
                 diagonals, links and the measured / computed / residual table, residuals over the tolerance in red. A \
                 window sums up areas and residuals. If the measures are not enough or do not fit, the measures window \
                 reopens with the reason.",
                "Pulse \"▶ Calcular\": las polilíneas de las estancias se llevan a la forma calculada y el dibujo se actualiza solo (Ctrl+Z deshace). Puertas y ventanas van a RILIEVO_APERTURE; en RILIEVO_QUOTE cotas de los lados, diagonales, enlaces y la tabla medida / calculada / residuo, con en rojo los residuos fuera de tolerancia. Una ventana resume superficies y residuos. Si las medidas no bastan o no cuadran, la ventana de medidas se vuelve a abrir con el motivo.",
                "Appuyez sur \"▶ Calculer\" : les polylignes des pièces sont amenées à la forme calculée et le dessin se met à jour tout seul (Ctrl+Z annule). Portes et fenêtres vont sur RILIEVO_APERTURE ; sur RILIEVO_QUOTE cotes des côtés, diagonales, liaisons et le tableau mesuré / calculé / résidu, les résidus hors tolérance en rouge. Une fenêtre résume surfaces et résidus. Si les mesures ne suffisent pas ou ne concordent pas, la fenêtre des mesures se rouvre avec le motif.",
                "\"▶ Hesapla\" düğmesine basın: oda çoklu çizgileri hesaplanan şekle getirilir ve çizim kendiliğinden güncellenir (Ctrl+Z geri alır). Kapılar ve pencereler RILIEVO_APERTURE üzerine gider; RILIEVO_QUOTE üzerinde kenar ölçüleri, köşegenler, bağlantılar ve ölçülen / hesaplanan / artık tablosu, toleransı aşan artıklar kırmızı. Bir pencere alanları ve artıkları özetler. Ölçüler yetmezse veya tutmazsa ölçü penceresi nedeniyle yeniden açılır.",
                "Prima \"▶ Calcular\": as polilinhas dos compartimentos são levadas à forma calculada e o desenho atualiza-se sozinho (Ctrl+Z anula). Portas e janelas vão para RILIEVO_APERTURE; em RILIEVO_QUOTE cotas dos lados, diagonais, ligações e a tabela medida / calculada / resíduo, com a vermelho os resíduos fora da tolerância. Uma janela resume áreas e resíduos. Se as medidas não bastarem ou não baterem certo, a janela das medidas reabre-se com o motivo.",
                "Naciśnij \"▶ Oblicz\": polilinie pomieszczeń zostają przeniesione do obliczonego kształtu, a rysunek aktualizuje się sam (Ctrl+Z cofa). Drzwi i okna trafiają na RILIEVO_APERTURE; na RILIEVO_QUOTE wymiary boków, przekątne, powiązania i tabela zmierzone / obliczone / odchyłka, odchyłki ponad tolerancję na czerwono. Okno podsumowuje powierzchnie i odchyłki. Jeśli pomiarów jest za mało lub się nie zgadzają, okno pomiarów otwiera się ponownie z powodem.",
            ),
        ),
        (
            tr!("4b. Modificare le misure", "4b. Editing the measures", "4b. Modificar las medidas", "4b. Modifier les mesures", "4b. Ölçüleri düzenleme", "4b. Editar as medidas", "4b. Edycja pomiarów"),
            tr!(
                "Dopo il calcolo, la finestra del risultato ha il pulsante \"◂ Modifica misure\" e la barra ha «Modifica misure» \
                 (RV_MODIFICA): si riapre la finestra delle misure dell'ultimo calcolo con tutto quello che avevi scritto. \
                 Correggi quello che serve e premi di nuovo \"▶ Calcola\": il risultato precedente di quei vani (quote, \
                 diagonali, tabella, numeri) viene cancellato e ridisegnato (Ctrl+Z torna indietro). Le misure restano in \
                 memoria finché Open CAD Studio è aperto.",
                "After a calculation, the result window has the \"◂ Edit measures\" button and the ribbon has «Edit measures» \
                 (RV_MODIFICA): the measures window of the last calculation reopens with everything you typed. Correct \
                 what you need and press \"▶ Compute\" again: the previous result of those rooms (dimensions, diagonals, \
                 table, numbers) is deleted and drawn again (Ctrl+Z goes back). The measures are kept while Open CAD \
                 Studio stays open.",
                "Tras el cálculo, la ventana del resultado tiene el botón \"◂ Modificar medidas\" y la cinta tiene «Modificar medidas» (RV_MODIFICA): se vuelve a abrir la ventana de medidas del último cálculo con todo lo que había escrito. Corrija lo necesario y pulse de nuevo \"▶ Calcular\": el resultado anterior de esas estancias (cotas, diagonales, tabla, números) se borra y se vuelve a dibujar (Ctrl+Z vuelve atrás). Las medidas se conservan mientras Open CAD Studio esté abierto.",
                "Après le calcul, la fenêtre du résultat a le bouton \"◂ Modifier les mesures\" et le ruban a « Modifier les mesures » (RV_MODIFICA) : la fenêtre des mesures du dernier calcul se rouvre avec tout ce que vous aviez saisi. Corrigez ce qu'il faut et appuyez de nouveau sur \"▶ Calculer\" : le résultat précédent de ces pièces (cotes, diagonales, tableau, numéros) est effacé et redessiné (Ctrl+Z revient en arrière). Les mesures sont gardées tant qu'Open CAD Studio reste ouvert.",
                "Hesaptan sonra sonuç penceresinde \"◂ Ölçüleri düzenle\" düğmesi, şeritte de «Ölçüleri düzenle» (RV_MODIFICA) bulunur: son hesabın ölçü penceresi yazdığınız her şeyle yeniden açılır. Gerekeni düzeltip yeniden \"▶ Hesapla\" düğmesine basın: bu odaların önceki sonucu (ölçüler, köşegenler, tablo, numaralar) silinir ve yeniden çizilir (Ctrl+Z geri döner). Ölçüler Open CAD Studio açık kaldıkça saklanır.",
                "Depois do cálculo, a janela do resultado tem o botão \"◂ Editar medidas\" e a faixa tem «Editar medidas» (RV_MODIFICA): a janela das medidas do último cálculo reabre-se com tudo o que tinha escrito. Corrija o que for preciso e prima de novo \"▶ Calcular\": o resultado anterior desses compartimentos (cotas, diagonais, tabela, números) é apagado e redesenhado (Ctrl+Z volta atrás). As medidas ficam guardadas enquanto o Open CAD Studio estiver aberto.",
                "Po obliczeniu okno wyniku ma przycisk \"◂ Edytuj pomiary\", a wstążka przycisk «Edytuj pomiary» (RV_MODIFICA): okno pomiarów ostatniego obliczenia otwiera się ponownie ze wszystkim, co wpisano. Popraw, co trzeba, i ponownie naciśnij \"▶ Oblicz\": poprzedni wynik tych pomieszczeń (wymiary, przekątne, tabela, numery) zostaje usunięty i narysowany od nowa (Ctrl+Z cofa). Pomiary są pamiętane, dopóki Open CAD Studio jest otwarte.",
            ),
        ),
        (
            tr!("5. Porte e finestre nei muri", "5. Doors and windows in the walls", "5. Puertas y ventanas en los muros", "5. Portes et fenêtres dans les murs", "5. Duvarlarda kapılar ve pencereler", "5. Portas e janelas nas paredes", "5. Drzwi i okna w ścianach"),
            tr!(
                "A disegno finito, \"Porte e finestre\" apre il foro nel muro: scegli porta o finestra, larghezza e \
                 altezza; clicca lo spigolo da cui misuri (perimetro esterno o vano), poi il lato su cui sta il foro, e \
                 scrivi la distanza dallo spigolo. Il lato cliccato e la linea parallela dall'altra parte del muro vengono \
                 interrotti, la campitura si svuota nel foro e su RILIEVO_APERTURE nascono serramento e quota \
                 larghezza/altezza, fuori dal perimetro dell'edificio. Solo disegno: un vano interrotto non entra più nel \
                 calcolo.",
                "With the drawing finished, \"Doors and windows\" opens the hole in the wall: choose door or window, width \
                 and height; click the corner you measure from (outer perimeter or room), then the side the opening is \
                 on, and type the distance from the corner. The clicked side and the parallel line on the other side of \
                 the wall are cut, the hatch is emptied in the hole and the frame and a width/height label appear on \
                 RILIEVO_APERTURE, outside the building's perimeter. Drawing only: an opened room no longer takes part in \
                 the calculation.",
                "Con el dibujo terminado, \"Puertas y ventanas\" abre el hueco en el muro: elija puerta o ventana, ancho y alto; haga clic en la esquina desde la que mide (perímetro exterior o estancia), luego en el lado donde está el hueco, y escriba la distancia desde la esquina. El lado pulsado y la línea paralela al otro lado del muro se interrumpen, el sombreado se vacía en el hueco y en RILIEVO_APERTURE aparecen la carpintería y la cota ancho/alto, fuera del perímetro del edificio. Solo dibujo: una estancia interrumpida ya no entra en el cálculo.",
                "Une fois le dessin terminé, \"Portes et fenêtres\" ouvre le trou dans le mur : choisissez porte ou fenêtre, largeur et hauteur ; cliquez sur le coin depuis lequel vous mesurez (périmètre extérieur ou pièce), puis sur le côté où se trouve l'ouverture, et saisissez la distance depuis le coin. Le côté cliqué et la ligne parallèle de l'autre côté du mur sont interrompus, la hachure est vidée dans le trou et la menuiserie et la cote largeur/hauteur apparaissent sur RILIEVO_APERTURE, à l'extérieur du périmètre du bâtiment. Dessin seul : une pièce interrompue n'entre plus dans le calcul.",
                "Çizim bitince \"Kapılar ve pencereler\" duvarda boşluğu açar: kapı veya pencere, genişlik ve yükseklik seçin; ölçtüğünüz köşeye (dış çevre veya oda), sonra açıklığın bulunduğu kenara tıklayın ve köşeden uzaklığı yazın. Tıklanan kenar ve duvarın diğer tarafındaki paralel çizgi kesilir, tarama boşlukta boşaltılır ve RILIEVO_APERTURE üzerinde doğrama ile genişlik/yükseklik ölçüsü binanın çevresinin dışında belirir. Yalnızca çizim: kesilen oda artık hesaba girmez.",
                "Com o desenho terminado, \"Portas e janelas\" abre o vão na parede: escolha porta ou janela, largura e altura; clique no canto a partir do qual mede (perímetro exterior ou compartimento), depois no lado onde fica o vão, e escreva a distância a partir do canto. O lado clicado e a linha paralela do outro lado da parede são interrompidos, a trama esvazia-se no vão e em RILIEVO_APERTURE surgem a caixilharia e a cota largura/altura, fora do perímetro do edifício. Só desenho: um compartimento interrompido já não entra no cálculo.",
                "Po zakończeniu rysunku \"Drzwi i okna\" otwiera otwór w ścianie: wybierz drzwi lub okno, szerokość i wysokość; kliknij narożnik, od którego mierzysz (obrys zewnętrzny lub pomieszczenie), potem bok, na którym jest otwór, i wpisz odległość od narożnika. Kliknięty bok i równoległa linia po drugiej stronie ściany zostają przerwane, kreskowanie opróżnia się w otworze, a na RILIEVO_APERTURE pojawiają się stolarka i wymiar szerokość/wysokość, na zewnątrz obrysu budynku. Tylko rysunek: przerwane pomieszczenie nie wchodzi już do obliczeń.",
            ),
        ),
        (
            tr!("Libretto delle misure", "Measures book", "Libro de medidas", "Carnet de mesures", "Ölçü defteri", "Caderno de medidas", "Dziennik pomiarów"),
            tr!(
                "Libretto misure (RV_LIBRETTO) salva l'ultimo calcolo in un CSV per Excel o Calc: misure, scarti, σ₀, \
                 coordinate dei vertici, superfici e perimetri. Si può anche spuntare nella finestra delle misure.",
                "Measures book (RV_LIBRETTO) saves the last calculation as a CSV for Excel or Calc: measures, residuals, \
                 σ₀, corner coordinates, areas and perimeters. It can also be ticked in the measures dialog.",
                "Libro de medidas (RV_LIBRETTO) guarda el último cálculo en un CSV para Excel o Calc: medidas, residuos, σ₀, coordenadas de las esquinas, superficies y perímetros. También se puede marcar en la ventana de medidas.",
                "Carnet de mesures (RV_LIBRETTO) enregistre le dernier calcul dans un CSV pour Excel ou Calc : mesures, résidus, σ₀, coordonnées des angles, surfaces et périmètres. On peut aussi le cocher dans la fenêtre des mesures.",
                "Ölçü defteri (RV_LIBRETTO) son hesabı Excel veya Calc için bir CSV'ye kaydeder: ölçüler, artıklar, σ₀, köşe koordinatları, alanlar ve çevreler. Ölçü penceresinde de işaretlenebilir.",
                "Caderno de medidas (RV_LIBRETTO) guarda o último cálculo num CSV para Excel ou Calc: medidas, resíduos, σ₀, coordenadas dos cantos, áreas e perímetros. Também se pode assinalar na janela das medidas.",
                "Dziennik pomiarów (RV_LIBRETTO) zapisuje ostatnie obliczenie w pliku CSV dla Excela lub Calc: pomiary, odchyłki, σ₀, współrzędne narożników, powierzchnie i obwody. Można go też zaznaczyć w oknie pomiarów.",
            ),
        ),
        (
            tr!("Manuale di rilievo (PDF)", "Surveying manual (PDF)", "Manual de levantamiento (PDF)", "Manuel de relevé (PDF)", "Ölçüm kılavuzu (PDF)", "Manual de levantamento (PDF)", "Podręcznik pomiaru (PDF)"),
            tr!(
                "Il pulsante Manuale PDF apre una guida passo passo, con disegni, per rilevare un intero appartamento: \
                 eidotipo, misure dei vani, diagonali e controlli, mobili che ostacolano, porte comuni, finestre e muri \
                 esterni, lettura degli scarti, lista di controllo per il cantiere. (In italiano.)",
                "The PDF manual button opens a step-by-step guide, with drawings, to survey a whole flat: sketch, room \
                 measures, diagonals and checks, furniture in the way, shared doors, windows and outer walls, reading the \
                 residuals, a site checklist.",
                "El botón Manual PDF abre una guía paso a paso, con dibujos, para levantar una vivienda entera: croquis, medidas de las estancias, diagonales y controles, muebles que estorban, puertas comunes, ventanas y muros exteriores, lectura de los residuos, lista de comprobación para la obra.",
                "Le bouton Manuel PDF ouvre un guide pas à pas, avec dessins, pour relever un logement entier : croquis, mesures des pièces, diagonales et contrôles, meubles gênants, portes communes, fenêtres et murs extérieurs, lecture des résidus, liste de contrôle pour le chantier.",
                "PDF kılavuz düğmesi, bütün bir konutu ölçmek için çizimli, adım adım bir rehber açar: kroki, oda ölçüleri, köşegenler ve kontroller, engel olan mobilyalar, ortak kapılar, pencereler ve dış duvarlar, artıkların okunması, saha için kontrol listesi.",
                "O botão Manual PDF abre um guia passo a passo, com desenhos, para levantar uma habitação inteira: croqui, medidas dos compartimentos, diagonais e controlos, móveis que atrapalham, portas comuns, janelas e paredes exteriores, leitura dos resíduos, lista de verificação para a obra.",
                "Przycisk Podręcznik PDF otwiera przewodnik krok po kroku, z rysunkami, do pomiaru całego mieszkania: szkic, pomiary pomieszczeń, przekątne i kontrole, przeszkadzające meble, wspólne drzwi, okna i ściany zewnętrzne, odczyt odchyłek, lista kontrolna na budowę.",
            ),
        ),
        (
            tr!("Comandi", "Commands", "Comandos", "Commandes", "Komutlar", "Comandos", "Polecenia"),
            tr!(
                "RV_PERIMETRO, RV_SPESSORI, RV_VANO, RV_MODIFICA, RV_LIBRETTO, RV_APPLICA, RV_GUIDE, RV_MANUALE; RV_LANG AUTO|it|en|de|zh-CN|… cambia la lingua.",
                "RV_PERIMETRO, RV_SPESSORI, RV_VANO, RV_MODIFICA, RV_LIBRETTO, RV_APPLICA, RV_GUIDE, RV_MANUALE; RV_LANG AUTO|it|en|de|zh-CN|… changes the language.",
                "RV_PERIMETRO, RV_SPESSORI, RV_VANO, RV_MODIFICA, RV_LIBRETTO, RV_APPLICA, RV_GUIDE, RV_MANUALE; RV_LANG AUTO|it|en|de|zh-CN|… cambia el idioma.",
                "RV_PERIMETRO, RV_SPESSORI, RV_VANO, RV_MODIFICA, RV_LIBRETTO, RV_APPLICA, RV_GUIDE, RV_MANUALE ; RV_LANG AUTO|it|en|de|zh-CN|… change la langue.",
                "RV_PERIMETRO, RV_SPESSORI, RV_VANO, RV_MODIFICA, RV_LIBRETTO, RV_APPLICA, RV_GUIDE, RV_MANUALE; RV_LANG AUTO|it|en|de|zh-CN|… dili değiştirir.",
                "RV_PERIMETRO, RV_SPESSORI, RV_VANO, RV_MODIFICA, RV_LIBRETTO, RV_APPLICA, RV_GUIDE, RV_MANUALE; RV_LANG AUTO|it|en|de|zh-CN|… muda o idioma.",
                "RV_PERIMETRO, RV_SPESSORI, RV_VANO, RV_MODIFICA, RV_LIBRETTO, RV_APPLICA, RV_GUIDE, RV_MANUALE; RV_LANG AUTO|it|en|de|zh-CN|… zmienia język.",
            ),
        ),
    ]
}

pub struct GuideDialog {
    def: DialogDef,
    done: bool,
}

impl GuideDialog {
    pub fn new() -> Self {
        let mut def = DialogDef::new(tr!("Room Survey — guida", "Room Survey — guide", "Room Survey — guía", "Room Survey — guide", "Room Survey — rehber", "Room Survey — guia", "Pomoc Room Survey"));
        for (title, body) in guide_sections() {
            def = def.with_control(info(title.to_string())).with_control(info(body.to_string()));
        }
        def = def.submit_label("OK").cancel_label(tr!("Chiudi", "Close", "Cerrar", "Fermer", "Kapat", "Fechar", "Zamknij")).width(600.0);
        GuideDialog { def, done: false }
    }
}

impl Default for GuideDialog {
    fn default() -> Self {
        Self::new()
    }
}

impl InteractiveCommand for GuideDialog {
    fn prompt(&self) -> String {
        tr!("Guida di Room Survey", "Room Survey guide", "Guía de Room Survey", "Guide de Room Survey", "Room Survey rehberi", "Guia do Room Survey", "Przewodnik Room Survey").into()
    }
    fn on_point(&mut self, _pt: [f64; 3]) -> CommandStep {
        CommandStep::NeedPoint
    }
    fn on_enter(&mut self) -> CommandStep {
        CommandStep::Done
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        (!self.done).then(|| self.def.clone())
    }
    fn on_dialog_response(&mut self, _response: DialogResponse) -> CommandStep {
        self.done = true;
        CommandStep::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved_for(survey: &Survey) -> Saved {
        let (sides, others) = survey.initial(3, &|v, d| format!("{v:.d$}"));
        Saved {
            sides,
            others,
            h: 0.2,
            tol: 0.02,
            dims: true,
            table: true,
            csv: false,
            csv_path: String::new(),
            constraints: vec![],
            openings: vec![],
            unit: 0,
            fill: true,
            replace: false,
            outer: String::new(),
            outer_t: String::new(),
            outer_walls: vec![],
                inner_walls: vec![],
                heights: Vec::new(),
                areas: true,
                look: Default::default(),
        }
    }

    fn two() -> Survey {
        Survey::new(vec![
            vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]],
            vec![[4.3, 0.0], [7.0, 0.0], [7.0, 3.0], [4.3, 3.0]],
        ])
    }

    fn text(m: &mut HashMap<String, DialogValue>, id: &str, v: &str) {
        m.insert(id.to_string(), DialogValue::Text(v.to_string()));
    }

    fn pick(d: &MeasureDialog, want: Action) -> HashMap<String, DialogValue> {
        let (acts, labels, _) = d.actions();
        let index = acts.iter().position(|a| *a == want).unwrap();
        let mut m = HashMap::new();
        m.insert("do".to_string(), DialogValue::Choice { index, text: labels[index].clone() });
        m
    }

    #[test]
    fn rooms_chosen_by_window_selection() {
        let room = |h: u64, x: f64, y: f64| Room {
            handle: Handle::new(h),
            pts: vec![[x, y], [x + 3.0, y], [x + 3.0, y + 2.0], [x, y + 2.0]],
            z: 0.0,
            had_arcs: false,
        };
        // Two rows of rooms: 1, 2 on top; 3, 4 below.
        let rooms = vec![room(1, 4.0, 0.0), room(2, 0.0, 3.0), room(3, 0.0, 0.1), room(4, 4.0, 3.2)];
        let mut t = PickRoomTool::new(rooms, "RV_VANOOPEN", "RV_VANO");
        assert!(t.is_selection_gathering() && t.accepts_drag_selection());
        // One room clicked first, then a window over everything (plus a stray object).
        t.on_selection_complete(vec![Handle::new(3)]);
        t.on_selection_complete(vec![Handle::new(1), Handle::new(2), Handle::new(3), Handle::new(4), Handle::new(99)]);
        let order: Vec<u64> = t.chosen.iter().map(|&i| t.rooms[i].handle.value()).collect();
        assert_eq!(order, vec![3, 2, 4, 1], "first pick stays first, the rest in reading order");
        assert_eq!(t.on_cursor_move([0.0; 3]).len(), 4);
        // One deselected in the CAD.
        t.on_selection_complete(vec![Handle::new(2), Handle::new(3), Handle::new(1)]);
        assert_eq!(t.chosen.len(), 3);
        assert!(matches!(t.on_enter(), CommandStep::Dispatch(ref c) if c == "RV_VANOOPEN"));
        assert_eq!(take_deferred("RV_VANOOPEN").as_deref(), Some("3,2,1"));
    }

    #[test]
    fn spot_between_two_rooms() {
        let s = two();
        // In the wall between the rooms, near the bottom.
        let spot = find_spot(&s.rooms, [4.1, 0.8]).unwrap();
        assert_eq!(spot, DoorSpot { room: 0, from: 1, to: 2, other: Some((1, 0, 3)) });
        assert_eq!(DoorSpot::decode(&spot.encode()), Some(spot));
        // On an outer wall: no room behind.
        let spot = find_spot(&s.rooms, [2.0, 3.05]).unwrap();
        assert_eq!((spot.room, spot.other), (0, None));
        // On the far side of room 2: not matched with room 1 across it.
        let spot = find_spot(&s.rooms, [7.02, 1.0]).unwrap();
        assert_eq!((spot.room, spot.other), (1, None));
        assert!(find_spot(&s.rooms, [50.0, 50.0]).is_none());
    }

    #[test]
    fn one_window_room_by_room() {
        let s = two();
        let mut d = MeasureDialog::new(vec![Handle::new(0x71), Handle::new(0x72)], &s, &saved_for(&s), None);
        let def = d.modal_dialog().unwrap();
        // Headings in order: room 1, room 2, then doors … options.
        let heads: Vec<String> = def
            .rows
            .iter()
            .flat_map(|r| r.controls.iter())
            .filter_map(|c| match c {
                DialogControl::StyledText { text, style: TextStyle::Heading, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert!(heads[0].contains('1') && heads[1].contains('2'), "{heads:?}");
        assert!(heads.len() >= 5, "{heads:?}");
        // Room 2's boxes, with prefixed ids; bare letters for an extra diagonal.
        let mut m = HashMap::new();
        for i in 0..4 {
            text(&mut m, &format!("r1.s{i}"), "3,00");
        }
        text(&mut m, "r1.o0a", "2A");
        text(&mut m, "r1.o0b", "2C");
        text(&mut m, "r1.o0m", "4,03");
        text(&mut m, "r1.o1a", "b");
        text(&mut m, "r1.o1b", "d");
        text(&mut m, "r1.o1m", "4,04");
        text(&mut m, "r1.c0a", "a");
        text(&mut m, "r1.c0b", "90");
        // "Add a door": the values are kept, then the wall is clicked.
        let ev = DialogEvent { control_id: "add_door".into(), action: "click".into(), value: None, current_values: m.clone() };
        assert!(matches!(d.on_dialog_action(ev), DialogActionResponse::Submit));
        assert!(matches!(d.on_dialog_response(DialogResponse::Submitted(m.clone())), CommandStep::Dispatch(_)));
        assert_eq!(d.saved.sides[4][2], "3,00");
        assert!(d.saved.others.iter().any(|r| r[0] == "2B" && r[1] == "2D" && r[3] == "4,04"), "{:?}", d.saved.others);
        assert_eq!(d.saved.constraints, vec![vec!["2A".to_string(), "90".into()]]);
        assert!(d.saved.others[0][0].starts_with('1'));
        let (ok, status) = d.room_status(1);
        assert!(ok && status.contains('2'), "{status}");
        assert!(!d.room_status(0).0);
        // Compute hands over to the command.
        let mut d = MeasureDialog::new(vec![Handle::new(0x71), Handle::new(0x72)], &s, &d.saved, None);
        assert!(matches!(d.on_dialog_response(DialogResponse::Submitted(m)), CommandStep::Dispatch(ref c) if c == "RV_VANOAPPLY"));
        assert!(d.modal_dialog().is_none());
        assert!(d.saved.replace, "the drawing is always updated");
    }

    #[test]
    fn door_by_click_links_the_rooms() {
        let s = two();
        let mut saved = saved_for(&s);
        for r in saved.sides.iter_mut() {
            r[2] = r[1].clone();
        }
        for r in saved.others.iter_mut() {
            r[3] = r[2].clone();
        }
        let spot = find_spot(&s.rooms, [4.1, 0.8]).unwrap();
        let mut d = MeasureDialog::new(vec![Handle::new(0x73), Handle::new(0x74)], &s, &saved, None).starting(Start::Door(spot.clone()));
        assert_eq!(d.unlinked().unwrap(), vec![2]);
        assert!(d.modal_dialog().unwrap().title.contains('1'));
        // Missing width: stays on the page, keeps what was typed.
        let mut m = HashMap::new();
        text(&mut m, "name", "P1");
        text(&mut m, "d1", "1,00");
        d.on_dialog_response(DialogResponse::Submitted(m.clone()));
        assert_eq!(d.page, Page::Door(spot));
        assert!(d.msg.is_some() && d.saved.openings.is_empty());
        text(&mut m, "w", "0,90");
        text(&mut m, "t", "0,30");
        text(&mut m, "d2", "1,00");
        d.on_dialog_response(DialogResponse::Submitted(m));
        assert_eq!(d.page, Page::All);
        assert_eq!(d.saved.openings.len(), 2);
        assert_eq!(d.saved.openings[0][1], "1B-1C");
        assert_eq!(d.saved.openings[1][1], "2A-2D");
        assert!(d.unlinked().unwrap().is_empty(), "the door links the rooms");
        assert!(d.opening_lines()[0].contains("↔"), "{:?}", d.opening_lines());
    }

    #[test]
    fn door_without_second_distance_gives_wall_thickness() {
        let s = two();
        let spot = find_spot(&s.rooms, [4.1, 0.8]).unwrap();
        let mut d = MeasureDialog::new(vec![Handle::new(0x75), Handle::new(0x76)], &s, &saved_for(&s), None).starting(Start::Door(spot));
        let mut m = HashMap::new();
        text(&mut m, "d1", "1");
        text(&mut m, "w", "0,9");
        text(&mut m, "t", "0,30");
        d.on_dialog_response(DialogResponse::Submitted(m));
        assert_eq!(d.saved.openings.len(), 1);
        let walls: Vec<_> = d.saved.others.iter().filter(|r| r[0] == "1B-1C").collect();
        assert_eq!(walls.len(), 2);
        assert_eq!(walls[0][3], "0,30");
    }

    #[test]
    fn single_room_uses_plain_letters() {
        let s = Survey::new(vec![vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]]]);
        let mut d = MeasureDialog::new(vec![Handle::new(0x77)], &s, &saved_for(&s), None);
        let mut m = HashMap::new();
        text(&mut m, "r0.o1a", "b");
        text(&mut m, "r0.o1b", "d");
        text(&mut m, "r0.o1m", "5");
        d.read_all(&m);
        assert!(d.saved.others.iter().any(|r| r[0] == "b" && r[3] == "5"));
        // Closing asks whether to delete the letters; "No" ends the command.
        assert!(matches!(d.on_dialog_response(DialogResponse::Cancelled), CommandStep::NeedPoint));
        assert_eq!(d.page, Page::AskClean);
        assert!(matches!(d.on_dialog_response(DialogResponse::Cancelled), CommandStep::Cancel));
    }
}
