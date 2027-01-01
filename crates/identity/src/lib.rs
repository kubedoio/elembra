//! Local identity boundary. Only trusted application code may supply the database pool.
#![forbid(unsafe_code)]
use elembra_core::password::{PasswordHasher, DUMMY_HASH};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};
use tokio::sync::Semaphore;
use uuid::Uuid;

pub mod factors;
pub mod federated;

static HASH_SLOTS: Semaphore = Semaphore::const_new(4);

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("authentication failed")]
    Denied,
    #[error("invalid enrollment")]
    Invalid,
    #[error("identity service unavailable")]
    Unavailable,
}

impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Error::Unavailable
    }
}

type Result<T> = std::result::Result<T, Error>;
type Tx = Transaction<'static, Postgres>;

#[derive(Debug, PartialEq, Eq)]
pub struct Principal {
    tenant: Uuid,
    account: Uuid,
    manager: bool,
}

impl Principal {
    pub fn tenant(&self) -> Uuid {
        self.tenant
    }
    pub fn account(&self) -> Uuid {
        self.account
    }
    pub fn manages_members(&self) -> bool {
        self.manager
    }
}

// No Debug or Serialize implementation. Only expose to the session transport.
pub struct Session(String);
impl Session {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

fn digest(token: &str) -> Result<Vec<u8>> {
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Denied);
    }
    Ok(Sha256::digest(token.as_bytes()).to_vec())
}

async fn scoped(pool: &PgPool, tenant: Uuid) -> Result<Tx> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config('elembra.tenant_id',$1,true)")
        .bind(tenant.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let slot = HASH_SLOTS.try_acquire().map_err(|_| Error::Unavailable)?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        work()
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

async fn enrollment(login: &str, password: String) -> Result<(String, String)> {
    let login = login.to_ascii_lowercase();
    if !(1..=128).contains(&login.len())
        || !login.as_bytes()[0].is_ascii_alphanumeric()
        || !login
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._@+-".contains(&c))
        || password.len() > 1024
        || password.chars().count() < 15
    {
        return Err(Error::Invalid);
    }
    let hash =
        blocking(move || PasswordHasher::hash(&password).map_err(|_| Error::Unavailable)).await?;
    Ok((login, hash))
}

/// Operator-only provisioning. Requires a separate pool with tenant creation rights.
pub async fn provision(
    operator: &PgPool,
    name: &str,
    login: &str,
    password: String,
) -> Result<Uuid> {
    let (login, hash) = enrollment(login, password).await?;
    let tenant = Uuid::new_v4();
    let mut tx = scoped(operator, tenant).await?;
    sqlx::query("INSERT INTO elembra.tenants(tenant_id,name) VALUES($1,$2)")
        .bind(tenant)
        .bind(name)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO elembra.accounts(tenant_id,account_id,login,password_hash,role)
                 VALUES($1,$2,$3,$4,'manager')",
    )
    .bind(tenant)
    .bind(Uuid::new_v4())
    .bind(login)
    .bind(hash)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(tenant)
}

pub async fn login(
    pool: &PgPool,
    tenant: Uuid,
    username: &str,
    password: String,
) -> Result<Session> {
    login_with_factor(pool, tenant, username, password, None).await
}

pub async fn login_with_factor(
    pool: &PgPool,
    tenant: Uuid,
    username: &str,
    password: String,
    proof: Option<(&[u8; 32], &str)>,
) -> Result<Session> {
    if username.len() > 128 || password.len() > 1024 {
        return Err(Error::Denied);
    }
    let mut tx = scoped(pool, tenant).await?;
    let row: Option<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT a.account_id,a.password_hash,
          a.active AND t.active AND a.issuer IS NULL AND (a.locked_until IS NULL OR a.locked_until<=clock_timestamp())
         FROM elembra.accounts a JOIN elembra.tenants t USING(tenant_id)
         WHERE a.tenant_id=$1 AND a.login=$2 FOR UPDATE OF a FOR SHARE OF t",
    )
    .bind(tenant)
    .bind(username.to_ascii_lowercase())
    .fetch_optional(&mut *tx)
    .await?;
    let (id, hash) = match row {
        Some((id, hash, true)) => (Some(id), hash),
        _ => (None, DUMMY_HASH.to_owned()),
    };
    let verified =
        blocking(move || Ok(PasswordHasher::verify(&password, &hash).unwrap_or(false))).await?;
    let id = id.ok_or(Error::Denied)?;
    if !verified || !factors::verify(&mut tx, tenant, id, proof).await? {
        sqlx::query(
            "UPDATE elembra.accounts SET failures=(failures+1)%5,
            locked_until=CASE WHEN failures=4 THEN clock_timestamp()+interval '15 minutes' END
            WHERE tenant_id=$1 AND account_id=$2",
        )
        .bind(tenant)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Err(Error::Denied);
    }
    sqlx::query(
        "UPDATE elembra.accounts SET failures=0,locked_until=NULL
                 WHERE tenant_id=$1 AND account_id=$2",
    )
    .bind(tenant)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    issue(tx, tenant, id).await
}

async fn issue(mut tx: Tx, tenant: Uuid, id: Uuid) -> Result<Session> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::Unavailable)?;
    let token = hex::encode(bytes);
    sqlx::query("INSERT INTO elembra.sessions(tenant_id,account_id,digest) VALUES($1,$2,$3)")
        .bind(tenant)
        .bind(id)
        .bind(digest(&token)?)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Session(token))
}

async fn resolve(tx: &mut Tx, tenant: Uuid, token: &str) -> Result<Principal> {
    let (account, manager): (Uuid, bool) = sqlx::query_as(
        "SELECT a.account_id,a.role='manager' FROM elembra.sessions s
         JOIN elembra.accounts a USING(tenant_id,account_id) JOIN elembra.tenants t USING(tenant_id)
         WHERE s.tenant_id=$1 AND s.digest=$2 AND s.revoked_at IS NULL
           AND s.expires_at>clock_timestamp() AND t.active AND a.active FOR SHARE OF t,a,s",
    )
    .bind(tenant)
    .bind(digest(token)?)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(Error::Denied)?;
    Ok(Principal {
        tenant,
        account,
        manager,
    })
}

pub async fn authenticate(pool: &PgPool, tenant: Uuid, token: &str) -> Result<Principal> {
    let mut tx = scoped(pool, tenant).await?;
    let principal = resolve(&mut tx, tenant, token).await?;
    tx.commit().await?;
    Ok(principal)
}

pub async fn add_member(
    pool: &PgPool,
    tenant: Uuid,
    token: &str,
    username: &str,
    password: String,
) -> Result<Uuid> {
    let mut tx = scoped(pool, tenant).await?;
    if !resolve(&mut tx, tenant, token).await?.manages_members() {
        return Err(Error::Denied);
    }
    let (login, hash) = enrollment(username, password).await?;
    let member = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO elembra.accounts(tenant_id,account_id,login,password_hash)
                 VALUES($1,$2,$3,$4)",
    )
    .bind(tenant)
    .bind(member)
    .bind(login)
    .bind(hash)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(member)
}

pub async fn disable_member(pool: &PgPool, tenant: Uuid, token: &str, member: Uuid) -> Result<()> {
    let mut tx = scoped(pool, tenant).await?;
    if !resolve(&mut tx, tenant, token).await?.manages_members() {
        return Err(Error::Denied);
    }
    let rows = sqlx::query(
        "UPDATE elembra.accounts SET active=false
          WHERE tenant_id=$1 AND account_id=$2 AND role='member' AND active",
    )
    .bind(tenant)
    .bind(member)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if rows != 1 {
        return Err(Error::Denied);
    }
    tx.commit().await?;
    Ok(())
}

pub async fn logout(pool: &PgPool, tenant: Uuid, token: &str) -> Result<()> {
    let mut tx = scoped(pool, tenant).await?;
    sqlx::query(
        "UPDATE elembra.sessions SET revoked_at=clock_timestamp()
                 WHERE tenant_id=$1 AND digest=$2 AND revoked_at IS NULL",
    )
    .bind(tenant)
    .bind(digest(token)?)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Revalidate and lock principal rows in the same transaction as the resource operation.
pub async fn authorized(pool: &PgPool, tenant: Uuid, token: &str) -> Result<(Tx, Principal)> {
    let mut tx = scoped(pool, tenant).await?;
    let principal = resolve(&mut tx, tenant, token).await?;
    Ok((tx, principal))
}

/// Replace a local password using the operator pool. Existing factors stay in force.
pub async fn reset_password(
    operator: &PgPool,
    tenant: Uuid,
    username: &str,
    password: String,
) -> Result<()> {
    let (login, hash) = enrollment(username, password).await?;
    let mut tx = scoped(operator, tenant).await?;
    let rows = sqlx::query(
        "UPDATE elembra.accounts SET password_hash=$3,failures=0,locked_until=NULL
      WHERE tenant_id=$1 AND login=$2 AND active AND issuer IS NULL",
    )
    .bind(tenant)
    .bind(login)
    .bind(hash)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if rows != 1 {
        return Err(Error::Invalid);
    }
    tx.commit().await?;
    Ok(())
}

pub async fn protect_link(password: String) -> Result<String> {
    if password.chars().count() < 15 || password.len() > 1024 {
        return Err(Error::Invalid);
    }
    blocking(move || PasswordHasher::hash(&password).map_err(|_| Error::Unavailable)).await
}

pub async fn check_link(password: String, hash: String) -> Result<bool> {
    if password.len() > 1024 {
        return Ok(false);
    }
    blocking(move || Ok(PasswordHasher::verify(&password, &hash).unwrap_or(false))).await
}
