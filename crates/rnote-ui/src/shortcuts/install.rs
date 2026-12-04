use super::bindings::OVERRIDES;
use super::registry::{Accel, Dispatch, Key, SHORTCUTS, Shortcut, is_devel};
use crate::RnApp;
use gtk4::prelude::*;
use once_cell::sync::Lazy;
use std::sync::atomic::{AtomicBool, Ordering};

/// Why character accelerators are withheld
#[derive(Clone, Copy)]
enum WithheldFor {
    TextEntry,
    Pen,
}

/// Installed accelerators for app actions
#[derive(Default)]
pub(super) struct Accels {
    text_entry: AtomicBool,
    pen_types_text: AtomicBool,
}

impl Accels {
    /// Withholds or restores accelerators for `reason` and applies them again when needed
    fn withhold(&self, app: &RnApp, reason: WithheldFor, on: bool) {
        let withheld = match reason {
            WithheldFor::TextEntry => &self.text_entry,
            WithheldFor::Pen => &self.pen_types_text,
        };
        if withheld.swap(on, Ordering::Relaxed) != on {
            self.apply_all(app);
        }
    }

    pub(super) fn apply_all(&self, app: &RnApp) {
        for key in SHORTCUTS.iter().filter_map(Shortcut::key) {
            self.apply(app, key);
        }
    }

    pub(super) fn apply(&self, app: &RnApp, key: &Key) {
        if key.devel && !is_devel() {
            return;
        }
        if let Dispatch::Action(action) = key.dispatch {
            let accels = OVERRIDES.accels(key.id);
            set_action_accels(
                app,
                action,
                accels
                    .iter()
                    .filter(|accel| self.allows(accel))
                    .map(ToString::to_string),
            );
        }
    }

    /// Keeps back character accelerators while something is withheld so `Ctrl+C` and similar still work
    pub(super) fn allows(&self, accel: &Accel) -> bool {
        !self.withheld() || !accel.types_character()
    }

    fn withheld(&self) -> bool {
        self.text_entry.load(Ordering::Relaxed) || self.pen_types_text.load(Ordering::Relaxed)
    }
}

pub(super) static ACCELS: Lazy<Accels> = Lazy::new(Accels::default);

/// Whether a text entry has focus
pub(crate) fn set_text_entry_focus(app: &RnApp, on: bool) {
    ACCELS.withhold(app, WithheldFor::TextEntry, on);
}

/// Whether the current pen types text with the keyboard
pub(crate) fn set_pen_types_text(app: &RnApp, on: bool) {
    ACCELS.withhold(app, WithheldFor::Pen, on);
}

fn set_action_accels(app: &RnApp, action: &str, accels: impl Iterator<Item = String>) {
    let accels = accels.collect::<Vec<_>>();
    app.set_accels_for_action(
        action,
        &accels.iter().map(String::as_str).collect::<Vec<_>>(),
    );
}
