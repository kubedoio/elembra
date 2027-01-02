#![forbid(unsafe_code)]
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{delete, get, post},
    Json, Router,
};
use elembra_identity as identity;
use object_store::{aws::AmazonS3Builder, local::LocalFileSystem, ObjectStore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};
use std::{collections::HashMap, env, sync::Arc, time::Instant};
use tokio::sync::Mutex;
use uuid::Uuid;
mod documents;
mod groups;

type Tx = Transaction<'static, Postgres>;
type Result<T> = std::result::Result<T, Failure>;
struct Failure(StatusCode);
const BAD: Failure = Failure(StatusCode::BAD_REQUEST);
const MISSING: Failure = Failure(StatusCode::NOT_FOUND);
const DENIED: Failure = Failure(StatusCode::UNAUTHORIZED);
const BUSY: Failure = Failure(StatusCode::SERVICE_UNAVAILABLE);
const CONFLICT: Failure = Failure(StatusCode::CONFLICT);
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        self.0.into_response()
    }
}
impl From<sqlx::Error> for Failure {
    fn from(e: sqlx::Error) -> Self {
        match e.as_database_error() {
            Some(db) if db.is_unique_violation() => CONFLICT,
            Some(db) if db.is_check_violation() => BAD,
            _ => BUSY,
        }
    }
}
impl From<identity::Error> for Failure {
    fn from(e: identity::Error) -> Self {
        match e {
            identity::Error::Denied => DENIED,
            identity::Error::Invalid => BAD,
            _ => BUSY,
        }
    }
}
struct App {
    db: PgPool,
    store: Arc<dyn ObjectStore>,
    origin: String,
    key: [u8; 32],
    oidc: Option<identity::federated::Provider>,
    flows: Mutex<HashMap<String, (Instant, identity::federated::Pending)>>,
}
type Shared = Arc<App>;
fn random() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| BUSY)?;
    Ok(hex::encode(bytes))
}
fn cookie<'a>(h: &'a HeaderMap, name: &str) -> Result<&'a str> {
    h.get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.split(';')
                .filter_map(|s| s.trim().split_once('='))
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v)
        })
        .ok_or(DENIED)
}
fn credentials(h: &HeaderMap) -> Result<(Uuid, &str)> {
    let (t, v) = cookie(h, "elembra")?.split_once('.').ok_or(DENIED)?;
    Ok((t.parse().map_err(|_| DENIED)?, v))
}
fn set_cookie(app: &App, name: &str, value: &str, age: u32) -> Result<header::HeaderValue> {
    let secure = if app.origin.starts_with("https://") {
        "; Secure"
    } else {
        ""
    };
    format!("{name}={value}; HttpOnly; SameSite=Lax; Path=/; Max-Age={age}{secure}")
        .parse()
        .map_err(|_| BUSY)
}
fn signed_in(app: &App, t: Uuid, s: identity::Session) -> Result<Response> {
    Ok((
        [(
            header::SET_COOKIE,
            set_cookie(app, "elembra", &format!("{t}.{}", s.expose()), 28800)?,
        )],
        Json(json!({"tenant":t})),
    )
        .into_response())
}
async fn guard(State(app): State<Shared>, req: Request, next: Next) -> Response {
    if req.uri().path().starts_with("/api/")
        && (req.headers().get("x-elembra").is_none_or(|v| v != "1")
            || req
                .headers()
                .get(header::ORIGIN)
                .is_some_and(|v| v != app.origin.as_str()))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut res = next.run(req).await;
    for (name,value) in [("cache-control","no-store"),("x-content-type-options","nosniff"),("referrer-policy","no-referrer"),("content-security-policy","default-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'")]{
        res.headers_mut().insert(name,header::HeaderValue::from_static(value));
    }
    res
}
#[derive(Deserialize)]
struct Login {
    tenant: Uuid,
    username: String,
    password: String,
    #[serde(default)]
    code: String,
}
async fn login(State(a): State<Shared>, Json(l): Json<Login>) -> Result<Response> {
    let s = identity::login_with_factor(
        &a.db,
        l.tenant,
        &l.username,
        l.password,
        Some((&a.key, &l.code)),
    )
    .await?;
    signed_in(&a, l.tenant, s)
}
async fn logout(State(a): State<Shared>, h: HeaderMap) -> Result<Response> {
    let (t, s) = credentials(&h)?;
    identity::logout(&a.db, t, s).await?;
    Ok((
        [(header::SET_COOKIE, set_cookie(&a, "elembra", "", 0)?)],
        StatusCode::NO_CONTENT,
    )
        .into_response())
}
async fn begin(State(a): State<Shared>, Path(t): Path<Uuid>) -> Result<Response> {
    let provider = a.oidc.as_ref().ok_or(MISSING)?;
    let mut flows = a.flows.lock().await;
    flows.retain(|_, (when, _)| when.elapsed().as_secs() < 300);
    if flows.len() >= 256 {
        return Err(BUSY);
    }
    let (url, p) = provider.start(t);
    let id = random()?;
    flows.insert(id.clone(), (Instant::now(), p));
    Ok((
        [(header::SET_COOKIE, set_cookie(&a, "flow", &id, 300)?)],
        Json(json!({"url":url})),
    )
        .into_response())
}
#[derive(Deserialize)]
struct Callback {
    state: String,
    code: String,
}
async fn callback(
    State(a): State<Shared>,
    h: HeaderMap,
    Query(c): Query<Callback>,
) -> Result<Response> {
    let (_, p) = a
        .flows
        .lock()
        .await
        .remove(cookie(&h, "flow")?)
        .ok_or(DENIED)?;
    let (t, s) = a
        .oidc
        .as_ref()
        .ok_or(MISSING)?
        .finish(&a.db, p, &c.state, c.code)
        .await?;
    let mut response = Redirect::to("/").into_response();
    response.headers_mut().append(
        header::SET_COOKIE,
        set_cookie(&a, "elembra", &format!("{t}.{}", s.expose()), 28800)?,
    );
    Ok(response)
}
#[derive(Deserialize)]
struct Member {
    username: String,
    password: String,
}
async fn add_member(
    State(a): State<Shared>,
    h: HeaderMap,
    Json(m): Json<Member>,
) -> Result<Json<Value>> {
    let (t, s) = credentials(&h)?;
    Ok(Json(
        json!({"id":identity::add_member(&a.db,t,s,&m.username,m.password).await?}),
    ))
}
async fn disable_member(
    State(a): State<Shared>,
    h: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode> {
    let (t, s) = credentials(&h)?;
    identity::disable_member(&a.db, t, s, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn required(name: &str) -> String {
    env::var(name)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| panic!("missing {name}"))
}
#[tokio::main]
async fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let db = PgPool::connect(&required("DATABASE_URL")).await?;
    let args: Vec<_> = env::args().collect();
    if args.len() == 4 && args[1] == "provision" {
        let mut password = String::new();
        std::io::stdin().read_line(&mut password)?;
        let t = identity::provision(
            &db,
            &args[2],
            &args[3],
            password.trim_end_matches(['\r', '\n']).into(),
        )
        .await?;
        println!("{t}");
        return Ok(());
    }
    if args.len() == 4 && args[1] == "reset-password" {
        let mut password = String::new();
        std::io::stdin().read_line(&mut password)?;
        identity::reset_password(
            &db,
            args[2].parse()?,
            &args[3],
            password.trim_end_matches(['\r', '\n']).into(),
        )
        .await?;
        return Ok(());
    }
    let mut key = [0; 32];
    hex::decode_to_slice(required("FACTOR_KEY"), &mut key)?;
    if args.len() == 4 && args[1] == "enroll" {
        let setup = identity::factors::enroll(&db, args[2].parse()?, &args[3], &key).await?;
        println!("{}", setup.uri);
        for code in setup.recovery_codes {
            println!("{code}")
        }
        return Ok(());
    }
    if args.len() != 1 {
        return Err("use provision NAME LOGIN, enroll TENANT LOGIN or no arguments".into());
    }
    let elevated:bool=sqlx::query_scalar("SELECT rolsuper OR rolbypassrls OR has_table_privilege('elembra.tenants','INSERT') FROM pg_roles WHERE rolname=current_user").fetch_one(&db).await?;
    if elevated {
        return Err("server requires restricted runtime account".into());
    }
    let origin = required("ORIGIN");
    if !origin.starts_with("https://") && !origin.starts_with("http://127.0.0.1:") {
        return Err("HTTPS origin required outside loopback".into());
    }
    let store: Arc<dyn ObjectStore> = match env::var("LOCAL_BLOBS") {
        Ok(path) => Arc::new(LocalFileSystem::new_with_prefix(path)?),
        Err(_) => Arc::new(
            AmazonS3Builder::from_env()
                .with_bucket_name(required("AWS_BUCKET"))
                .with_allow_http(false)
                .build()?,
        ),
    };
    let oidc = match env::var("OIDC_ISSUER") {
        Ok(issuer) => Some(
            identity::federated::Provider::discover(
                issuer,
                required("OIDC_CLIENT_ID"),
                required("OIDC_SECRET"),
                format!("{origin}/oidc/callback"),
            )
            .await?,
        ),
        Err(_) => None,
    };
    let app = Arc::new(App {
        db,
        store,
        origin,
        key,
        oidc,
        flows: Mutex::default(),
    });
    let router = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route(
            "/api/config",
            get(|State(a): State<Shared>| async move { Json(json!({"oidc":a.oidc.is_some()})) }),
        )
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/members", post(add_member))
        .route("/api/groups", post(groups::change))
        .route("/api/members/{id}/disable", post(disable_member))
        .route("/api/oidc/{tenant}", post(begin))
        .route("/oidc/callback", get(callback))
        .merge(documents::routes())
        .fallback_service(tower_http::services::ServeDir::new(
            env::var("WEB_ROOT").unwrap_or_else(|_| "apps/web/build".into()),
        ))
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app);
    let listener =
        tokio::net::TcpListener::bind(env::var("BIND").unwrap_or_else(|_| "127.0.0.1:8080".into()))
            .await?;
    axum::serve(listener, router).await?;
    Ok(())
}
