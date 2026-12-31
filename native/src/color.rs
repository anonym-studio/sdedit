//! 端末の色分け。今の版と同じ5色。

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    Blue,
    Green,
    Amber,
    Rose,
    Purple,
}

impl Color {
    pub const ALL: [Self; 5] = [
        Self::Blue,
        Self::Green,
        Self::Amber,
        Self::Rose,
        Self::Purple,
    ];

    pub fn rgb(self) -> u32 {
        match self {
            Self::Blue => 0x60a5fa,
            Self::Green => 0x4ade80,
            Self::Amber => 0xfbbf24,
            Self::Rose => 0xfb7185,
            Self::Purple => 0xc084fc,
        }
    }
}
