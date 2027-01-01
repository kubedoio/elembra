//! Operator-assisted enrollment. Treat the provisioning URI and codes as credentials.
use super::*;
use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use totp_rs::{Algorithm, TOTP};

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut buf = [0; N];
    getrandom::fill(&mut buf).map_err(|_| Error::Unavailable)?;
    Ok(buf)
}
fn generator(seed: Vec<u8>, account: Uuid) -> Result<TOTP> {
    TOTP::new(
        Algorithm::SHA1,
        6,
        0,
        30,
        seed,
        Some("Elembra".into()),
        account.to_string(),
    )
    .map_err(|_| Error::Invalid)
}
pub struct Enrollment {
    pub uri: String,
    pub recovery_codes: Vec<String>,
}

pub async fn enroll(
    operator: &PgPool,
    tenant: Uuid,
    username: &str,
    key: &[u8; 32],
) -> Result<Enrollment> {
    let mut tx = scoped(operator, tenant).await?;
    let id:Uuid=sqlx::query_scalar("SELECT account_id FROM elembra.accounts WHERE tenant_id=$1 AND login=$2 AND active AND issuer IS NULL FOR UPDATE")
        .bind(tenant).bind(username.to_ascii_lowercase()).fetch_optional(&mut *tx).await?.ok_or(Error::Invalid)?;
    let seed = random::<20>()?;
    let uri = generator(seed.to_vec(), id)?.get_url();
    let nonce = random::<12>()?;
    let aad = format!("{tenant}/{id}");
    let encrypted = Aes256Gcm::new(key.into())
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &seed,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| Error::Unavailable)?;
    let mut sealed = nonce.to_vec();
    sealed.extend(encrypted);
    let mut recovery_codes = vec![];
    let mut hashes = vec![];
    for _ in 0..8 {
        let code = hex::encode(random::<16>()?);
        hashes.push(Sha256::digest(code.as_bytes()).to_vec());
        recovery_codes.push(code);
    }
    sqlx::query("UPDATE elembra.accounts SET factor=$3,recovery=$4,last_step=-1 WHERE tenant_id=$1 AND account_id=$2").bind(tenant).bind(id).bind(sealed).bind(hashes).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Enrollment {
        uri,
        recovery_codes,
    })
}

/// The caller already holds the account row lock.
pub(super) async fn verify(
    tx: &mut Tx,
    tenant: Uuid,
    id: Uuid,
    proof: Option<(&[u8; 32], &str)>,
) -> Result<bool> {
    let (sealed, last): (Option<Vec<u8>>, i64) = sqlx::query_as(
        "SELECT factor,last_step FROM elembra.accounts WHERE tenant_id=$1 AND account_id=$2",
    )
    .bind(tenant)
    .bind(id)
    .fetch_one(&mut **tx)
    .await?;
    let Some(sealed) = sealed else {
        return Ok(true);
    };
    let Some((key, code)) = proof else {
        return Ok(false);
    };
    if code.len() == 32 {
        let hash = Sha256::digest(code.as_bytes()).to_vec();
        return Ok(sqlx::query("UPDATE elembra.accounts SET recovery=array_remove(recovery,$3) WHERE tenant_id=$1 AND account_id=$2 AND $3=ANY(recovery)").bind(tenant).bind(id).bind(hash).execute(&mut **tx).await?.rows_affected()==1);
    }
    if code.len() != 6 || sealed.len() != 48 {
        return Ok(false);
    }
    let (nonce, data) = sealed.split_at(12);
    let aad = format!("{tenant}/{id}");
    let seed = Aes256Gcm::new(key.into())
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: data,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| Error::Unavailable)?;
    let now = std::time::UNIX_EPOCH
        .elapsed()
        .map_err(|_| Error::Unavailable)?
        .as_secs();
    let step = (now / 30) as i64;
    if step <= last || !generator(seed, id)?.check(code, now) {
        return Ok(false);
    }
    sqlx::query("UPDATE elembra.accounts SET last_step=$3 WHERE tenant_id=$1 AND account_id=$2")
        .bind(tenant)
        .bind(id)
        .bind(step)
        .execute(&mut **tx)
        .await?;
    Ok(true)
}
