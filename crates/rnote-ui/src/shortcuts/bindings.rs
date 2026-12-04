use super::install::ACCELS;
use super::registry::{Accel, Key, find, rebindable};
use crate::RnApp;
use gtk4::prelude::*;
use once_cell::sync::Lazy;
use std::{collections::HashMap, sync::RwLock};
use tracing::warn;

/// GSettings key with user overrides, mapping ids to accelerator strings
const OVERRIDE_KEY: &str = "shortcut-overrides";

#[derive(Default)]
pub(super) struct Overrides {
    map: RwLock<HashMap<String, Vec<Accel>>>,
}

pub(super) static OVERRIDES: Lazy<Overrides> = Lazy::new(Overrides::default);

impl Overrides {
    pub(super) fn hydrate(&self, app: &RnApp) {
        let Some(settings) = app.app_settings() else {
            return;
        };
        let overrides = settings
            .value(OVERRIDE_KEY)
            .get::<HashMap<String, String>>()
            .unwrap_or_default();
        *self.map.write().unwrap() = overrides
            .into_iter()
            .map(|(id, accels)| {
                (
                    id,
                    split_accels(&accels)
                        .into_iter()
                        .filter_map(|accel| Accel::parse(&accel))
                        .collect(),
                )
            })
            .collect();
    }

    /// The user override when set, otherwise the defaults. An empty list disables the shortcut
    pub(super) fn accels(&self, id: &str) -> Vec<Accel> {
        match self.map.read().unwrap().get(id) {
            Some(accels) => accels.clone(),
            None => defaults_of(id).to_vec(),
        }
    }

    pub(super) fn is_bound_to(&self, id: &str, accel: &Accel) -> bool {
        match self.map.read().unwrap().get(id) {
            Some(accels) => accels.contains(accel),
            None => defaults_of(id).contains(accel),
        }
    }

    /// Rebinds `id`, or disables it when no accelerators are passed
    pub(super) fn set(&self, app: &RnApp, id: &str, new: &[Accel]) {
        self.claim(app, id, new.to_vec());
    }

    /// Restores the default accelerators of `id` and takes them back from other shortcuts
    pub(super) fn reset(&self, app: &RnApp, id: &str) {
        self.claim(app, id, defaults_of(id).to_vec());
    }

    pub(super) fn is_overridden(&self, id: &str) -> bool {
        self.map.read().unwrap().contains_key(id)
    }

    pub(super) fn conflict_for(&self, id: &str, accel: &Accel) -> Option<&'static Key> {
        rebindable()
            .filter(|key| key.id != id)
            .find(|key| self.is_bound_to(key.id, accel))
    }

    fn claim(&self, app: &RnApp, id: &str, next: Vec<Accel>) {
        self.store(id, &next);

        for other in rebindable().filter(|other| other.id != id) {
            let current = self.accels(other.id);
            if current.iter().any(|accel| next.contains(accel)) {
                let remaining = current
                    .into_iter()
                    .filter(|accel| !next.contains(accel))
                    .collect::<Vec<_>>();
                self.store(other.id, &remaining);
                ACCELS.apply(app, other);
            }
        }

        self.persist(app);
        if let Some(key) = find(id) {
            ACCELS.apply(app, key);
        }
    }

    /// Stores `accels` as override of `id`, dropping it when it equals the defaults
    fn store(&self, id: &str, accels: &[Accel]) {
        let is_default = accels == defaults_of(id);
        let mut map = self.map.write().unwrap();
        if is_default {
            map.remove(id);
        } else {
            map.insert(id.to_string(), accels.to_vec());
        }
    }

    fn persist(&self, app: &RnApp) {
        let Some(settings) = app.app_settings() else {
            return;
        };
        let overrides: HashMap<String, String> = self
            .map
            .read()
            .unwrap()
            .iter()
            .map(|(id, accels)| {
                (
                    id.clone(),
                    accels
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" "),
                )
            })
            .collect();
        if let Err(err) = settings.set_value(OVERRIDE_KEY, &overrides.to_variant()) {
            warn!("Failed persisting shortcut overrides, Err: {err}");
        }
    }
}

fn defaults_of(id: &str) -> &'static [Accel] {
    find(id).map(|key| key.defaults.as_slice()).unwrap_or(&[])
}

fn split_accels(value: &str) -> Vec<String> {
    value.split_whitespace().map(str::to_owned).collect()
}
