//! What the player can change on this mod's page in Options > Mods.

use mod_api::{ClientHost, Registrar, SettingKey, SettingSpec};
use std::sync::OnceLock;

/// Something that is on or off. It is on until the player changes it.
pub struct Setting {
    key: &'static str,
    registered: OnceLock<SettingKey>,
}

/// Whether to turn the player along with their sub-level.
pub static TURN_WITH_SUB_LEVELS: Setting = Setting::new("turn_with_sub_levels");
/// Whether to receive snapshots over UDP. It counts from the next time the player joins.
pub static UDP: Setting = Setting::new("udp");

impl Setting {
    const fn new(key: &'static str) -> Self {
        Self {
            key,
            registered: OnceLock::new(),
        }
    }

    pub fn is_on(&self, host: &dyn ClientHost) -> bool {
        let value = self.registered.get().map(|key| host.setting_bool(*key));
        !matches!(value, Some(Ok(false)))
    }
}

/// Puts the settings on the page.
pub fn register(registrar: &mut dyn Registrar) {
    for setting in [&TURN_WITH_SUB_LEVELS, &UDP] {
        let label = format!("setting.sable_sunrise.{}", setting.key);
        let mut spec = SettingSpec::toggle(setting.key, label.as_str(), true);
        spec.tooltip = Some(format!("{label}.tooltip"));
        match registrar.register_setting(spec) {
            Ok(key) => {
                let _ = setting.registered.set(key);
            }
            Err(error) => eprintln!("[sable_sunrise] no setting {}: {error}", setting.key),
        }
    }
}
