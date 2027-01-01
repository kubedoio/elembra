use super::*;

#[derive(Deserialize)]
pub struct Change {
    group: String,
    username: String,
    remove: bool,
}

pub async fn change(
    State(app): State<Shared>,
    h: HeaderMap,
    Json(c): Json<Change>,
) -> Result<StatusCode> {
    let (tenant, token) = credentials(&h)?;
    let (mut tx, who) = identity::authorized(&app.db, tenant, token).await?;
    if !who.manages_members() {
        return Err(Failure(StatusCode::FORBIDDEN));
    }
    let name = c.group.to_ascii_lowercase();
    let account: Uuid = sqlx::query_scalar(
        "SELECT account_id FROM elembra.accounts
        WHERE tenant_id=$1 AND login=$2 AND (active OR $3)",
    )
    .bind(tenant)
    .bind(c.username.to_ascii_lowercase())
    .bind(c.remove)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(MISSING)?;
    if !c.remove {
        sqlx::query(
            "INSERT INTO elembra.groups(tenant_id,id,name) VALUES($1,$2,$3)
            ON CONFLICT(tenant_id,name) DO NOTHING",
        )
        .bind(tenant)
        .bind(Uuid::new_v4())
        .bind(&name)
        .execute(&mut *tx)
        .await?;
    }
    let id: Uuid =
        sqlx::query_scalar("SELECT id FROM elembra.groups WHERE tenant_id=$1 AND name=$2")
            .bind(tenant)
            .bind(name)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(MISSING)?;
    let statement = if c.remove {
        "DELETE FROM elembra.memberships WHERE tenant_id=$1 AND group_id=$2 AND account_id=$3"
    } else {
        "INSERT INTO elembra.memberships(tenant_id,group_id,account_id) VALUES($1,$2,$3) ON CONFLICT DO NOTHING"
    };
    let changed = sqlx::query(statement)
        .bind(tenant)
        .bind(id)
        .bind(account)
        .execute(&mut *tx)
        .await?;
    if changed.rows_affected() == 1 {
        sqlx::query(
            "INSERT INTO elembra.membership_events(tenant_id,actor,group_id,account_id,removed)
        VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(tenant)
        .bind(who.account())
        .bind(id)
        .bind(account)
        .bind(c.remove)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
