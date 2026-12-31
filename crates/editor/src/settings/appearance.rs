use serde::{Deserialize, Serialize};

tools::choice! {
    /// Which colours the page has.
    #[derive(Default, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum Appearance {
        /// Light or dark, as everything else on the device.
        #[default]
        System = "system", "Like the device";
        /// Dark letters on white.
        Light = "light", "Light";
        /// White letters on black.
        Dark = "dark", "Dark";
        /// The colours of the theme with this name.
        Dracula = "dracula", "Dracula";
    }
}
