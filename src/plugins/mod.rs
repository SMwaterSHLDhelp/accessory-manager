pub mod mx_master_4;
pub mod scuf;

pub use mx_master_4::MxMaster4Plugin;
pub use scuf::ScufEnvisionPlugin;

use crate::plugin::PluginRegistry;

pub fn builtin_registry() -> PluginRegistry {
    let mut registry = PluginRegistry::new();
    registry.register(Box::new(MxMaster4Plugin::new()));
    registry.register(Box::new(ScufEnvisionPlugin::new()));
    registry
}
