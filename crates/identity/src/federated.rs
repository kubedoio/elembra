//! Single configured OIDC provider. No email linking or automatic enrollment.
use super::*;
use openidconnect::{
    core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata},
    reqwest, AuthorizationCode, ClientId, ClientSecret, CsrfToken, IssuerUrl, Nonce,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, TokenResponse,
};
use std::time::{Duration, Instant};

pub struct Provider {
    metadata: CoreProviderMetadata,
    client: String,
    secret: String,
    callback: RedirectUrl,
    http: reqwest::Client,
}
pub struct Pending {
    tenant: Uuid,
    started: Instant,
    verifier: PkceCodeVerifier,
    nonce: Nonce,
    state: CsrfToken,
}
impl Provider {
    pub async fn discover(
        issuer: String,
        client: String,
        secret: String,
        callback: String,
    ) -> Result<Self> {
        if !issuer.starts_with("https://")
            || !callback.starts_with("https://")
            || client.is_empty()
            || secret.is_empty()
        {
            return Err(Error::Invalid);
        }
        let http = reqwest::ClientBuilder::new()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| Error::Unavailable)?;
        let metadata = CoreProviderMetadata::discover_async(
            IssuerUrl::new(issuer).map_err(|_| Error::Invalid)?,
            &http,
        )
        .await
        .map_err(|_| Error::Unavailable)?;
        if !metadata
            .authorization_endpoint()
            .as_str()
            .starts_with("https://")
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            metadata,
            client,
            secret,
            callback: RedirectUrl::new(callback).map_err(|_| Error::Invalid)?,
            http,
        })
    }
    pub fn start(&self, tenant: Uuid) -> (String, Pending) {
        let client = CoreClient::from_provider_metadata(
            self.metadata.clone(),
            ClientId::new(self.client.clone()),
            Some(ClientSecret::new(self.secret.clone())),
        )
        .set_redirect_uri(self.callback.clone());
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (url, state, nonce) = client
            .authorize_url(
                CoreAuthenticationFlow::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .set_pkce_challenge(challenge)
            .url();
        (
            url.into(),
            Pending {
                tenant,
                started: Instant::now(),
                verifier,
                nonce,
                state,
            },
        )
    }
    pub async fn finish(
        &self,
        pool: &PgPool,
        p: Pending,
        state: &str,
        code: String,
    ) -> Result<(Uuid, Session)> {
        if p.started.elapsed() > Duration::from_secs(300) || p.state.secret() != state {
            return Err(Error::Denied);
        }
        let client = CoreClient::from_provider_metadata(
            self.metadata.clone(),
            ClientId::new(self.client.clone()),
            Some(ClientSecret::new(self.secret.clone())),
        )
        .set_redirect_uri(self.callback.clone());
        let response = client
            .exchange_code(AuthorizationCode::new(code))
            .map_err(|_| Error::Unavailable)?
            .set_pkce_verifier(p.verifier)
            .request_async(&self.http)
            .await
            .map_err(|_| Error::Denied)?;
        let claims = response
            .id_token()
            .ok_or(Error::Denied)?
            .claims(&client.id_token_verifier(), &p.nonce)
            .map_err(|_| Error::Denied)?;
        if claims.audiences().len() != 1
            || claims
                .authorized_party()
                .is_some_and(|azp| azp.as_str() != self.client)
        {
            return Err(Error::Denied);
        }
        let mut tx = scoped(pool, p.tenant).await?;
        let id:Uuid=sqlx::query_scalar("SELECT account_id FROM elembra.accounts a JOIN elembra.tenants t USING(tenant_id) WHERE a.tenant_id=$1 AND a.issuer=$2 AND a.subject=$3 AND a.active AND t.active AND a.factor IS NULL FOR SHARE OF t,a")
            .bind(p.tenant).bind(claims.issuer().as_str()).bind(claims.subject().as_str()).fetch_optional(&mut *tx).await?.ok_or(Error::Denied)?;
        Ok((p.tenant, issue(tx, p.tenant, id).await?))
    }
}
