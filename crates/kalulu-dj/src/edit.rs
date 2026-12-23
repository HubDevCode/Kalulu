//! Transizioni scelte a mano per una coppia di brani: linee di volume, equalizzazione ed effetti.

use crate::plan::Style;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VolumeCurve {
    /// Dissolvenza morbida a potenza costante.
    #[default]
    Smooth,
    Linear,
    /// Il nuovo sale nella prima metà, il vecchio scende nella seconda.
    InThenOut,
    /// Tutti e due a volume pieno.
    Overlap,
    /// Stacco netto a metà.
    Cut,
    /// Stacco netto alla fine: il nuovo parte di colpo.
    EndCut,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqCurve {
    None,
    /// I bassi passano da un brano all'altro a metà.
    #[default]
    CenterSwap,
    StartSwap,
    EndSwap,
    /// I bassi passano poco alla volta.
    GradualSwap,
    /// Passano prima gli alti, poi i medi, poi i bassi.
    AllBands,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    #[default]
    None,
    /// Il brano che esce perde i bassi e si assottiglia.
    HighPassOut,
    /// Il brano che entra parte ovattato e si apre.
    LowPassIn,
    /// Tutti e due insieme.
    Sweep,
    /// Il brano che esce si ovatta.
    LowPassOut,
    /// Il brano che esce finisce in un'eco a tempo.
    Echo,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Curves {
    pub volume: VolumeCurve,
    pub eq: EqCurve,
    pub effect: Effect,
}

/// Combinazioni pronte. I nomi sono quelli che usano i DJ e gli altri lettori.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Fade,
    Rise,
    Blend,
    Wave,
    Melt,
    Slam,
    Echo,
}

impl Look {
    pub const ALL: [Look; 7] =
        [Look::Fade, Look::Rise, Look::Blend, Look::Wave, Look::Melt, Look::Slam, Look::Echo];

    pub fn curves(self) -> Curves {
        let (volume, eq, effect) = match self {
            Look::Fade => (VolumeCurve::Smooth, EqCurve::None, Effect::None),
            Look::Rise => (VolumeCurve::InThenOut, EqCurve::CenterSwap, Effect::LowPassIn),
            Look::Blend => (VolumeCurve::InThenOut, EqCurve::CenterSwap, Effect::None),
            Look::Wave => (VolumeCurve::Smooth, EqCurve::GradualSwap, Effect::Sweep),
            Look::Melt => (VolumeCurve::Linear, EqCurve::AllBands, Effect::LowPassOut),
            Look::Slam => (VolumeCurve::EndCut, EqCurve::None, Effect::HighPassOut),
            Look::Echo => (VolumeCurve::Cut, EqCurve::None, Effect::Echo),
        };
        Curves { volume, eq, effect }
    }
}

/// La transizione voluta tra due brani precisi.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edit {
    /// Durata in battute da quattro.
    pub bars: u32,
    pub curves: Curves,
    /// Una tecnica intera al posto delle linee: conta solo per `Drop` e `Mashup`.
    pub technique: Option<Style>,
    /// Secondo del brano che esce in cui comincia; `None` lo sceglie il DJ.
    pub start: Option<f64>,
    /// Secondo del brano che entra da cui parte; `None` lo sceglie il DJ.
    pub entry: Option<f64>,
}
