use serde::Serialize;
pub use winz_shared::Hotkey;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub accelerator: String,
    pub registered: bool,
    pub held_by_z_bar: bool,
    pub error: Option<String>,
}

impl HotkeyStatus {
    pub fn protects(&self) -> bool {
        self.registered || self.held_by_z_bar
    }
}
