//! I font scelti da chi usa l'app: restano nella sua cartella e si caricano all'avvio.

use kalulu_lang::tr;
use sha2::{Digest, Sha256};
use slint::fontique_012::{fontique, shared_collection};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Download {
    pub name: &'static str,
    /// Indirizzo e impronta di ogni file: gli stessi di Meld.
    files: [(&'static str, &'static str); 2],
}

pub const DOWNLOADS: [Download; 2] = [
    Download {
        name: "Inter",
        files: [
            ("https://fonts.gstatic.com/s/inter/v20/UcCO3FwrK3iLTeHuS_nVMrMxCp50SjIw2boKoduKmMEVuLyfMZg.ttf", "1b08e7fc267a5c7e1d614100f604b83e7e8a0be241f0f288faa2b3ac93a683ba"),
            ("https://fonts.gstatic.com/s/inter/v20/UcCO3FwrK3iLTeHuS_nVMrMxCp50SjIw2boKoduKmMEVuFuYMZg.ttf", "b37284b5701b6b168dfc770aa1a4ac492106422fd3ba76bc7641e37434e8019c"),
        ],
    },
    Download {
        name: "Google Sans",
        files: [
            ("https://fonts.gstatic.com/s/googlesans/v70/4Ua_rENHsxJlGDuGo1OIlJfC6l_24rlCK1Yo_Iqcsih3SAyH6cAwhX9RFD48TE63OOYKtrwEIKlirS7iEw.ttf", "8a5485b127f97b9a196cda5252e075e63aff8cb35c0bff65fd0c90fe1e24a14c"),
            ("https://fonts.gstatic.com/s/googlesans/v70/4Ua_rENHsxJlGDuGo1OIlJfC6l_24rlCK1Yo_Iqcsih3SAyH6cAwhX9RFD48TE63OOYKtrzjJ6lirS7iEw.ttf", "366109a647b0f2612805a291132c3d49b7c90792b7461055de8d5b468d71d900"),
        ],
    },
];
/// Un font più grande di così non è un font.
const MAX_BYTES: u64 = 40 << 20;

pub(crate) fn folder() -> PathBuf {
    crate::engine::data_folder().join("font")
}

/// Come disegnare i caratteri cinesi: ogni paese ha le sue forme, e un font ne ha una sola. Il semplificato, se il
/// sistema non è in una lingua che ne usa altre.
fn han_language(system: &str) -> &'static str {
    let tag = system.split(['.', '@']).next().unwrap_or_default().replace('_', "-").to_lowercase();
    let mut parts = tag.split('-');
    match parts.next() {
        Some("ja") => "ja",
        Some("ko") => "ko",
        Some("zh") => {
            let rest: Vec<&str> = parts.collect();
            if rest.contains(&"hk") {
                "zh-HK"
            } else if rest.contains(&"mo") {
                "zh-MO"
            } else if rest.contains(&"tw") || rest.contains(&"hant") {
                "zh-TW"
            } else {
                "zh-CN"
            }
        }
        _ => "zh-CN",
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) fn system_language() -> String {
    let system = kalulu_youtube::Locale::system();
    format!("{}-{}", system.language, system.country)
}

#[cfg(target_os = "android")]
pub(crate) fn system_language() -> String {
    kalulu_phone::ask("language", "")
}

/// Le famiglie di Android per una lingua. Fontique le cerca col nome PostScript, che in `fonts.xml` è spesso lo stesso
/// per tutte le lingue, e senza lingua prende sempre il tradizionale: qui contano il file e il posto che ha dentro.
#[cfg(any(target_os = "android", test))]
fn android_files(xml: &str, language: &str) -> Vec<(String, u32)> {
    let wanted = match language {
        "ja" | "ko" => language,
        "zh-CN" => "zh-Hans",
        _ => "zh-Hant",
    };
    let Ok(all) = roxmltree::Document::parse(xml) else { return Vec::new() };
    all.descendants()
        .filter(|n| n.has_tag_name("family") && n.attribute("lang").is_some_and(|l| l.split([',', ' ']).any(|l| l == wanted)))
        .flat_map(|family| family.children().filter(|n| n.has_tag_name("font") && n.attribute("fallbackFor").is_none()))
        .filter_map(|font| Some((font.text()?.trim().to_owned(), font.attribute("index").and_then(|i| i.parse().ok()).unwrap_or(0))))
        .collect()
}

#[cfg(target_os = "android")]
fn han_families(collection: &mut fontique::Collection, language: &str) -> Vec<fontique::FamilyId> {
    let files = android_files(&std::fs::read_to_string("/system/etc/fonts.xml").unwrap_or_default(), language);
    let ids: Vec<_> = collection.family_ids().collect();
    let listed = ids.into_iter().filter(|id| {
        collection.family(*id).is_some_and(|family| {
            family.fonts().iter().any(|font| {
                let fontique::SourceKind::Path(path) = font.source().kind() else { return false };
                files.iter().any(|(name, index)| path.file_name().is_some_and(|f| f == name.as_str()) && font.index() == *index)
            })
        })
    });
    let mut found: Vec<_> = listed.collect();
    let noto = match language {
        "ja" => "Noto Sans CJK JP",
        "ko" => "Noto Sans CJK KR",
        "zh-CN" => "Noto Sans CJK SC",
        "zh-HK" | "zh-MO" => "Noto Sans CJK HK",
        _ => "Noto Sans CJK TC",
    };
    found.extend(collection.family_id(noto));
    found
}

#[cfg(not(target_os = "android"))]
fn han_families(collection: &mut fontique::Collection, language: &str) -> Vec<fontique::FamilyId> {
    collection.fallback_families((fontique::Script::from_bytes(*b"Hani"), language)).collect()
}

/// Sceglie il font dei caratteri cinesi. Quello che c'era resta in fondo, per ciò che manca al primo.
fn choose_han() {
    let mut collection = shared_collection();
    let hani = fontique::FallbackKey::new(fontique::Script::from_bytes(*b"Hani"), None);
    let mut families = han_families(&mut collection, han_language(&system_language()));
    for old in collection.fallback_families(hani).collect::<Vec<_>>() {
        if !families.contains(&old) {
            families.push(old);
        }
    }
    collection.set_fallbacks(hani, families.into_iter());
}

/// Carica i font già scelti e dice come si chiamano.
pub fn load() -> Vec<String> {
    choose_han();
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.sort();
    let mut names: Vec<String> = files.iter().flat_map(|f| register(f)).collect();
    names.sort();
    names.dedup();
    names
}

/// Rende il font usabile dall'interfaccia. Va chiamata dal thread della grafica.
pub fn register(file: &Path) -> Vec<String> {
    let Ok(data) = std::fs::read(file) else { return Vec::new() };
    let mut collection = shared_collection();
    let found = collection.register_fonts(fontique::Blob::new(Arc::new(data)), None);
    found.iter().filter_map(|(id, _)| collection.family_name(*id).map(str::to_owned)).collect()
}

fn keep(name: &str, data: &[u8]) -> Result<PathBuf, String> {
    let path = folder().join(name);
    std::fs::create_dir_all(folder()).and_then(|()| std::fs::write(&path, data)).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn import(path: &Path) -> Result<PathBuf, String> {
    let size = path.metadata().map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(tr("the file is too large").into());
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    keep(&name, &std::fs::read(path).map_err(|e| e.to_string())?)
}

pub fn download(font: &Download) -> Result<Vec<PathBuf>, String> {
    let get = |(url, print): &(&str, &str)| -> Result<PathBuf, String> {
        let mut answer = ureq::get(*url).call().map_err(|e| e.to_string())?;
        let data = answer.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|e| e.to_string())?;
        let found: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        if found != *print {
            return Err(tr("the downloaded file isn't the expected one").into());
        }
        keep(&format!("{}-{}.ttf", font.name, &print[..8]), &data)
    };
    font.files.iter().map(get).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplified_unless_the_system_says_otherwise() {
        for (system, han) in [("it-IT", "zh-CN"), ("", "zh-CN"), ("zh-Hans-CN", "zh-CN"), ("zh_CN.UTF-8", "zh-CN"), ("zh-Hant-TW", "zh-TW"), ("zh-TW", "zh-TW"), ("zh-Hant-HK", "zh-HK"), ("ja-JP", "ja")] {
            assert_eq!(han_language(system), han, "{system}");
        }
    }

    #[test]
    fn android_tells_the_two_chinese_apart() {
        // Come sui telefoni veri: stesso nome PostScript per tutti, e una voce vecchia lasciata in un commento.
        let xml = r#"<familyset>
            <!-- <family lang="zh-Hans"><font index="2">Vecchio.otc</font></family> -->
            <family lang="zh-Hans">
                <font weight="400" index="2" postScriptName="NotoSansCJKjp-Regular">
                    NotoSansCJK-Regular.ttc
                </font>
                <font weight="400" index="2" fallbackFor="serif">NotoSerifCJK-Regular.ttc</font>
            </family>
            <family lang="zh-Hant,zh-Bopo"><font weight="400" postScriptName="Big5">SysSans-Hant-Regular.ttf<axis tag="wght" stylevalue="550"/></font></family>
        </familyset>"#;
        assert_eq!(android_files(xml, "zh-CN"), [("NotoSansCJK-Regular.ttc".to_owned(), 2)]);
        assert_eq!(android_files(xml, "zh-TW"), [("SysSans-Hant-Regular.ttf".to_owned(), 0)]);
    }
}
