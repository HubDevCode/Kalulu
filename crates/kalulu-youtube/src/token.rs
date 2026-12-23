//! Token di attestazione (PO token): li crea una pagina di YouTube in una WebView nascosta.
//! Qui c'è solo il contratto; chi li crea sta in `kalulu-token`.

use crate::catalog::TokenKind;

/// `player` è legato al visitatore e va nella richiesta del brano; `media` è legato al video e va nell'audio.
#[derive(Clone, PartialEq, Eq)]
pub struct Tokens {
    pub player: String,
    pub media: String,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Tokens(…)")
    }
}

pub trait TokenProvider: Send + Sync {
    /// Che tipi di token sa dare adesso. Vuoto se non è disponibile.
    fn kinds(&self) -> Vec<TokenKind>;

    /// Può metterci qualche secondo.
    fn mint(&self, video_id: &str, visitor: &str) -> Result<Tokens, String>;

    /// YouTube ha rifiutato un token: quelli in memoria non valgono più.
    fn invalidate(&self) {}
}
