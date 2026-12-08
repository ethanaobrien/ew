use jzon::{array, object, JsonValue};
use actix_web::{
    http::header::{HeaderMap, HeaderValue},
    HttpRequest,
    HttpResponse
};
use std::time::{SystemTime, UNIX_EPOCH};
use base64::{engine::general_purpose, Engine as _};
use uuid::Uuid;

use crate::encryption;
use crate::router::{items, userdata};
use crate::database::gree;
use crate::runtime::get_easter_mode;
use crate::router::errors::ResultCode;

struct AssetVersion {
    region:   &'static str,
    platform: &'static str,
    version:  &'static str,
    hash:     &'static str,
    latest:   bool,
}

static ASSET_VERSIONS: &[AssetVersion] = &[
    // Default / stock
    AssetVersion { region: "JP", platform: "Android", version: "4c921d2443335e574a82e04ec9ea243c", hash: "67f8f261c16b3cca63e520a25aad6c1c", latest: false },
    AssetVersion { region: "JP", platform: "iOS",     version: "4c921d2443335e574a82e04ec9ea243c", hash: "b8975be8300013a168d061d3fdcd4a16", latest: false },
    AssetVersion { region: "GL", platform: "Android", version: "5260ff15dff8ba0c00ad91400f515f55", hash: "d210b28037885f3ef56b8f8aa45ac95b", latest: false },
    AssetVersion { region: "GL", platform: "iOS",     version: "5260ff15dff8ba0c00ad91400f515f55", hash: "dd7175e4bcdab476f38c33c7f34b5e4d", latest: false },

    // Re-written client versions 2.0.0 - 2.1.2 (windows only)
    AssetVersion { region: "JP", platform: "Windows", version: "4c921d2443335e574a82e04ec9ea243c", hash: "4ed1d077df2d1b29e17d25d64fb37242", latest: false },

    // Re-written client versions 2.2.0 - 2.2.2
    AssetVersion { region: "JP", platform: "Windows", version: "ced44f266b4e4c8eb05fe417fd5f3d1b", hash: "ec508163f04e0f9e0435b4302011d123", latest: false },
    AssetVersion { region: "JP", platform: "Android", version: "ced44f266b4e4c8eb05fe417fd5f3d1b", hash: "27eabc1af04fa6e4a727516d2bbdadff", latest: false },

    // Re-written client versions 2.3.0 - 2.3.2
    AssetVersion { region: "JP", platform: "Windows", version: "1b2fe99a639b4ca491afe1a841f19d56", hash: "fd37b607ca271a6ffe17b1e2046c45ad", latest: false },
    AssetVersion { region: "JP", platform: "Android", version: "1b2fe99a639b4ca491afe1a841f19d56", hash: "ed8f4b8df9d3935d689e1236a6816b2b", latest: false },
    AssetVersion { region: "JP", platform: "iOS",     version: "1b2fe99a639b4ca491afe1a841f19d56", hash: "407a8fd81cc5f525ad12c957dbefccb2", latest: false },

    // Re-written client versions 2.4.0 - 2.4.2
    AssetVersion { region: "JP", platform: "Windows", version: "7d9c2e5efa794a048c11bcaf781ace79", hash: "d1b4db937c1af8364d38f08296cbcfae", latest: false },
    AssetVersion { region: "JP", platform: "Android", version: "7d9c2e5efa794a048c11bcaf781ace79", hash: "8fcb61a08e69d854438c4f318d38cabd", latest: false },
    AssetVersion { region: "JP", platform: "iOS",     version: "7d9c2e5efa794a048c11bcaf781ace79", hash: "65bb39a0030620d9720edb5e65d31ac3", latest: false },

    // Re-written client versions 2.5.0
    AssetVersion { region: "JP", platform: "Windows", version: "01a71b00f63e4dba92117ac7e60070a6", hash: "b8d0e7edcb63f5bdd28817a597772ca6", latest: false },
    AssetVersion { region: "JP", platform: "Android", version: "01a71b00f63e4dba92117ac7e60070a6", hash: "d12cecc5695da7f81f8873a3ff93752e", latest: false },
    AssetVersion { region: "JP", platform: "iOS",     version: "01a71b00f63e4dba92117ac7e60070a6", hash: "7c1f61ee68ac84c82dd397a162629142", latest: false },

    // Re-written client versions 2.6.0 - 2.6.1
    AssetVersion { region: "JP", platform: "Windows", version: "7c74b0df372a460d82378e55dc456260", hash: "8941d32738752c4ca932a28d866852ba", latest: false },
    AssetVersion { region: "JP", platform: "Android", version: "7c74b0df372a460d82378e55dc456260", hash: "f5ac6238570d8ff8351fda9c79e8774a", latest: false },
    AssetVersion { region: "JP", platform: "iOS",     version: "7c74b0df372a460d82378e55dc456260", hash: "b77459c89ec94acc4fddc787ded62b95", latest: false },

    // Re-written client versions 2.7.0 - 2.7.6
    AssetVersion { region: "JP", platform: "Windows", version: "a984f9b4c8b64f3e81f0bf11cb9c26fb", hash: "4cbd26690102b6b98f5886263bdfefcd", latest: false },
    AssetVersion { region: "JP", platform: "Android", version: "a984f9b4c8b64f3e81f0bf11cb9c26fb", hash: "4e64250bb32af39247fe7d7cdb840982", latest: false },
    AssetVersion { region: "JP", platform: "iOS",     version: "a984f9b4c8b64f3e81f0bf11cb9c26fb", hash: "96615485374096183e4e0ce900671910", latest: false },

    // Re-written client versions 3.0.0 - 
    AssetVersion { region: "JP", platform: "Windows", version: "690e288e04f748749de26851f838bac9", hash: "738a33b9ee0fe381112bb5bdad511bb4", latest: true },
    AssetVersion { region: "JP", platform: "Android", version: "690e288e04f748749de26851f838bac9", hash: "0f9ec647a4acbc34b4c155ef74780925", latest: true },
    AssetVersion { region: "JP", platform: "iOS",     version: "690e288e04f748749de26851f838bac9", hash: "ccc5f93f403c7c7f7515716cc5cd72ae", latest: true },


    AssetVersion { region: "JP", platform: "Linux",   version: "690e288e04f748749de26851f838bac9", hash: "", latest: true },
    AssetVersion { region: "JP", platform: "macOS",   version: "690e288e04f748749de26851f838bac9", hash: "", latest: true },

    //AssetVersion { region: "JP", platform: "WebGL",   version: "4c921d2443335e574a82e04ec9ea243c", hash: "e1ff7c74b20c8d216507972b6f24b9df", latest: true },
];

impl AssetVersion {
    fn accepts_override(&self) -> bool {
        // The retired GL clients can still use a custom version/hash, but they are not
        // current releases. Keep override eligibility separate from update policy.
        self.latest || (self.region == "GL"
            && self.version == "5260ff15dff8ba0c00ad91400f515f55")
    }

    fn stock_hash(&self) -> String {
        if self.latest && self.platform == "Android" && get_easter_mode() {
            if let Some((_, easter)) = EASTER_HASHES.iter().find(|(r, _)| *r == self.region) {
                return easter.to_string();
            }
        }
        self.hash.to_string()
    }

    fn override_pair(&self) -> Option<(String, String)> {
        let args = crate::get_args();
        let ov = if self.region == "GL" {
            args.en_asset_version.as_str()
        } else {
            args.asset_version.as_str()
        };
        let oh = match (self.region, self.platform) {
            ("JP", "Windows") => args.windows_asset_hash.as_str(),
            ("JP", "Linux")   => args.linux_asset_hash.as_str(),
            ("JP", "macOS")     => args.macos_asset_hash.as_str(),
            ("JP", "Android") => args.jp_android_asset_hash.as_str(),
            ("JP", "iOS")     => args.jp_ios_asset_hash.as_str(),
            ("GL", "Android") => args.en_android_asset_hash.as_str(),
            ("GL", "iOS")     => args.en_ios_asset_hash.as_str(),
            _                 => "",
        };
        if ov.is_empty() && oh.is_empty() {
            return None;
        }
        let version = if ov.is_empty() { self.version } else { ov };
        let hash    = if oh.is_empty() { self.hash    } else { oh };
        Some((version.to_string(), hash.to_string()))
    }
}

fn valid_hashes(asset_version: &str, platform: &str, force_updates: bool) -> Vec<String> {
    let mut out = Vec::new();
    for entry in ASSET_VERSIONS {
        if entry.platform != platform {
            continue;
        }
        if entry.version == asset_version && !entry.hash.is_empty() {
            if entry.latest || !force_updates {
                out.push(entry.stock_hash());
            }
        }
        if entry.accepts_override() {
            if let Some((ov, oh)) = entry.override_pair() {
                if ov == asset_version {
                    out.push(oh);
                }
            }
        }
    }
    out
}

fn preferred_hash(asset_version: &str, platform: &str) -> Option<String> {
    let mut stock = None;
    for entry in ASSET_VERSIONS {
        if entry.platform != platform {
            continue;
        }
        if entry.accepts_override() {
            if let Some((ov, oh)) = entry.override_pair() {
                if ov == asset_version {
                    return Some(oh);
                }
            }
        }
        if entry.version == asset_version && stock.is_none() && !entry.hash.is_empty() {
            stock = Some(entry.stock_hash());
        }
    }
    stock
}

static EASTER_HASHES: &[(&str, &str)] = &[
    ("JP", "eac0cad61c82bf2e31fc596555747d11"),
    ("GL", "da7ae831381c3f29337caa9891db7e6a"),
];

pub const PROTOCOL_HEADER: &str = "X-Protocol-Version";
pub const NO_UPDATE_HEADER: &str = "AOHARU-NO-UPDATE";
pub const CUSTOM_CONTENT_OFF_HEADER: &str = "AOHARU-CUSTOM-CONTENT-OFF";

pub fn client_protocol_version(req: &HttpRequest) -> u32 {
    req.headers()
        .get(PROTOCOL_HEADER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

// The protocol other players' cards are shown at. A client with its custom
// content switched off registered no custom cards, so it gets the official
// stand-ins a client older than custom cards gets
pub fn card_view_protocol(req: &HttpRequest) -> u32 {
    let protocol = client_protocol_version(req);
    let custom_content_off = req.headers()
        .get(CUSTOM_CONTENT_OFF_HEADER)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim() == "1");
    if custom_content_off {
        protocol.min(crate::router::card::PROTOCOL_VERSION - 1)
    } else {
        protocol
    }
}

// A -noupdate client (an arcade cabinet with no route to the asset server) keeps
// the asset hash it was packed with; honoured unless --disable-noupdate is set
pub fn client_no_update(headers: &HeaderMap) -> bool {
    !crate::get_args().disable_noupdate && headers
        .get(NO_UPDATE_HEADER)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim() == "1")
}

pub fn get_player_region(asset_version: &str) -> Option<String> {
    for entry in ASSET_VERSIONS {
        if entry.version == asset_version {
            return Some(entry.region.to_string());
        }
        if entry.accepts_override() {
            if let Some((ov, _)) = entry.override_pair() {
                if ov == asset_version {
                    return Some(entry.region.to_string());
                }
            }
        }
    }
    None
}

pub fn parse_platform(header: &str) -> &str {
    try_parse_platform(header).unwrap_or_else(|| panic!("Unknown platform: {header}"))
}

pub fn try_parse_platform(header: &str) -> Option<&'static str> {
    let platform = header.split_whitespace().next().unwrap_or("").to_lowercase();
    Some(match platform.as_str() {
        "android" => "Android",
        "ios"     => "iOS",
        "iphoneplayer" => "iOS",
        "iphone" => "iOS",
        "windows" => "Windows",
        "windowsplayer" => "Windows",
        "linuxplayer" => "Linux",
        "osxplayer" => "macOS",
        "webglplayer" => "WebGL",
        "editor" => "Editor",
        "windowseditor" => "Editor",
        "osxeditor" => "Editor",
        "linuxeditor" => "Editor",
        _         => return None,
    })
}

pub fn get_asset_hash(asset_version: &str, platform: &str) -> Option<String> {
    if platform == "Editor" {
        return Some("a".repeat(32));
    }
    let rv = preferred_hash(asset_version, platform);
    rv
}

pub fn check_asset_headers(headers: &HeaderMap, check_hash: bool) -> Option<ResultCode> {
    let blank_header = HeaderValue::from_static("");
    let asset_version = headers.get("aoharu-asset-version").unwrap_or(&blank_header).to_str().unwrap_or("");
    if asset_version.is_empty() {
        return None;
    }

    let platform = match headers.get("aoharu-platform").and_then(|v| v.to_str().ok()) {
        Some(header) => parse_platform(header),
        None => return None,
    };
    if platform == "Editor" {
        return None;
    }

    let no_update = client_no_update(headers);
    let valid = valid_hashes(asset_version, platform, crate::get_args().force_updates && !no_update);
    if valid.is_empty() {
        return Some(ResultCode::ErrorGameVersionUpdated);
    }
    if !check_hash || no_update {
        return None;
    }

    let asset_hash = headers.get("aoharu-asset-hash").unwrap_or(&blank_header).to_str().unwrap_or("");
    if asset_hash.is_empty() || valid.iter().any(|h| h == asset_hash) {
        None
    } else {
        Some(ResultCode::ErrorResourceUpdated)
    }
}

pub fn create_token() -> String {
    format!("{}", Uuid::now_v7())
}

fn get_uuid(input: &str) -> Option<String> {
    let key = "sk1bdzb310n0s9tl";
    let key_index = match input.find(key) {
        Some(index) => index + key.len(),
        None => return None,
    };
    let after = &input[key_index..];

    let uuid_length = 36;
    if after.len() >= uuid_length {
        let uuid = &after[..uuid_length];
        return Some(uuid.to_string());
    }

    None
}
pub fn get_login(headers: &HeaderMap, body: &str) -> String {
    let blank_header = HeaderValue::from_static("");
    
    let login = headers.get("a6573cbe").unwrap_or(&blank_header).to_str().unwrap_or("");
    let decoded = general_purpose::STANDARD.decode(login).unwrap_or_default();
    let token = match get_uuid(String::from_utf8_lossy(&decoded).as_ref()) {
        Some(token) => {
            token
        },
        None => gree::get_uuid(headers, body),
    };
    let platform = headers.get("aoharu-platform")
        .and_then(|header| header.to_str().ok())
        .and_then(try_parse_platform)
        .unwrap_or("");
    userdata::sessions::resolve(&token, platform).unwrap_or_default()
}

pub fn timestamp() -> u64 {
    let now = SystemTime::now();

    let unix_timestamp = now.duration_since(UNIX_EPOCH).unwrap();
    unix_timestamp.as_secs()
}

pub fn timestamp_msec() -> u32 {
    let now = SystemTime::now();

    let unix_timestamp = now.duration_since(UNIX_EPOCH).unwrap();
    unix_timestamp.subsec_nanos()
}

pub fn timestamp_since_midnight() -> u64 {
    let now = SystemTime::now();
    let unix_timestamp = now.duration_since(UNIX_EPOCH).unwrap();

    let midnight = unix_timestamp.as_secs() % (24 * 60 * 60);


    unix_timestamp.as_secs() - midnight
}

pub fn get_uid(headers: &HeaderMap) -> i64 {
    let blank_header = HeaderValue::from_static("");
    headers.get("aoharu-user-id").unwrap_or(&blank_header).to_str().unwrap_or("").parse::<i64>().unwrap_or(0)
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn format_datetime(time: u64) -> String {
    let days = (time / 86400) as i64;
    let secs = time % 86400;
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, secs / 3600, (secs % 3600) / 60, secs % 60)
}

// Inverse of civil_from_days (Howard Hinnant's days_from_civil).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

// Parses the datetime shape masterdata uses ("2023/06/19 5:00:00", also tolerating
// '-' separators and a missing time part) into the same naive seconds-since-epoch
// scale format_datetime prints. Naive on purpose: every consumer compares a
// masterdata timestamp against a server timestamp, so both sides share the offset.
pub fn parse_datetime(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (date, time) = match text.split_once(' ') {
        Some((date, time)) => (date, time),
        None => (text, "0:0:0")
    };

    let mut date_parts = date.split(['/', '-']);
    let y = date_parts.next()?.trim().parse::<i64>().ok()?;
    let m = date_parts.next()?.trim().parse::<i64>().ok()?;
    let d = date_parts.next()?.trim().parse::<i64>().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }

    let mut time_parts = time.split(':');
    let hh = time_parts.next().unwrap_or("0").trim().parse::<i64>().ok()?;
    let mm = time_parts.next().unwrap_or("0").trim().parse::<i64>().ok()?;
    let ss = time_parts.next().unwrap_or("0").trim().parse::<i64>().ok()?;

    let secs = days_from_civil(y, m, d) * 86400 + hh * 3600 + mm * 60 + ss;
    if secs < 0 { None } else { Some(secs as u64) }
}

fn init_time(current_time: u64, server_data: &mut JsonValue, token: &str, max_time: u64, max: bool) {
    let mut edited = false;
    let default_time = 1709272800;

    if max_time > 10 && max_time < current_time && server_data["server_time"].as_u64().unwrap_or(0) < max_time && max {
        server_data["server_time_set"] = timestamp().into();
        edited = true;
    }

    if server_data["server_time_set"].as_u64().is_none() {
        server_data["server_time_set"] = timestamp().into();
        edited = true;
    }
    if server_data["server_time"].as_u64().is_none() {
        server_data["server_time"] = default_time.into();
        edited = true;
    }
    if edited && max {
        userdata::save_server_data(token, server_data.clone());
    }
}

pub fn set_time(current_time: u64, uid: i64, max: bool) -> u64 {
    let max_time = crate::get_args().max_time;
    if uid == 0 {
        if max_time > 10 && max_time < current_time {
            return max_time;
        } else {
            return timestamp();
        }
    }
    let token = userdata::get_login_token(uid);
    let mut server_data = userdata::get_server_data(&token);
    init_time(current_time, &mut server_data, &token, max_time, max);
    
    let time_set = server_data["server_time_set"].as_u64().unwrap_or(timestamp());
    let server_time = server_data["server_time"].as_u64().unwrap_or(0);//1711741114
    if server_time == 0 {
        return current_time;
    }
    
    let time_since_set = if current_time > time_set {
        current_time - time_set
    } else { 0 };
    return server_time + time_since_set;
}

pub fn send(mut data: JsonValue, uid: i64, req: &HttpRequest) -> HttpResponse {
    //println!("{}", jzon::stringify(data.clone()));
    data["server_time"] = set_time(data["server_time"].as_u64().unwrap_or(0), uid, true).into();

    if data["data"].is_object() {
        super::mission::filter_response(&mut data["data"], req.headers());
    }

    if !data["data"]["item_list"].is_empty() || !data["data"]["updated_value_list"]["item_list"].is_empty() {
        items::check_for_region(&mut data, req.headers());
    }

    let encrypted = encryption::encrypt_packet(&jzon::stringify(data)).unwrap();
    let resp = encrypted.into_bytes();

    HttpResponse::Ok().body(resp)
}

pub fn api(req: &HttpRequest, data: Option<JsonValue>) -> HttpResponse {
    let blank_header = HeaderValue::from_static("");
    let uid = req.headers().get("aoharu-user-id").unwrap_or(&blank_header).to_str().unwrap_or("").parse::<i64>().unwrap_or(0);
    let rv = if let Some(data) = data {
        object!{
            "code": 0,
            "server_time": timestamp(),
            "data": data
        }
    } else {
        object!{
            "code": 4,
            "server_time": timestamp(),
            "message": ""
        }
    };
    send(rv, uid, req)
}

pub fn api_error(req: &HttpRequest, code: ResultCode) -> HttpResponse {
    let uid = get_uid(req.headers());
    send(object!{
        "code": code as i32,
        "server_time": timestamp(),
        "message": ""
    }, uid, req)
}

pub fn start_login_bonus(id: i64, bonus: &mut JsonValue) -> bool {
    if crate::router::login::get_login_bonus_info(id).is_empty() {
        return false;
    }
    for dataa in bonus["bonus_list"].members() {
        if dataa["master_login_bonus_id"].as_i64().unwrap() == id {
            return false;
        }
    }
    bonus["bonus_list"].push(object!{
        master_login_bonus_id: id,
        day_counts: [],
        event_bonus_list: []
    }).unwrap();
    true
}

pub fn get_card(id: i64, user: &JsonValue) -> JsonValue {
    if id == 0 {
        return object!{};
    }
    
    for data in user["card_list"].members() {
        if data["master_card_id"].as_i64().unwrap_or(0) == id {
            return data.clone();
        }
    }
    object!{}
}

pub(crate) fn get_cards(arr: JsonValue, user: &JsonValue) -> JsonValue {
    let mut rv = array![];
    for data in arr.members() {
        let to_push = get_card(data.as_i64().unwrap_or(0), user);
        if to_push.is_empty() {
            continue;
        }
        rv.push(to_push).unwrap();
    }
    rv
}

#[cfg(test)]
mod platform_tests {
    use super::*;

    #[test]
    fn host_version_overrides_keep_jp_and_global_distinct() {
        let _lock = crate::runtime::lock_test_data_path();
        crate::runtime::apply_config_json(
            r#"{"assetVersion":"jp-test-version","enAssetVersion":"gl-test-version","jpAndroidAssetHash":"jp-test-hash","enAndroidAssetHash":"gl-test-hash"}"#,
        );

        assert_eq!(get_player_region("jp-test-version").as_deref(), Some("JP"));
        assert_eq!(get_player_region("gl-test-version").as_deref(), Some("GL"));
        assert_eq!(preferred_hash("jp-test-version", "Android").as_deref(), Some("jp-test-hash"));
        assert_eq!(preferred_hash("gl-test-version", "Android").as_deref(), Some("gl-test-hash"));
        assert!(valid_hashes("gl-test-version", "Android", false).contains(&"gl-test-hash".to_string()));
        assert!(!ASSET_VERSIONS.iter().any(|entry| entry.region == "GL" && entry.latest));

        crate::runtime::apply_config_json("{}");
    }

    #[test]
    fn standalone_player_platforms_are_known() {
        assert_eq!(parse_platform("WindowsPlayer"), "Windows");
        assert_eq!(parse_platform("LinuxPlayer"), "Linux");
        assert_eq!(parse_platform("OSXPlayer"), "macOS");
        assert_eq!(parse_platform("OSXEditor"), "Editor");
    }

    // Linux / macOS have no baked hash: without the CLI override the platform has no valid
    // hash at all (never an empty string presented as one)
    #[test]
    fn unhashed_platforms_answer_nothing_without_an_override() {
        let latest = ASSET_VERSIONS.iter().find(|e| e.latest && e.platform == "Windows").unwrap().version;
        assert_eq!(preferred_hash(latest, "macOS"), None);
        assert_eq!(preferred_hash(latest, "Linux"), None);
        assert!(valid_hashes(latest, "macOS", false).is_empty());
        assert!(preferred_hash(latest, "Windows").is_some());
    }

    // --force-updates turns a superseded version away, but not for a -noupdate client
    #[test]
    fn force_updates_spares_no_update_clients() {
        let old = ASSET_VERSIONS.iter().find(|e| !e.latest && e.platform == "Windows" && !e.hash.is_empty()).unwrap().version;
        assert!(valid_hashes(old, "Windows", true).is_empty());
        assert!(!valid_hashes(old, "Windows", false).is_empty());
    }

    const LATEST: &str = "690e288e04f748749de26851f838bac9";
    const OLD_HASH: &str = "d1b4db937c1af8364d38f08296cbcfae";

    fn gate(version: &str, hash: &str, no_update: Option<&str>) -> Option<i32> {
        let mut rb = actix_web::test::TestRequest::default()
            .insert_header(("aoharu-asset-version", version))
            .insert_header(("aoharu-platform", "WindowsPlayer"))
            .insert_header(("aoharu-asset-hash", hash));
        if let Some(value) = no_update {
            rb = rb.insert_header((NO_UPDATE_HEADER, value));
        }
        check_asset_headers(rb.to_http_request().headers(), true).map(|code| code as i32)
    }

    #[test]
    fn no_update_header_skips_only_the_hash_check() {
        let _lock = crate::runtime::lock_test_data_path();
        crate::runtime::set_disable_noupdate(false);
        let resource = Some(ResultCode::ErrorResourceUpdated as i32);
        let version = Some(ResultCode::ErrorGameVersionUpdated as i32);

        assert_eq!(gate(LATEST, OLD_HASH, None), resource);
        assert_eq!(gate(LATEST, OLD_HASH, Some("0")), resource);
        assert_eq!(gate(LATEST, OLD_HASH, Some("1")), None);
        assert_eq!(gate(LATEST, OLD_HASH, Some(" 1 ")), None);
        assert_eq!(gate("0123456789abcdef0123456789abcdef", OLD_HASH, Some("1")), version);
    }

    #[test]
    fn no_update_header_is_ignored_when_disabled() {
        let _lock = crate::runtime::lock_test_data_path();
        crate::runtime::set_disable_noupdate(true);
        let result = gate(LATEST, OLD_HASH, Some("1"));
        crate::runtime::set_disable_noupdate(false);
        assert_eq!(result, Some(ResultCode::ErrorResourceUpdated as i32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::test::TestRequest;

    // A client with its custom content off is shown cards as a client older
    // than custom cards is; every other client keeps its own protocol
    #[test]
    fn custom_content_off_caps_the_card_protocol() {
        let off = TestRequest::default()
            .insert_header((PROTOCOL_HEADER, "6"))
            .insert_header((CUSTOM_CONTENT_OFF_HEADER, "1"))
            .to_http_request();
        assert_eq!(card_view_protocol(&off), crate::router::card::PROTOCOL_VERSION - 1);
        let on = TestRequest::default().insert_header((PROTOCOL_HEADER, "6")).to_http_request();
        assert_eq!(card_view_protocol(&on), 6);
        let old = TestRequest::default().insert_header((CUSTOM_CONTENT_OFF_HEADER, "1")).to_http_request();
        assert_eq!(card_view_protocol(&old), 0);
    }
}
