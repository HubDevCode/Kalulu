//! Quello che una pagina di accesso manda a Kalulu, uguale per WebKit e per WebView2.

use std::io::Write;

/// Le finestre che il sito vorrebbe aprire restano in questa, e ciò che si copia arriva a Kalulu:
/// senza finestra gli appunti non funzionano.
pub(crate) const SAME_WINDOW: &str = "window.open = function(url) { if (typeof url === 'string' && url) window.location.assign(url); return window; };
document.addEventListener('click', function(e) { var a = e.target.closest && e.target.closest('a[target=_blank]'); if (a && a.href) { e.preventDefault(); window.location.assign(a.href); } }, true);
(function() {
  var tell = function(text) { if (text) window.webkit.messageHandlers.kalulu.postMessage(String(text)); };
  if (navigator.clipboard) navigator.clipboard.writeText = function(text) { tell(text); return Promise.resolve(); };
  document.addEventListener('copy', function() {
    var field = document.activeElement, chosen = String(window.getSelection());
    if (field && field.type !== 'password' && typeof field.selectionStart === 'number') chosen = field.value.slice(field.selectionStart, field.selectionEnd) || chosen;
    tell(chosen);
  }, true);
})();";

pub(crate) const FRAME: u8 = b'F';
pub(crate) const PLACE_AT: u8 = b'P';
pub(crate) const COOKIE: u8 = b'C';
pub(crate) const COPIED: u8 = b'T';
pub(crate) const RETURNED: u8 = b'R';
/// L'indirizzo a cui Discord rimanda: nessun sito lo apre, è un messaggio per Kalulu.
pub(crate) const RETURN: &str = "kalulu-auth://";

/// Un messaggio per Kalulu: che cos'è, quanto è lungo, i suoi pezzi.
pub(crate) fn tell(kind: u8, parts: &[&[u8]]) {
    let length = parts.iter().map(|p| p.len()).sum::<usize>() as u32;
    let mut out = std::io::stdout().lock();
    let sent = out.write_all(&[kind]).and_then(|()| out.write_all(&length.to_le_bytes()));
    if sent.and_then(|()| parts.iter().try_for_each(|p| out.write_all(p))).and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

/// La riga dei cookie, se tra loro c'è quello che prova l'accesso.
pub(crate) fn proven(found: &[(String, String)], proof: &[&str]) -> Option<String> {
    let entered = found.iter().any(|(name, value)| proof.contains(&name.as_str()) && !value.is_empty());
    entered.then(|| found.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::{GOOGLE, SPOTIFY};

    #[test]
    fn only_a_proven_login_counts() {
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(proven(&[pair("VISITOR", "x")], GOOGLE.proof), None);
        assert_eq!(proven(&[pair("sp_t", "1"), pair("sp_dc", "")], SPOTIFY.proof), None);
        assert_eq!(proven(&[pair("sp_t", "1"), pair("sp_dc", "abc")], SPOTIFY.proof).unwrap(), "sp_t=1; sp_dc=abc");
    }
}
