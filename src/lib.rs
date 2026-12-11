// SPDX-License-Identifier: GPL-3.0-only
//! Room Survey — an external Open CAD Studio add-on for architectural
//! surveys measured with a tape or a laser meter.
//!
//! The room is first drawn by eye as a closed polyline. The plugin names its
//! corners (A, B, C, …), asks for the measured sides and diagonals, and
//! redraws the room with the true shape: exact when only the minimum is
//! measured (the sides plus `n − 3` diagonals), adjusted by least squares
//! with a residual for every measure when there are more. The result goes on
//! its own layer with dimensions and a table of measures and residuals.
//!
//! Several rooms can be surveyed together, linked by wall thicknesses and
//! measures through the doors, and the result saved as a measures book.
//!
//! The maths ([`solve`]) and the survey model ([`survey`]) are host-free and
//! unit-tested on their own;
//! [`commands`] and [`tools`] are the glue to the host.

use ocs_plugin_api::host::codec::Handle;
use ocs_plugin_api::host::{BuiltinPlugin, HostApi};
use ocs_plugin_api::manifest::{ApiVersion, PluginManifest};
use ocs_plugin_api::ribbon::{CadModule, ContextualTab, RibbonTab};

#[macro_use]
pub mod i18n;
pub mod commands;
pub mod holes;
pub mod labels;
pub mod mouse;
pub mod partitions;
pub mod persist;
mod ribbon;
pub mod sketch;
pub mod solve;
pub mod survey;
pub mod tools;

/// Reverse-DNS plugin id; also the folder name under `plugins/`.
pub const PLUGIN_ID: &str = "opencad.rilievovani";

// Keep in sync with plugin.toml (the version comes from Cargo.toml).
static MANIFEST: PluginManifest = PluginManifest {
    id: PLUGIN_ID,
    name: "Room Survey",
    version: env!("CARGO_PKG_VERSION"),
    description: "Room survey: adjust a room drawn by eye to the measured sides and diagonals \
                  (least squares), with residuals, dimensions and a table of measures. \
                  In the 23 languages of Open CAD Studio.",
    api_version: ApiVersion::CURRENT,
    ribbon_order: 61,
    xdata_apps: &[persist::APP],
    command_prefixes: &["RV_"],
};

struct RilievoPlugin;

impl BuiltinPlugin for RilievoPlugin {
    fn manifest(&self) -> &'static PluginManifest {
        &MANIFEST
    }

    fn ribbon(&self) -> Box<dyn CadModule> {
        Box::new(ribbon::RilievoModule)
    }

    fn dispatch(&self, host: &mut dyn HostApi, cmd: &str) -> bool {
        commands::handle(host, cmd)
    }

    /// The right-click menu entries shown while a surveyed room is selected
    /// (API 53), in the plugin's language when it loads.
    fn declarations(&self) -> Option<&'static str> {
        static JSON: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        Some(JSON.get_or_init(|| {
            let entries: Vec<serde_json::Value> = context_menu().iter().map(|(id, _, label)| serde_json::json!({ "id": id, "label": label })).collect();
            serde_json::json!({ "context_menu": entries }).to_string()
        }))
    }

    /// Double-click on a surveyed room: its measures open (API 53).
    fn on_double_click(&mut self, host: &mut dyn HostApi, handle: Handle, _point: [f64; 3]) -> bool {
        if persist::rooms_of(host, handle).is_none() {
            return false;
        }
        let _ = host.set_selection(&[handle]);
        commands::handle(host, "RV_MODIFICA")
    }

    /// An entry of the right-click menu on surveyed rooms (API 53).
    fn on_context_menu(&mut self, host: &mut dyn HostApi, id: &str, handles: &[Handle]) -> bool {
        let Some((_, cmd, _)) = context_menu().into_iter().find(|(i, _, _)| *i == id) else { return false };
        let _ = host.set_selection(handles);
        commands::handle(host, cmd)
    }

    /// «Surveyed room»: shown while a room of a calculation is selected.
    fn ribbon_tabs(&self) -> Vec<RibbonTab> {
        vec![RibbonTab {
            module: Box::new(ribbon::VanoModule),
            contextual: Some(ContextualTab { xdata_app: persist::APP.to_string(), value_prefix: Some(persist::TAG.to_string()) }),
        }]
    }
}

/// The right-click menu on surveyed rooms: (id, command, label).
fn context_menu() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("edit", "RV_MODIFICA", tr!("Modifica misure", "Edit measures", "Modificar medidas", "Modifier les mesures", "Ölçüleri düzenle", "Editar medidas", "Edytuj pomiary")),
        ("openings", "RV_FORO", tr!("Porte e finestre", "Doors and windows", "Puertas y ventanas", "Portes et fenêtres", "Kapılar ve pencereler", "Portas e janelas", "Drzwi i okna")),
        ("book", "RV_LIBRETTO", tr!("Libretto misure", "Measures book", "Libro de medidas", "Carnet de mesures", "Ölçü defteri", "Caderno de medidas", "Dziennik pomiarów")),
    ]
}

ocs_plugin_api::export_plugin!(RilievoPlugin);
