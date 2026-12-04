mod bindings;
mod dialog;
mod install;
mod registry;

use crate::RnApp;
use gtk4::gdk;

pub(crate) use dialog::open as open_dialog;
pub(crate) use install::{set_pen_types_text, set_text_entry_focus};
pub(crate) use registry::Accel;

/// Loads user overrides and installs all accelerators, call once at startup
pub(crate) fn init(app: &RnApp) {
    bindings::OVERRIDES.hydrate(app);
    install::ACCELS.apply_all(app);
}

/// Whether `key` and `modifiers` are bound to `id`
pub(crate) fn matches(id: &str, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
    debug_assert!(registry::find(id).is_some(), "unknown shortcut id `{id}`");
    let Some(accel) = Accel::from_event(key, modifiers) else {
        return false;
    };
    install::ACCELS.allows(&accel) && bindings::OVERRIDES.is_bound_to(id, &accel)
}
