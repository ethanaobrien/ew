use jzon::{JsonValue, object};
use actix_web::{web, HttpRequest, Responder};

use crate::router::{userdata, global, Body, Session, errors::ResultCode};

pub fn routes(cfg: &mut web::ServiceConfig) {
    cfg.route("/start", web::post().to(start));
    cfg.route("/start/assetHash", web::post().to(asset_hash));
}

fn get_asset_hash(req: &HttpRequest, body: &JsonValue) -> Option<String> {
    let platform = req.headers()
        .get("aoharu-platform")
        .and_then(|v| v.to_str().ok())
        .map(global::parse_platform)
        .unwrap_or("Android");

    println!("Login on platform: {}", platform);

    let Some(hash) = global::get_asset_hash(&body["asset_version"].to_string(), platform) else {
        println!("Unknown asset version {}; telling the client to update.", body["asset_version"]);
        return None;
    };

    if global::client_no_update(req.headers()) {
        let own = req.headers().get("aoharu-asset-hash").and_then(|v| v.to_str().ok()).unwrap_or("");
        if !own.is_empty() {
            println!("No-update client on platform {}; keeping its asset hash {}.", platform, own);
            return Some(own.to_string());
        }
    }
    Some(hash)
}

async fn asset_hash(req: HttpRequest, Body(body): Body) -> impl Responder {
    match get_asset_hash(&req, &body) {
        Some(hash) => global::api(&req, Some(object!{
            "asset_hash": hash
        })),
        None => global::api_error(&req, ResultCode::ErrorGameVersionUpdated),
    }
}

async fn start(req: HttpRequest, Session { key, body }: Session) -> impl Responder {
    let Some(asset_hash) = get_asset_hash(&req, &body) else {
        return global::api_error(&req, ResultCode::ErrorGameVersionUpdated);
    };

    let mut user = userdata::get_acc(&key);

    println!("Signin from uid: {}", user["user"]["id"].clone());

    user["user"]["last_login_time"] = global::timestamp().into();

    userdata::save_acc(&key, user);
    userdata::save_protocol_version(&key, global::client_protocol_version(&req));

    if !crate::router::card::client_supports_custom_cards(&req) && crate::router::card::account_supports_custom_cards(&key) {
        return global::api_error(&req, ResultCode::ErrorGameVersionUpdated); // todo - maybe compatibility layer?
    }

    // An account holding a runtime custom card (protocol 3) can't run on a
    // client that only understands the baked band - card_list would carry ids
    // it can't resolve
    if !crate::router::custom_card::client_supports(&req) && crate::router::custom_card::account_supports(&key) {
        return global::api_error(&req, ResultCode::ErrorGameVersionUpdated);
    }

    global::api(&req, Some(object!{
        "asset_hash": asset_hash,
        "token": hex::encode("Hello") //what is this?
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::test::TestRequest;
    use jzon::object;

    const LATEST: &str = "690e288e04f748749de26851f838bac9";
    const LATEST_HASH: &str = "d2fb938ca46519dafcea8d23e3206cc7";
    const OWN_HASH: &str = "d1b4db937c1af8364d38f08296cbcfae";

    fn request(version: &str, own_hash: &str, no_update: bool) -> HttpRequest {
        let mut rb = TestRequest::default()
            .insert_header(("aoharu-asset-version", version))
            .insert_header(("aoharu-platform", "WindowsPlayer"))
            .insert_header(("aoharu-asset-hash", own_hash));
        if no_update {
            rb = rb.insert_header((global::NO_UPDATE_HEADER, "1"));
        }
        rb.to_http_request()
    }

    fn decode(req: &HttpRequest, resp: impl Responder) -> JsonValue {
        let body = actix_web::rt::System::new().block_on(async {
            let resp = resp.respond_to(req).map_into_boxed_body();
            actix_web::body::to_bytes(resp.into_body()).await.unwrap()
        });
        jzon::parse(&crate::encryption::decrypt_packet(&String::from_utf8_lossy(&body)).unwrap()).unwrap()
    }

    fn call_asset_hash(version: &str, own_hash: &str, no_update: bool) -> JsonValue {
        let req = request(version, own_hash, no_update);
        let body = object!{ asset_version: version };
        let resp = actix_web::rt::System::new().block_on(asset_hash(req.clone(), Body(body)));
        decode(&req, resp)
    }

    fn call_start(version: &str, own_hash: &str, no_update: bool) -> JsonValue {
        let req = request(version, own_hash, no_update);
        let session = Session { key: "start_no_update".to_string(), body: object!{ asset_version: version } };
        let resp = actix_web::rt::System::new().block_on(start(req.clone(), session));
        decode(&req, resp)
    }

    #[test]
    fn no_update_client_gets_its_own_hash_back() {
        let _lock = crate::runtime::lock_test_data_path();
        crate::runtime::set_disable_noupdate(false);

        for call in [call_asset_hash, call_start] {
            assert_eq!(call(LATEST, OWN_HASH, false)["data"]["asset_hash"], LATEST_HASH);
            assert_eq!(call(LATEST, OWN_HASH, true)["data"]["asset_hash"], OWN_HASH);
            assert_eq!(call(LATEST, "", true)["data"]["asset_hash"], LATEST_HASH);
            let unknown = call("0123456789abcdef0123456789abcdef", OWN_HASH, true);
            assert_eq!(unknown["code"], ResultCode::ErrorGameVersionUpdated as i32);
        }
    }

    #[test]
    fn no_update_header_is_ignored_when_disabled() {
        let _lock = crate::runtime::lock_test_data_path();
        crate::runtime::set_disable_noupdate(true);
        let hashes = [call_asset_hash, call_start].map(|call| call(LATEST, OWN_HASH, true)["data"]["asset_hash"].clone());
        crate::runtime::set_disable_noupdate(false);
        assert_eq!(hashes, [LATEST_HASH, LATEST_HASH]);
    }
}
