//! Quali client usare per un brano e in che ordine: `PlaybackClientCatalog` e
//! `ContentAwareFallbackStrategy` di InnerTubeX, con gli stessi punteggi.

use crate::client::{self, Client};
use crate::health::{Health, Scope};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifecycle {
    Stable,
    Experimental,
    Unreleased,
    Deprecated,
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Automatic,
    /// Solo se chiesto a mano.
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth {
    Unsupported,
    Optional,
    Required,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Direct,
    Sabr,
    Hls,
    /// File unico con audio e video: ultima spiaggia.
    Progressive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    Yes,
    Limited,
    Unknown,
    No,
}

#[derive(Debug, Clone, Copy)]
pub struct Content {
    pub normal: Support,
    pub explicit: Support,
    pub kids: Support,
    pub age_restricted: Support,
    pub live: Support,
    pub uploads: Support,
}

/// Chi sa creare i token di attestazione.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// Token generico di BotGuard.
    BotGuard,
    /// Token legato alla pagina del video.
    Page,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    None,
    Optional,
    Required,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    Video,
    Visitor,
}

#[derive(Debug, Clone, Copy)]
pub struct TokenRule {
    pub need: Need,
    pub binding: Binding,
    pub providers: &'static [TokenKind],
    pub premium_bypass: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebView {
    None,
    Optional,
    Required,
}

#[derive(Debug)]
pub struct Profile {
    pub id: &'static str,
    pub client: Client,
    pub lifecycle: Lifecycle,
    pub selection: Selection,
    pub priority: i32,
    pub auth: Auth,
    pub transports: &'static [Transport],
    pub player_token: TokenRule,
    pub media_token: TokenRule,
    /// La risposta può contenere firme e parametro `n` da decifrare.
    pub cipher: bool,
    pub webview: WebView,
    pub content: Content,
}

const NO_TOKEN: TokenRule = TokenRule {
    need: Need::None,
    binding: Binding::Video,
    providers: &[],
    premium_bypass: false,
};
const ANY: &[TokenKind] = &[TokenKind::BotGuard, TokenKind::Page];
const PAGE: &[TokenKind] = &[TokenKind::Page];
const WEB_MEDIA: TokenRule = TokenRule {
    need: Need::Required,
    binding: Binding::Video,
    providers: ANY,
    premium_bypass: true,
};
const WEB_PLAYER: TokenRule = TokenRule {
    need: Need::Required,
    binding: Binding::Visitor,
    providers: ANY,
    premium_bypass: false,
};
const PAGE_MEDIA: TokenRule = TokenRule {
    need: Need::Required,
    binding: Binding::Video,
    providers: PAGE,
    premium_bypass: false,
};
const PAGE_MEDIA_OPT: TokenRule = TokenRule {
    need: Need::Optional,
    ..PAGE_MEDIA
};
const PAGE_PLAYER: TokenRule = TokenRule {
    binding: Binding::Visitor,
    ..PAGE_MEDIA
};

use Support::{Limited, No, Unknown, Yes};
const DEFAULT: Content = Content {
    normal: Yes,
    explicit: Unknown,
    kids: Unknown,
    age_restricted: Unknown,
    live: Unknown,
    uploads: Unknown,
};
const NORMAL_ONLY: Content = Content {
    normal: Yes,
    explicit: No,
    kids: No,
    age_restricted: No,
    live: No,
    uploads: No,
};
const NORMAL_EXPLICIT: Content = Content {
    explicit: Yes,
    ..NORMAL_ONLY
};
const VR: Content = Content {
    live: Limited,
    ..NORMAL_ONLY
};
const FULL_WEB: Content = Content {
    normal: Yes,
    explicit: Yes,
    kids: Yes,
    age_restricted: Yes,
    live: Yes,
    uploads: Yes,
};
const PROBE_WEB: Content = Content {
    live: Unknown,
    ..FULL_WEB
};
const KIDS_ONLY: Content = Content {
    normal: No,
    kids: Yes,
    ..NORMAL_ONLY
};
const TV_SIMPLY: Content = Content {
    kids: Yes,
    live: Unknown,
    ..NORMAL_ONLY
};

const PLAIN: Profile = Profile {
    id: "",
    client: client::VISIONOS,
    lifecycle: Lifecycle::Experimental,
    selection: Selection::Automatic,
    priority: 0,
    auth: Auth::Unsupported,
    transports: &[Transport::Direct],
    player_token: NO_TOKEN,
    media_token: NO_TOKEN,
    cipher: false,
    webview: WebView::None,
    content: DEFAULT,
};
const WEBLIKE: Profile = Profile {
    cipher: true,
    webview: WebView::Optional,
    auth: Auth::Optional,
    ..PLAIN
};

/// Il client più veloce per l'audio, ma solo con i dati del visitatore.
pub const VISITOR_FIRST: &str = "VISIONOS_0_1";

/// I profili di InnerTubeX ancora utili. Quelli che lì sono segnati rotti o solo storici non ci sono.
pub static CATALOG: &[Profile] = &[
    Profile {
        id: VISITOR_FIRST,
        client: client::VISIONOS_0_1,
        lifecycle: Lifecycle::Deprecated,
        selection: Selection::Manual,
        priority: 100,
        content: NORMAL_EXPLICIT,
        ..PLAIN
    },
    Profile {
        id: "VISIONOS",
        client: client::VISIONOS,
        lifecycle: Lifecycle::Unreleased,
        selection: Selection::Manual,
        priority: 100,
        content: Content {
            explicit: Limited,
            live: Unknown,
            ..NORMAL_ONLY
        },
        ..PLAIN
    },
    Profile {
        id: "ANDROID_VR_1_43_32",
        client: client::ANDROID_VR_1_43,
        lifecycle: Lifecycle::Deprecated,
        selection: Selection::Manual,
        priority: 82,
        content: VR,
        ..PLAIN
    },
    Profile {
        id: "ANDROID_VR_1_61_48",
        client: client::ANDROID_VR_1_61,
        lifecycle: Lifecycle::Deprecated,
        selection: Selection::Manual,
        priority: 64,
        content: Content {
            kids: No,
            live: Limited,
            ..DEFAULT
        },
        ..PLAIN
    },
    Profile {
        id: "ANDROID_VR_1_65_10",
        client: client::ANDROID_VR_1_65,
        lifecycle: Lifecycle::Broken,
        selection: Selection::Manual,
        priority: 40,
        content: VR,
        ..PLAIN
    },
    Profile {
        id: "TVHTML5_SAMSUNG",
        client: client::TV_SAMSUNG,
        selection: Selection::Manual,
        priority: 72,
        cipher: true,
        auth: Auth::Optional,
        content: Content {
            kids: Yes,
            ..DEFAULT
        },
        ..PLAIN
    },
    Profile {
        id: "WEB_REMIX",
        client: client::WEB_REMIX,
        lifecycle: Lifecycle::Stable,
        priority: 70,
        transports: &[Transport::Direct, Transport::Hls],
        media_token: WEB_MEDIA,
        content: FULL_WEB,
        ..WEBLIKE
    },
    Profile {
        id: "WEB_CREATOR",
        client: client::WEB_CREATOR,
        lifecycle: Lifecycle::Stable,
        priority: 55,
        auth: Auth::Required,
        transports: &[Transport::Direct, Transport::Hls],
        media_token: WEB_MEDIA,
        content: FULL_WEB,
        ..WEBLIKE
    },
    Profile {
        id: "TVHTML5_SIMPLY",
        client: client::TV_SIMPLY,
        priority: 42,
        auth: Auth::Unsupported,
        transports: &[Transport::Direct, Transport::Hls],
        player_token: WEB_PLAYER,
        media_token: WEB_MEDIA,
        webview: WebView::Required,
        content: TV_SIMPLY,
        ..WEBLIKE
    },
    Profile {
        id: "VISIONOS_SABR",
        client: client::VISIONOS_SABR,
        lifecycle: Lifecycle::Unreleased,
        transports: &[Transport::Sabr],
        content: NORMAL_EXPLICIT,
        ..PLAIN
    },
    Profile {
        id: "WEB_REMIX_SABR",
        client: client::WEB_REMIX_SABR,
        priority: 52,
        transports: &[Transport::Sabr],
        media_token: PAGE_MEDIA_OPT,
        content: Content {
            kids: Yes,
            age_restricted: Yes,
            uploads: Yes,
            ..DEFAULT
        },
        ..WEBLIKE
    },
    Profile {
        id: "WEB_SABR",
        client: client::WEB_SABR,
        priority: 44,
        transports: &[Transport::Sabr],
        media_token: PAGE_MEDIA,
        webview: WebView::Required,
        content: PROBE_WEB,
        ..WEBLIKE
    },
    Profile {
        id: "TVHTML5_SIMPLY_SABR",
        client: client::TV_SIMPLY_SABR,
        priority: 36,
        auth: Auth::Unsupported,
        transports: &[Transport::Sabr],
        player_token: PAGE_PLAYER,
        media_token: PAGE_MEDIA,
        webview: WebView::Required,
        content: TV_SIMPLY,
        ..WEBLIKE
    },
    Profile {
        id: "MWEB",
        client: client::MWEB,
        selection: Selection::Manual,
        priority: 38,
        transports: &[Transport::Direct, Transport::Hls],
        media_token: PAGE_MEDIA,
        content: PROBE_WEB,
        ..WEBLIKE
    },
    Profile {
        id: "MWEB_SABR",
        client: client::MWEB_SABR,
        selection: Selection::Manual,
        priority: 32,
        transports: &[Transport::Sabr],
        media_token: PAGE_MEDIA,
        webview: WebView::Required,
        content: PROBE_WEB,
        ..WEBLIKE
    },
    Profile {
        id: "WEB_SAFARI_SABR",
        client: client::WEB_SAFARI_SABR,
        selection: Selection::Manual,
        priority: 28,
        transports: &[Transport::Sabr],
        media_token: PAGE_MEDIA,
        webview: WebView::Required,
        content: PROBE_WEB,
        ..WEBLIKE
    },
    Profile {
        id: "WEB_KIDS",
        client: client::WEB_KIDS,
        priority: 55,
        auth: Auth::Unsupported,
        content: KIDS_ONLY,
        ..WEBLIKE
    },
    Profile {
        id: "ANDROID_KIDS",
        client: client::ANDROID_KIDS,
        priority: 60,
        content: KIDS_ONLY,
        ..PLAIN
    },
    Profile {
        id: "IOS_PRODUCER",
        client: client::IOS_PRODUCER,
        transports: &[Transport::Progressive],
        content: Content {
            explicit: Yes,
            kids: Yes,
            live: No,
            ..DEFAULT
        },
        ..PLAIN
    },
];

pub fn find(id: &str) -> Option<&'static Profile> {
    CATALOG.iter().find(|p| p.id == id)
}

/// Quello che si sa del brano prima di chiederlo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Hints {
    pub explicit: bool,
    pub kids: bool,
    pub age_restricted: bool,
    pub live: bool,
    pub uploaded: bool,
    pub premium: bool,
    pub no_sabr: bool,
    /// Prima i client SABR, come l'opzione omonima di Meld.
    pub sabr_first: bool,
    /// Usa solo questo profilo.
    pub force: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Request {
    pub hints: Hints,
    pub authenticated: bool,
    pub visitor: bool,
    pub tokens: Vec<TokenKind>,
    /// Profili da saltare: `ID`, `ID__po` (con token) o `ID__nopo` (senza).
    pub excluded: HashSet<String>,
    pub high_quality: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Candidate {
    pub profile: &'static Profile,
    pub score: i32,
}

/// Sotto questa correzione un client che sbaglia spesso va in fondo.
const DEMOTION: i32 = -50;

/// I client da provare per un brano, dal migliore.
pub fn select(request: &Request, health: &Health) -> Vec<Candidate> {
    if let Some(id) = &request.hints.force {
        return find(id)
            .filter(|p| !p.excluded(request))
            .map(|profile| Candidate {
                profile,
                score: i32::MAX,
            })
            .into_iter()
            .collect();
    }
    let mut found: Vec<(i32, i32, Candidate)> = CATALOG
        .iter()
        .filter(|p| {
            p.selection == Selection::Automatic || (p.id == VISITOR_FIRST && request.visitor)
        })
        .filter(|p| !p.excluded(request) && !p.rejected(request))
        .map(|profile| {
            let adjustment =
                health.adjustment(profile.id, Scope::of(&request.hints, request.authenticated));
            let score = profile.score(request) + adjustment;
            let group = if request.hints.sabr_first {
                match () {
                    _ if profile.client.sabr => 0,
                    _ if profile.progressive_only() => 2,
                    _ => 1,
                }
            } else {
                match () {
                    _ if adjustment <= DEMOTION => 4,
                    _ if profile.progressive_only() => 3,
                    _ if profile.client.sabr => 2,
                    _ if request.hints.kids
                        && matches!(profile.client.name, "ANDROID_KIDS" | "WEB_KIDS") =>
                    {
                        0
                    }
                    _ => 1,
                }
            };
            let premium = request.authenticated
                && request.hints.premium
                && request.high_quality
                && !request.hints.kids;
            let anonymous_last = i32::from(premium && profile.auth == Auth::Unsupported);
            (group, anonymous_last, Candidate { profile, score })
        })
        .collect();
    found.sort_by_key(|(group, anonymous, c)| (*group, *anonymous, -c.score, c.profile.id));
    found.into_iter().map(|(.., c)| c).collect()
}

impl TokenRule {
    pub fn available(&self, tokens: &[TokenKind]) -> bool {
        self.need != Need::None && self.providers.iter().any(|p| tokens.contains(p))
    }

    pub fn required(&self, premium: bool) -> bool {
        self.need == Need::Required && !(premium && self.premium_bypass)
    }
}

impl Profile {
    pub fn progressive_only(&self) -> bool {
        self.transports == [Transport::Progressive]
    }

    /// Un account Premium scarica senza token, se il client accetta l'account.
    pub fn premium(&self, request: &Request) -> bool {
        request.hints.premium && request.authenticated && self.client.login
    }

    fn support(&self, hints: &Hints) -> Support {
        let c = &self.content;
        let wanted = [
            (hints.uploaded, c.uploads),
            (hints.live, c.live),
            (hints.age_restricted, c.age_restricted),
            (hints.kids, c.kids),
            (hints.explicit, c.explicit),
        ];
        if wanted
            .iter()
            .any(|(asked, support)| *asked && *support == No)
        {
            return No;
        }
        wanted
            .iter()
            .find(|(asked, _)| *asked)
            .map_or(c.normal, |(_, support)| *support)
    }

    fn excluded(&self, request: &Request) -> bool {
        let has = |suffix: &str| request.excluded.contains(&format!("{}{suffix}", self.id));
        if has("") || request.excluded.contains(self.client.name) {
            return true;
        }
        let premium = self.premium(request);
        let rules = [&self.player_token, &self.media_token];
        let can = rules.iter().any(|r| r.available(&request.tokens));
        let must = rules.iter().any(|r| r.required(premium));
        let (without, with) = (has("__nopo"), has("__po"));
        (without && with) || (!can && without) || (must && with)
    }

    fn rejected(&self, request: &Request) -> bool {
        let hints = &request.hints;
        let support = self.support(hints);
        let premium = self.premium(request);
        self.lifecycle == Lifecycle::Broken
            || (self.auth == Auth::Required && !request.authenticated)
            || (hints.uploaded && !request.authenticated)
            || support == No
            || (self.id == VISITOR_FIRST && support != Yes)
            || (hints.no_sabr && self.transports == [Transport::Sabr])
            || [&self.player_token, &self.media_token]
                .iter()
                .any(|r| r.required(premium) && !r.available(&request.tokens))
    }

    fn score(&self, request: &Request) -> i32 {
        let hints = &request.hints;
        let mut score = self.priority;
        score += match self.support(hints) {
            Yes => 25,
            Limited => -12,
            Unknown => -4,
            No => 0,
        };
        score += match self.id {
            "VISIONOS_SABR" => 80,
            "WEB_REMIX_SABR" => 30,
            _ => 0,
        };
        if (hints.explicit || hints.kids || hints.age_restricted || hints.uploaded)
            && self.auth == Auth::Optional
        {
            score += if request.authenticated { 18 } else { -18 };
        }
        if self.auth == Auth::Required {
            score += 8;
        }
        if hints.sabr_first {
            score += if self.client.sabr { 30 } else { -30 };
        } else if self.transports.contains(&Transport::Direct) {
            score += 10;
        }
        score += match self.lifecycle {
            Lifecycle::Stable => 0,
            Lifecycle::Experimental => -10,
            Lifecycle::Unreleased => -5,
            Lifecycle::Deprecated => -20,
            Lifecycle::Broken => -100,
        };
        for rule in [&self.player_token, &self.media_token] {
            score -= match rule.need {
                Need::None => 0,
                Need::Optional => 4,
                Need::Required => 12,
            };
        }
        if self.cipher {
            score -= 7;
        }
        score
            - match self.webview {
                WebView::None => 0,
                WebView::Optional => 2,
                WebView::Required => 8,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::Failure;

    fn signed_in(hints: Hints) -> Request {
        Request {
            hints,
            authenticated: true,
            tokens: ANY.to_vec(),
            ..Default::default()
        }
    }

    fn ids(request: &Request) -> Vec<&'static str> {
        select(request, &Health::default())
            .iter()
            .map(|c| c.profile.id)
            .collect()
    }

    #[test]
    fn il_file_unico_e_sempre_ultimo() {
        for hints in [
            Hints::default(),
            Hints {
                kids: true,
                ..Default::default()
            },
        ] {
            let found = ids(&Request {
                hints,
                tokens: ANY.to_vec(),
                ..Default::default()
            });
            assert_eq!(found.last(), Some(&"IOS_PRODUCER"));
            assert!(found.iter().any(|id| id.ends_with("_SABR")));
        }
        assert!(
            !ids(&signed_in(Hints {
                live: true,
                ..Default::default()
            }))
            .contains(&"IOS_PRODUCER")
        );
    }

    #[test]
    fn i_client_diretti_vengono_prima_di_sabr() {
        let request = signed_in(Hints::default());
        let found = select(&request, &Health::default());
        assert_eq!(found[0].profile.id, "WEB_REMIX");
        let first = found.iter().position(|c| c.profile.client.sabr).unwrap();
        assert!(
            found[first..]
                .iter()
                .all(|c| c.profile.client.sabr || c.profile.progressive_only())
        );
        let sabr = ids(&signed_in(Hints {
            sabr_first: true,
            ..Default::default()
        }));
        assert_eq!(sabr[0], "VISIONOS_SABR");
    }

    #[test]
    fn senza_token_restano_solo_i_client_che_non_li_vogliono() {
        let request = Request {
            visitor: true,
            ..Default::default()
        };
        assert_eq!(
            ids(&request),
            [
                "VISIONOS_0_1",
                "VISIONOS_SABR",
                "WEB_REMIX_SABR",
                "IOS_PRODUCER"
            ]
        );
        let only_botguard = Request {
            tokens: vec![TokenKind::BotGuard],
            ..signed_in(Hints::default())
        };
        assert!(!ids(&only_botguard).contains(&"WEB_SABR"));
    }

    #[test]
    fn premium_salta_il_token_solo_con_account() {
        let premium = Hints {
            premium: true,
            ..Default::default()
        };
        let signed = Request {
            hints: premium.clone(),
            authenticated: true,
            high_quality: true,
            ..Default::default()
        };
        assert_eq!(ids(&signed)[0], "WEB_REMIX");
        let out = Request {
            hints: premium,
            ..Default::default()
        };
        assert_eq!(ids(&out)[0], "VISIONOS_SABR");
    }

    #[test]
    fn per_i_bambini_prima_i_client_dedicati() {
        let found = ids(&signed_in(Hints {
            kids: true,
            ..Default::default()
        }));
        assert_eq!(found[..2], ["ANDROID_KIDS", "WEB_KIDS"]);
    }

    #[test]
    fn il_client_del_visitatore_solo_per_brani_normali_ed_espliciti() {
        let with = |hints| {
            ids(&Request {
                visitor: true,
                ..signed_in(hints)
            })
        };
        assert_eq!(with(Hints::default())[0], VISITOR_FIRST);
        assert_eq!(
            with(Hints {
                explicit: true,
                ..Default::default()
            })[0],
            VISITOR_FIRST
        );
        assert!(!ids(&signed_in(Hints::default())).contains(&VISITOR_FIRST));
        for hints in [
            Hints {
                kids: true,
                ..Default::default()
            },
            Hints {
                age_restricted: true,
                ..Default::default()
            },
            Hints {
                live: true,
                ..Default::default()
            },
            Hints {
                uploaded: true,
                ..Default::default()
            },
        ] {
            assert!(!with(hints).contains(&VISITOR_FIRST));
        }
    }

    #[test]
    fn la_scelta_a_mano_non_ripiega_mai() {
        let force = |id: &str| Hints {
            force: Some(id.into()),
            ..Default::default()
        };
        assert_eq!(ids(&signed_in(force("WEB_SABR"))), ["WEB_SABR"]);
        assert!(ids(&signed_in(force("sconosciuto"))).is_empty());
        for id in ["VISIONOS_SABR", "VISIONOS_SABR__nopo", "VISIONOS"] {
            let request = Request {
                excluded: [id.to_string()].into(),
                ..signed_in(force("VISIONOS_SABR"))
            };
            assert!(ids(&request).is_empty(), "{id}");
        }
    }

    #[test]
    fn i_profili_esclusi_e_malati_si_spostano() {
        let mut request = signed_in(Hints::default());
        request.excluded.insert("VISIONOS_SABR__nopo".into());
        assert!(!ids(&request).contains(&"VISIONOS_SABR"));
        let health = Health::default();
        health.failure("WEB_REMIX", Failure::Forbidden, None);
        let found = select(&signed_in(Hints::default()), &health);
        assert_eq!(found.last().unwrap().profile.id, "WEB_REMIX");
    }

    #[test]
    fn ogni_profilo_e_unico() {
        let unique: HashSet<_> = CATALOG.iter().map(|p| p.id).collect();
        assert_eq!(unique.len(), CATALOG.len());
    }
}
