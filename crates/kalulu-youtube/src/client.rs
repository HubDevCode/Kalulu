use serde_json::{Value, json};

pub(crate) const WEB_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";

/// Un'app di YouTube per cui Kalulu si presenta.
#[derive(Debug)]
pub struct Client {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub number: &'static str,
    pub user_agent: &'static str,
    /// Sistema, versione, marca, modello.
    device: [&'static str; 4],
    android_sdk: Option<&'static str>,
}

/// I client diretti e senza account di InnerTubeX, dal più affidabile.
pub static CLIENTS: &[Client] = &[
    Client {
        id: "VISIONOS",
        name: "VISIONOS",
        version: "1.02",
        number: "101",
        user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
        device: ["visionOS", "26.5.23O471", "Apple", "RealityDevice17,1"],
        android_sdk: None,
    },
    Client {
        id: "ANDROID_VR_1_43_32",
        name: "ANDROID_VR",
        version: "1.43.32",
        number: "28",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.43.32 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; Cronet/107.0.5284.2)",
        device: ["Android", "12", "Oculus", "Quest 3"],
        android_sdk: Some("32"),
    },
    Client {
        id: "ANDROID_VR_1_61_48",
        name: "ANDROID_VR",
        version: "1.61.48",
        number: "28",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.61.48 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; Cronet/132.0.6808.3)",
        device: ["Android", "12", "Oculus", "Quest 3"],
        android_sdk: Some("32"),
    },
    Client {
        id: "ANDROID_VR_1_65_10",
        name: "ANDROID_VR",
        version: "1.65.10",
        number: "28",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        device: ["Android", "12L", "Oculus", "Quest 3"],
        android_sdk: Some("32"),
    },
];

impl Client {
    pub(crate) fn context(&self, visitor: &str) -> Value {
        let [os, os_version, make, model] = self.device;
        let mut client = json!({
            "clientName": self.name, "clientVersion": self.version,
            "osName": os, "osVersion": os_version, "deviceMake": make, "deviceModel": model,
            "hl": "it", "gl": "IT", "visitorData": visitor,
        });
        if let Some(sdk) = self.android_sdk {
            client["androidSdkVersion"] = sdk.into();
            client["userAgent"] = self.user_agent.into();
        }
        json!({ "client": client, "user": {} })
    }
}
