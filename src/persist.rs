// SPDX-License-Identifier: GPL-3.0-only
//! What the plugin remembers, kept in the drawing itself.
//!
//! The measures typed for each calculation, what it drew, the last
//! calculation and its measures book are written in an XRecord of the
//! drawing (dictionary `RILIEVO_VANI`, record `STATO`) at every calculation,
//! as JSON. When a drawing is opened again — or another drawing's tab is
//! used — the plugin reads them back, so «Edit measures» works after Open
//! CAD Studio was closed.
//!
//! The room polylines of a calculation carry an XDATA record of application
//! `RILIEVO_VANI` with the key of their calculation: selecting one shows the
//! contextual ribbon tab, and «Edit measures» opens that calculation.

use std::collections::HashMap;
use std::sync::Mutex;

use ocs_plugin_api::host::codec::Handle;
use ocs_plugin_api::host::{ExtendedDataRecord, HostApi, XDataValue, XRecordEntry, XRecordValue};

use crate::commands::{self, hex, parse_handle};
use crate::survey::Saved;

/// XDATA application of the surveyed rooms, and the dictionary of the
/// record.
pub const APP: &str = "RILIEVO_VANI";
/// Record holding the state, under the dictionary [`APP`].
const RECORD: &str = "STATO";
/// Start of the XDATA string on a surveyed room: `RILIEVO:<handles>`.
pub const TAG: &str = "RILIEVO:";
/// Format of the record (group code 70).
const FORMAT: i16 = 1;
/// Characters per string entry of the record.
const CHUNK: usize = 240;

/// What the plugin remembers about one drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The measures typed, by calculation key (room handles in hex).
    pub saved: HashMap<String, Saved>,
    /// What each calculation drew, by its key.
    pub output: HashMap<String, Vec<Handle>>,
    /// The rooms of the last calculation.
    pub last_rooms: Option<Vec<Handle>>,
    /// The fixed perimeter (handle in hex) and its wall thicknesses.
    pub perimeter: Option<(String, Vec<Option<f64>>)>,
    /// The last measures book: CSV text and its file.
    pub last_book: Option<(String, String)>,
}

fn handles_json(hs: &[Handle]) -> serde_json::Value {
    serde_json::Value::Array(hs.iter().map(|h| serde_json::Value::String(hex(*h))).collect())
}

fn handles_of(v: Option<&serde_json::Value>) -> Vec<Handle> {
    v.and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().and_then(parse_handle)).collect()).unwrap_or_default()
}

impl State {
    pub fn to_json(&self) -> String {
        let saved: serde_json::Map<String, serde_json::Value> = self.saved.iter().map(|(k, s)| (k.clone(), s.to_json())).collect();
        let output: serde_json::Map<String, serde_json::Value> = self.output.iter().map(|(k, hs)| (k.clone(), handles_json(hs))).collect();
        serde_json::json!({
            "saved": saved,
            "output": output,
            "last_rooms": self.last_rooms.as_deref().map(handles_json),
            "perimeter": self.perimeter.as_ref().map(|(h, t)| serde_json::json!({ "handle": h, "thick": t })),
            "last_book": self.last_book.as_ref().map(|(csv, path)| serde_json::json!({ "csv": csv, "path": path })),
        })
        .to_string()
    }

    pub fn from_json(text: &str) -> Option<State> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let o = v.as_object()?;
        let saved = o
            .get("saved")
            .and_then(|x| x.as_object())
            .map(|m| m.iter().filter_map(|(k, s)| Saved::from_json(s).map(|s| (k.clone(), s))).collect())
            .unwrap_or_default();
        let output = o.get("output").and_then(|x| x.as_object()).map(|m| m.iter().map(|(k, hs)| (k.clone(), handles_of(Some(hs)))).collect()).unwrap_or_default();
        let last_rooms = Some(handles_of(o.get("last_rooms"))).filter(|v| !v.is_empty());
        let perimeter = o.get("perimeter").and_then(|p| {
            let h = p.get("handle")?.as_str()?.to_string();
            let t = p.get("thick").and_then(|x| x.as_array()).map(|a| a.iter().map(|x| x.as_f64()).collect()).unwrap_or_default();
            Some((h, t))
        });
        let last_book = o.get("last_book").and_then(|b| Some((b.get("csv")?.as_str()?.to_string(), b.get("path")?.as_str()?.to_string())));
        Some(State { saved, output, last_rooms, perimeter, last_book })
    }
}

/// Split `text` into string entries of at most [`CHUNK`] characters.
fn entries(text: &str) -> Vec<XRecordEntry> {
    let mut out = vec![XRecordEntry::new(70, XRecordValue::Int16(FORMAT))];
    let chars: Vec<char> = text.chars().collect();
    for part in chars.chunks(CHUNK) {
        out.push(XRecordEntry::new(300, XRecordValue::String(part.iter().collect())));
    }
    out
}

fn join(entries: &[XRecordEntry]) -> String {
    entries.iter().filter(|e| e.code == 300).filter_map(|e| e.value.as_string()).collect()
}

/// The state kept in the drawing, if any.
pub fn load(host: &dyn HostApi) -> Option<State> {
    let e = host.read_xrecord(&[APP], RECORD).ok()?;
    State::from_json(&join(&e))
}

/// Write the plugin's state for this drawing into it. Call it inside the
/// calculation's undo group, so Ctrl+Z takes it back with the drawing.
pub fn store(host: &mut dyn HostApi) {
    let text = commands::export_state().to_json();
    let e = entries(&text);
    if host.update_xrecord(&[APP], RECORD, e.clone()).is_err() {
        let _ = host.create_xrecord(&[APP], RECORD, e);
    }
}

/// Tab whose state the plugin holds now, and the states of the other tabs.
static CURRENT: Mutex<Option<u64>> = Mutex::new(None);
static OTHERS: Mutex<Option<HashMap<u64, State>>> = Mutex::new(None);

/// Before each command: when the active drawing changed, keep the state of
/// the previous one and take up this one's (from the drawing, the first
/// time it is seen).
pub fn sync(host: &dyn HostApi) {
    let tab = host.tab_id();
    let mut cur = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    if *cur == Some(tab) {
        return;
    }
    let mut others = OTHERS.lock().unwrap_or_else(|e| e.into_inner());
    let others = others.get_or_insert_with(HashMap::new);
    if let Some(old) = *cur {
        others.insert(old, commands::export_state());
    }
    let state = others.remove(&tab).or_else(|| load(host)).unwrap_or_default();
    commands::import_state(state);
    *cur = Some(tab);
}

/// Mark the rooms of a calculation with its key (XDATA), for the
/// contextual tab and «Edit measures».
pub fn tag_rooms(host: &mut dyn HostApi, hs: &[Handle]) {
    let key = format!("{TAG}{}", hs.iter().map(|h| hex(*h)).collect::<Vec<_>>().join(","));
    for &h in hs {
        let mut r = ExtendedDataRecord::new(APP);
        r.values.push(XDataValue::String(key.clone()));
        host.write_record(h, r);
    }
}

/// The rooms of the calculation of a surveyed room, from its XDATA.
pub fn rooms_of(host: &dyn HostApi, h: Handle) -> Option<Vec<Handle>> {
    let e = host.document().get_entity(h)?;
    let rec = e.common().extended_data.records().iter().find(|r| r.application_name == APP)?;
    rec.values.iter().find_map(|v| match v {
        XDataValue::String(s) if s.starts_with(TAG) => {
            let hs: Vec<Handle> = s[TAG.len()..].split(',').filter_map(parse_handle).collect();
            Some(hs).filter(|v| !v.is_empty())
        }
        _ => None,
    })
}

/// The calculation of the first surveyed room among the selection.
pub fn selected_rooms(host: &dyn HostApi) -> Option<Vec<Handle>> {
    host.selection().into_iter().find_map(|h| rooms_of(host, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_round_trips_through_the_record() {
        let mut s = State::default();
        let saved = Saved {
            sides: vec![vec!["A-B".into(), "4,00".into(), "4,012".into()]],
            others: vec![vec!["A".into(), "C".into(), "5,0".into(), "".into()]],
            h: 0.2,
            tol: 0.02,
            dims: true,
            table: false,
            csv: true,
            csv_path: "C:\\rilievi\\casa \"nuova\".csv".into(),
            constraints: vec![],
            openings: vec![vec!["P1".into(), "A-B".into()]],
            unit: 1,
            fill: false,
            replace: true,
            outer: "2F".into(),
            outer_t: "0,3".into(),
            outer_walls: vec![],
            inner_walls: vec![],
            heights: vec!["2,70".into(), "".into()],
            areas: false,
            look: Default::default(),
        };
        s.saved.insert("1A,2B".into(), saved.clone());
        s.output.insert("1A,2B".into(), vec![Handle::new(0x3F), Handle::new(0x40)]);
        s.last_rooms = Some(vec![Handle::new(0x1A), Handle::new(0x2B)]);
        s.perimeter = Some(("2F".into(), vec![Some(0.3), None]));
        s.last_book = Some(("a;b\nè;ü\n".repeat(200), "C:\\x.csv".into()));
        let e = entries(&s.to_json());
        assert!(e.len() > 3);
        assert!(e.iter().all(|x| x.value.as_string().map_or(true, |t| t.chars().count() <= CHUNK)));
        let back = State::from_json(&join(&e)).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn older_saved_takes_defaults() {
        let v = serde_json::json!({ "sides": [["A-B", "4", "4.01"]], "tol": 0.05 });
        let s = Saved::from_json(&v).unwrap();
        assert_eq!(s.sides[0][2], "4.01");
        assert_eq!(s.tol, 0.05);
        assert!(s.areas && s.heights.is_empty());
    }
}
