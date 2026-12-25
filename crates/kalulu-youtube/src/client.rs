use crate::Locale;
use serde_json::{Value, json};

pub const WEB_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";
const TV_AGENT: &str = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/25.lts.30.1034943-gold (unlike Gecko), Unknown_TV_Unknown_0/Unknown (Unknown, Unknown)";

/// Un'app di YouTube per cui Kalulu si presenta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub name: &'static str,
    pub version: &'static str,
    pub number: u32,
    pub user_agent: &'static str,
    pub os: &'static str,
    pub os_version: &'static str,
    pub make: &'static str,
    pub model: &'static str,
    pub android_sdk: &'static str,
    pub platform: &'static str,
    /// L'app accetta i cookie di un account.
    pub login: bool,
    /// Vuole il numero di versione del player web nella richiesta.
    pub timestamp: bool,
    /// Finge di stare dentro una pagina altrui.
    pub embedded: bool,
    pub agent_in_context: bool,
    pub sabr: bool,
    /// Usa music.youtube.com invece di www.youtube.com.
    pub music_endpoint: bool,
    /// Lo stato "non riproducibile" della risposta non conta: i formati ci sono lo stesso.
    pub skip_validation: bool,
}

const BASE: Client = Client {
    name: "",
    version: "",
    number: 0,
    user_agent: WEB_AGENT,
    os: "",
    os_version: "",
    make: "",
    model: "",
    android_sdk: "",
    platform: "",
    login: false,
    timestamp: false,
    embedded: false,
    agent_in_context: false,
    sabr: false,
    music_endpoint: false,
    skip_validation: false,
};

/// Nessuna app: per scaricare un file da un indirizzo qualunque.
pub(crate) const PLAIN: Client = Client { name: "PLAIN", ..BASE };

const fn sabr(client: Client) -> Client {
    Client {
        sabr: true,
        ..client
    }
}

/// Il client principale: serve anche per ricerca, home e libreria.
pub const WEB_REMIX: Client = Client {
    name: "WEB_REMIX",
    version: "1.20260707.12.00",
    number: 67,
    login: true,
    timestamp: true,
    ..BASE
};
pub const WEB_CREATOR: Client = Client {
    name: "WEB_CREATOR",
    version: "1.20260708.06.00",
    number: 62,
    login: true,
    timestamp: true,
    ..BASE
};
pub const WEB: Client = Client {
    name: "WEB",
    version: "2.20260708.00.00",
    number: 1,
    login: true,
    timestamp: true,
    ..BASE
};
pub const VISIONOS: Client = Client {
    name: "VISIONOS",
    version: "1.02",
    number: 101,
    user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
    os: "visionOS",
    os_version: "26.5.23O471",
    make: "Apple",
    model: "RealityDevice17,1",
    music_endpoint: true,
    ..BASE
};
pub const VISIONOS_0_1: Client = Client {
    name: "VISIONOS",
    version: "0.1",
    number: 101,
    user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_6) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15",
    os: "VISION_OS",
    os_version: "1.3",
    make: "Apple",
    model: "RealityDevice14,1",
    platform: "MOBILE",
    music_endpoint: true,
    skip_validation: true,
    ..BASE
};
pub const ANDROID_VR_1_65: Client = Client {
    name: "ANDROID_VR",
    version: "1.65.10",
    number: 28,
    user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
    os: "Android",
    os_version: "12L",
    make: "Oculus",
    model: "Quest 3",
    android_sdk: "32",
    agent_in_context: true,
    music_endpoint: true,
    ..BASE
};
pub const ANDROID_VR_1_61: Client = Client {
    version: "1.61.48",
    user_agent: "com.google.android.apps.youtube.vr.oculus/1.61.48 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; Cronet/132.0.6808.3)",
    os_version: "12",
    ..ANDROID_VR_1_65
};
pub const ANDROID_VR_1_43: Client = Client {
    version: "1.43.32",
    user_agent: "com.google.android.apps.youtube.vr.oculus/1.43.32 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; Cronet/107.0.5284.2)",
    os_version: "12",
    ..ANDROID_VR_1_65
};
pub const TV_SIMPLY: Client = Client {
    name: "TVHTML5_SIMPLY",
    version: "1.0",
    number: 75,
    user_agent: TV_AGENT,
    timestamp: true,
    music_endpoint: true,
    ..BASE
};
pub const TV_SAMSUNG: Client = Client {
    name: "TVHTML5",
    version: "5.20260707",
    number: 7,
    user_agent: "Mozilla/5.0 (SMART-TV; Linux; Tizen 2.4.0) AppleWebKit/538.1 (KHTML, like Gecko) Version/2.4.0 TV Safari/538.1",
    os: "Tizen",
    os_version: "2.4.0",
    make: "Samsung",
    model: "UKS9800",
    login: true,
    timestamp: true,
    agent_in_context: true,
    ..BASE
};
pub const MWEB: Client = Client {
    name: "MWEB",
    version: "2.20260708.05.00",
    number: 2,
    user_agent: "Mozilla/5.0 (iPad; CPU OS 16_7_10 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/16.6 Mobile/15E148 Safari/604.1,gzip(gfe)",
    login: true,
    timestamp: true,
    agent_in_context: true,
    ..BASE
};
pub const WEB_SAFARI: Client = Client {
    user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/15.5 Safari/605.1.15,gzip(gfe)",
    ..WEB
};
pub const WEB_KIDS: Client = Client {
    name: "WEB_KIDS",
    version: "2.20260205.00.00",
    number: 76,
    timestamp: true,
    ..BASE
};
pub const ANDROID_KIDS: Client = Client {
    name: "ANDROID_KIDS",
    version: "7.36.1",
    number: 18,
    user_agent: "com.google.android.apps.youtube.kids/7.36.1 (Linux; U; Android 11) gzip",
    os: "Android",
    os_version: "11",
    android_sdk: "30",
    ..BASE
};
pub const IOS_PRODUCER: Client = Client {
    name: "IOS_PRODUCER",
    version: "0.10",
    number: 92,
    user_agent: "com.google.ios.youtubeproducer/0.10 (iPhone16,2; U; CPU iOS 18_6_2 like Mac OS X;)",
    os: "iPhone",
    os_version: "18.6.2.22G100",
    make: "Apple",
    model: "iPhone16,2",
    ..BASE
};
/// Elenca i sottotitoli anche senza account.
pub const IOS: Client = Client {
    name: "IOS",
    version: "21.26.4",
    number: 5,
    user_agent: "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
    os: "iPhone",
    os_version: "18.3.2.22D82",
    make: "Apple",
    model: "iPhone16,2",
    agent_in_context: true,
    ..BASE
};
/// L'unico che riceve i testi con i tempi e l'etichetta dei brani fatti con l'AI.
pub const ANDROID_MUSIC: Client = Client {
    name: "ANDROID_MUSIC",
    version: "8.25.52",
    number: 21,
    user_agent: "com.google.android.apps.youtube.music/8.25.52 (Linux; U; Android 14) gzip",
    os: "Android",
    os_version: "14",
    android_sdk: "34",
    music_endpoint: true,
    ..BASE
};
pub const VISIONOS_SABR: Client = sabr(VISIONOS);
pub const WEB_REMIX_SABR: Client = sabr(WEB_REMIX);
pub const WEB_SABR: Client = sabr(WEB);
pub const TV_SIMPLY_SABR: Client = sabr(TV_SIMPLY);
pub const MWEB_SABR: Client = sabr(MWEB);
pub const WEB_SAFARI_SABR: Client = sabr(WEB_SAFARI);

impl Client {
    pub fn origin(&self) -> &'static str {
        match self.name {
            "WEB_REMIX" => "https://music.youtube.com",
            "MWEB" => "https://m.youtube.com",
            "WEB_CREATOR" => "https://studio.youtube.com",
            _ if self.music_endpoint => "https://music.youtube.com",
            _ => "https://www.youtube.com",
        }
    }

    pub(crate) fn context(
        &self,
        locale: &Locale,
        visitor: Option<&str>,
        delegated: Option<&str>,
    ) -> Value {
        let mut client = json!({ "clientName": self.name, "clientVersion": self.version });
        let fields = [
            ("osName", self.os),
            ("osVersion", self.os_version),
            ("deviceMake", self.make),
            ("deviceModel", self.model),
            ("androidSdkVersion", self.android_sdk),
            ("platform", self.platform),
            (
                "userAgent",
                if self.agent_in_context {
                    self.user_agent
                } else {
                    ""
                },
            ),
            ("gl", &locale.country),
            ("hl", &locale.language),
            ("visitorData", visitor.unwrap_or_default()),
        ];
        for (key, value) in fields {
            if !value.is_empty() {
                client[key] = value.into();
            }
        }
        let mut context = json!({ "client": client, "user": {}, "request": { "useSsl": true } });
        if let Some(id) = delegated.filter(|_| self.login) {
            context["user"]["onBehalfOfUser"] = id.into();
        }
        if self.embedded {
            context["thirdParty"] = json!({ "embedUrl": "https://www.reddit.com/" });
        }
        context
    }

    /// Le intestazioni con cui si chiede l'audio a googlevideo.com.
    pub(crate) fn media_headers(&self) -> Vec<(&'static str, &'static str)> {
        if matches!(self.name, "ANDROID_VR" | "VISIONOS" | "TVHTML5_SIMPLY") {
            return Vec::new();
        }
        let mut headers = vec![("User-Agent", self.user_agent), ("Accept", "*/*")];
        if matches!(
            self.name,
            "WEB_REMIX" | "MWEB" | "WEB_CREATOR" | "WEB" | "WEB_EMBEDDED_PLAYER"
        ) {
            headers.push(("Origin", self.origin()));
            headers.push((
                "Referer",
                match self.name {
                    "WEB_REMIX" => "https://music.youtube.com/",
                    "MWEB" => "https://m.youtube.com/",
                    "WEB_CREATOR" => "https://studio.youtube.com/",
                    _ => "https://www.youtube.com/",
                },
            ));
        }
        headers
    }
}
