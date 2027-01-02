use super::*;
use object_store::{PutMode, PutOptions};
pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/items", get(list).post(create))
        .route("/api/items/{id}", get(read).put(save).patch(change))
        .route("/api/items/{id}/history", get(history))
        .route(
            "/api/items/{id}/shares",
            get(shares).post(share).delete(revoke),
        )
        .route("/api/items/{id}/shares/{grant}", delete(revoke_one))
        .route("/api/public", post(public))
}
struct Access {
    tx: Tx,
    t: Uuid,
    u: Uuid,
    manager: bool,
}
impl Access {
    async fn new(app: &App, h: &HeaderMap) -> Result<Self> {
        let (t, s) = credentials(h)?;
        let (tx, p) = identity::authorized(&app.db, t, s).await?;
        Ok(Self {
            tx,
            t,
            u: p.account(),
            manager: p.manages_members(),
        })
    }
    async fn owner(&mut self, id: Uuid) -> Result<Item> {
        sqlx::query_as("SELECT id,name,parent,kind,revision,trashed FROM elembra.items WHERE tenant_id=$1 AND id=$2 AND owner_id=$3 FOR UPDATE")
            .bind(self.t).bind(id).bind(self.u).fetch_optional(&mut *self.tx).await?.ok_or(MISSING)
    }
    async fn parent(&mut self, parent: Option<Uuid>) -> Result<()> {
        if let Some(id) = parent {
            let folder = self.owner(id).await?;
            if folder.kind != "folder" || folder.trashed {
                return Err(BAD);
            }
        }
        Ok(())
    }
    async fn finish(mut self, id: Uuid, action: &str) -> Result<()> {
        audit(&mut self.tx, self.t, Some(self.u), id, action).await?;
        self.tx.commit().await?;
        Ok(())
    }
}
async fn audit(tx: &mut Tx, t: Uuid, u: Option<Uuid>, id: Uuid, action: &str) -> Result<()> {
    sqlx::query("INSERT INTO elembra.events(tenant_id,actor,item,action) VALUES($1,$2,$3,$4)")
        .bind(t)
        .bind(u)
        .bind(id)
        .bind(action)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
#[derive(sqlx::FromRow, Serialize)]
struct Item {
    id: Uuid,
    name: String,
    parent: Option<Uuid>,
    kind: String,
    revision: i32,
    trashed: bool,
}
#[derive(sqlx::FromRow, Serialize)]
struct Entry {
    id: Uuid,
    name: String,
    parent: Option<Uuid>,
    kind: String,
    revision: i32,
    trashed: bool,
    owned: bool,
    size: i64,
    shared: bool,
}
#[derive(Deserialize)]
struct Search {
    #[serde(default)]
    q: String,
}
async fn list(
    State(a): State<Shared>,
    h: HeaderMap,
    Query(s): Query<Search>,
) -> Result<Json<Value>> {
    if s.q.len() > 256 {
        return Err(BAD);
    }
    let mut x = Access::new(&a, &h).await?;
    let rows:Vec<Entry>=sqlx::query_as("WITH visible AS (
        SELECT i.*,i.owner_id=$2 AS owned,coalesce(v.size,0) AS size,v.body,
        EXISTS(SELECT 1 FROM elembra.grants g WHERE g.tenant_id=i.tenant_id AND g.item=i.id
        AND (i.owner_id=$2 OR g.recipient=$2 OR elembra.in_group($1,g.group_id,$2)) AND NOT g.revoked AND g.expires_at>clock_timestamp()) AS shared
        FROM elembra.items i LEFT JOIN elembra.versions v ON (i.tenant_id,i.id,i.revision)=(v.tenant_id,v.item,v.revision)
        WHERE i.tenant_id=$1 AND EXISTS(SELECT 1 FROM elembra.accounts o WHERE o.tenant_id=i.tenant_id AND o.account_id=i.owner_id AND o.active))
        SELECT id,name,CASE WHEN owned THEN parent END AS parent,kind,revision,trashed,owned,size,shared
        FROM visible WHERE (owned OR (shared AND NOT trashed)) AND
        ($3='' OR strpos(lower(name),lower($3))>0 OR strpos(lower(body),lower($3))>0)
        ORDER BY modified_at DESC,id")
        .bind(x.t).bind(x.u).bind(s.q).fetch_all(&mut *x.tx).await?;
    x.tx.commit().await?;
    Ok(Json(
        json!({"items":rows,"account":x.u,"tenant":x.t,"manager":x.manager}),
    ))
}
fn key(t: Uuid, hash: &str) -> object_store::path::Path {
    format!("{t}/blobs/{hash}").into()
}
async fn version(a: &App, x: &mut Access, item: &Item, bytes: Bytes) -> Result<()> {
    let body = if item.kind == "note" {
        if bytes.len() > 1024 * 1024 || bytes.contains(&0) {
            return Err(BAD);
        }
        Some(std::str::from_utf8(&bytes).map_err(|_| BAD)?.to_owned())
    } else {
        None
    };
    let size = bytes.len() as i64;
    let hash = hex::encode(Sha256::digest(&bytes));
    let path = key(x.t, &hash);
    match a
        .store
        .put_opts(
            &path,
            bytes.into(),
            PutOptions {
                mode: PutMode::Create,
                ..Default::default()
            },
        )
        .await
    {
        Ok(_) => {}
        Err(object_store::Error::AlreadyExists { .. }) => {
            verified(a, x.t, &hash, size).await?;
        }
        Err(_) => return Err(BUSY),
    }
    sqlx::query("INSERT INTO elembra.versions(tenant_id,item,revision,hash,size,body) VALUES($1,$2,$3,$4,$5,$6)")
        .bind(x.t).bind(item.id).bind(item.revision).bind(hash).bind(size).bind(body).execute(&mut *x.tx).await?;
    Ok(())
}
async fn verified(a: &App, t: Uuid, hash: &str, size: i64) -> Result<Bytes> {
    let obj = a.store.get(&key(t, hash)).await.map_err(|_| BUSY)?;
    if obj.meta.size != size as u64 || size > 16 * 1024 * 1024 {
        return Err(BUSY);
    }
    let bytes = obj.bytes().await.map_err(|_| BUSY)?;
    if bytes.len() as i64 != size || hex::encode(Sha256::digest(&bytes)) != hash {
        return Err(BUSY);
    }
    Ok(bytes)
}
#[derive(Deserialize)]
struct New {
    kind: String,
    name: String,
    parent: Option<Uuid>,
}
async fn create(
    State(a): State<Shared>,
    h: HeaderMap,
    Query(n): Query<New>,
    bytes: Bytes,
) -> Result<Json<Item>> {
    if !matches!(n.kind.as_str(), "note" | "file" | "folder")
        || n.name.trim().is_empty()
        || (n.kind == "folder" && !bytes.is_empty())
    {
        return Err(BAD);
    }
    let mut x = Access::new(&a, &h).await?;
    x.parent(n.parent).await?;
    let item = Item {
        id: Uuid::new_v4(),
        name: n.name,
        parent: n.parent,
        kind: n.kind,
        revision: 1,
        trashed: false,
    };
    sqlx::query("INSERT INTO elembra.items(tenant_id,id,owner_id,parent,name,kind,revision) VALUES($1,$2,$3,$4,$5,$6,1)")
        .bind(x.t).bind(item.id).bind(x.u).bind(item.parent).bind(&item.name).bind(&item.kind).execute(&mut *x.tx).await?;
    if item.kind != "folder" {
        version(&a, &mut x, &item, bytes).await?
    }
    x.finish(item.id, "create").await?;
    Ok(Json(item))
}
#[derive(Deserialize)]
struct Revision {
    revision: Option<i32>,
}
async fn save(
    State(a): State<Shared>,
    h: HeaderMap,
    Path(id): Path<Uuid>,
    Query(q): Query<Revision>,
    bytes: Bytes,
) -> Result<Json<Item>> {
    let mut x = Access::new(&a, &h).await?;
    let mut item = x.owner(id).await?;
    if item.trashed || item.kind == "folder" || Some(item.revision) != q.revision {
        return Err(CONFLICT);
    }
    item.revision += 1;
    version(&a, &mut x, &item, bytes).await?;
    sqlx::query("UPDATE elembra.items SET revision=$3,modified_at=clock_timestamp() WHERE tenant_id=$1 AND id=$2")
        .bind(x.t).bind(id).bind(item.revision).execute(&mut *x.tx).await?;
    x.finish(id, "write").await?;
    Ok(Json(item))
}
#[derive(Deserialize)]
struct Change {
    action: String,
    name: Option<String>,
    parent: Option<Uuid>,
}
async fn change(
    State(a): State<Shared>,
    h: HeaderMap,
    Path(id): Path<Uuid>,
    Json(c): Json<Change>,
) -> Result<Json<Item>> {
    let mut x = Access::new(&a, &h).await?;
    let mut item = x.owner(id).await?;
    match c.action.as_str() {
        "rename" if !item.trashed => {
            item.name = c.name.filter(|n| !n.trim().is_empty()).ok_or(BAD)?
        }
        "move" if item.kind != "folder" && !item.trashed => {
            x.parent(c.parent).await?;
            item.parent = c.parent
        }
        "restore" if item.trashed => {
            x.parent(item.parent).await?;
            item.trashed = false
        }
        "trash" if !item.trashed => {
            if item.kind=="folder" && sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM elembra.items WHERE tenant_id=$1 AND parent=$2 AND NOT trashed)").bind(x.t).bind(id).fetch_one(&mut *x.tx).await?{return Err(CONFLICT)}
            item.trashed = true;
            revoke_all(&mut x, id).await?;
        }
        _ => return Err(BAD),
    }
    sqlx::query("UPDATE elembra.items SET name=$3,parent=$4,trashed=$5,modified_at=clock_timestamp() WHERE tenant_id=$1 AND id=$2")
        .bind(x.t).bind(id).bind(&item.name).bind(item.parent).bind(item.trashed).execute(&mut *x.tx).await?;
    x.finish(id, &c.action).await?;
    Ok(Json(item))
}
async fn history(
    State(a): State<Shared>,
    h: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let mut x = Access::new(&a, &h).await?;
    x.owner(id).await?;
    let rows:Vec<(i32,i64,String)>=sqlx::query_as("SELECT revision,size,created_at::text FROM elembra.versions WHERE tenant_id=$1 AND item=$2 ORDER BY revision DESC")
        .bind(x.t).bind(id).fetch_all(&mut *x.tx).await?;
    x.tx.commit().await?;
    Ok(Json(json!(rows)))
}
async fn read(
    State(a): State<Shared>,
    h: HeaderMap,
    Path(id): Path<Uuid>,
    Query(q): Query<Revision>,
) -> Result<Response> {
    let mut x = Access::new(&a, &h).await?;
    let (hash,size):(String,i64)=sqlx::query_as("SELECT v.hash,v.size FROM elembra.items i JOIN elembra.versions v
        ON v.tenant_id=i.tenant_id AND v.item=i.id AND v.revision=coalesce($4,i.revision)
        WHERE i.tenant_id=$1 AND i.id=$2 AND NOT i.trashed AND EXISTS(SELECT 1 FROM elembra.accounts o WHERE o.tenant_id=i.tenant_id AND o.account_id=i.owner_id AND o.active) AND
        (i.owner_id=$3 OR ($4 IS NULL AND EXISTS (SELECT 1 FROM elembra.grants g WHERE g.item=i.id AND g.tenant_id=$1
        AND (g.recipient=$3 OR elembra.in_group($1,g.group_id,$3)) AND NOT g.revoked AND g.expires_at>clock_timestamp())))")
        .bind(x.t).bind(id).bind(x.u).bind(q.revision).fetch_optional(&mut *x.tx).await?.ok_or(MISSING)?;
    let bytes = verified(&a, x.t, &hash, size).await?;
    x.finish(id, "read").await?;
    Ok(attachment(bytes))
}
fn attachment(bytes: Bytes) -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (header::CONTENT_DISPOSITION, "attachment"),
        ],
        bytes,
    )
        .into_response()
}
#[derive(Deserialize)]
struct Grant {
    recipient: Option<String>,
    group: Option<String>,
    password: Option<String>,
    public: bool,
    expires_in_days: Option<i32>,
}
#[derive(sqlx::FromRow, Serialize)]
struct ShareEntry {
    id: Uuid,
    kind: String,
    recipient: Option<String>,
    group_name: Option<String>,
    protected: bool,
    expired: bool,
    expires_at: String,
}
async fn shares(
    State(a): State<Shared>,
    h: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let mut x = Access::new(&a, &h).await?;
    x.owner(id).await?;
    let grants: Vec<ShareEntry> = sqlx::query_as(
        "SELECT g.id,
         CASE WHEN g.digest IS NOT NULL THEN 'public' WHEN g.recipient IS NOT NULL THEN 'recipient' ELSE 'group' END AS kind,
         a.login AS recipient, gr.name AS group_name, g.password_hash IS NOT NULL AS protected,
         g.expires_at<=clock_timestamp() AS expired,
         g.expires_at::text AS expires_at
         FROM elembra.grants g
         LEFT JOIN elembra.accounts a ON (a.tenant_id,a.account_id)=(g.tenant_id,g.recipient)
         LEFT JOIN elembra.groups gr ON (gr.tenant_id,gr.id)=(g.tenant_id,g.group_id)
         WHERE g.tenant_id=$1 AND g.item=$2 AND NOT g.revoked ORDER BY g.expires_at,g.id",
    )
    .bind(x.t)
    .bind(id)
    .fetch_all(&mut *x.tx)
    .await?;
    x.tx.commit().await?;
    Ok(Json(json!({"grants": grants})))
}
async fn share(
    State(a): State<Shared>,
    h: HeaderMap,
    Path(id): Path<Uuid>,
    Json(g): Json<Grant>,
) -> Result<Json<Value>> {
    let mut x = Access::new(&a, &h).await?;
    let item = x.owner(id).await?;
    let expires_in_days = g.expires_in_days.unwrap_or(7);
    if item.trashed
        || item.kind == "folder"
        || usize::from(g.public)
            + usize::from(g.recipient.is_some())
            + usize::from(g.group.is_some())
            != 1
        || (!g.public && g.password.is_some())
        || !(1..=30).contains(&expires_in_days)
    {
        return Err(BAD);
    }
    let protected = g.password.is_some();
    let password = match g.password {
        Some(value) => Some(identity::protect_link(value).await?),
        None => None,
    };
    let mut group: Option<Uuid> = None;
    let mut token = None;
    let mut who: Option<Uuid> = None;
    if let Some(login) = g.recipient {
        who=Some(sqlx::query_scalar("SELECT account_id FROM elembra.accounts WHERE tenant_id=$1 AND login=$2 AND account_id<>$3 AND active")
            .bind(x.t).bind(login.to_ascii_lowercase()).bind(x.u).fetch_optional(&mut *x.tx).await?.ok_or(MISSING)?);
    } else if let Some(name) = g.group {
        group = Some(
            sqlx::query_scalar("SELECT id FROM elembra.groups WHERE tenant_id=$1 AND name=$2")
                .bind(x.t)
                .bind(name.to_ascii_lowercase())
                .fetch_optional(&mut *x.tx)
                .await?
                .ok_or(MISSING)?,
        );
    } else {
        token = Some(random()?)
    }
    let digest = token
        .as_ref()
        .map(|s| Sha256::digest(s.as_bytes()).to_vec());
    let grant_id = Uuid::new_v4();
    let expires_at: String = sqlx::query_scalar("INSERT INTO elembra.grants(tenant_id,id,item,recipient,digest,group_id,password_hash,expires_at) VALUES($1,$2,$3,$4,$5,$6,$7,now()+make_interval(days => $8)) RETURNING expires_at::text")
        .bind(x.t).bind(grant_id).bind(id).bind(who).bind(digest).bind(group).bind(password).bind(expires_in_days).fetch_one(&mut *x.tx).await?;
    let fragment = if protected { "locked" } else { "share" };
    let link = token.map(|s| format!("{}/#{fragment}={}.{s}", a.origin, x.t));
    x.finish(id, "share").await?;
    Ok(Json(
        json!({"id":grant_id,"link":link,"expires_at":expires_at}),
    ))
}
async fn revoke_all(x: &mut Access, id: Uuid) -> Result<()> {
    sqlx::query(
        "UPDATE elembra.grants SET revoked=true WHERE tenant_id=$1 AND item=$2 AND NOT revoked",
    )
    .bind(x.t)
    .bind(id)
    .execute(&mut *x.tx)
    .await?;
    Ok(())
}
async fn revoke(State(a): State<Shared>, h: HeaderMap, Path(id): Path<Uuid>) -> Result<StatusCode> {
    let mut x = Access::new(&a, &h).await?;
    x.owner(id).await?;
    revoke_all(&mut x, id).await?;
    x.finish(id, "revoke").await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn revoke_one(
    State(a): State<Shared>,
    h: HeaderMap,
    Path((id, grant)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode> {
    let mut x = Access::new(&a, &h).await?;
    x.owner(id).await?;
    let changed = sqlx::query(
        "UPDATE elembra.grants SET revoked=true
         WHERE tenant_id=$1 AND item=$2 AND id=$3 AND NOT revoked",
    )
    .bind(x.t)
    .bind(id)
    .bind(grant)
    .execute(&mut *x.tx)
    .await?
    .rows_affected();
    if changed != 1 {
        return Err(MISSING);
    }
    x.finish(id, "revoke-share").await?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct Public {
    tenant: Uuid,
    token: String,
    password: Option<String>,
}
async fn public(State(a): State<Shared>, Json(p): Json<Public>) -> Result<Response> {
    if p.token.len() != 64 {
        return Err(MISSING);
    }
    let mut tx = a.db.begin().await?;
    sqlx::query("SELECT set_config('elembra.tenant_id',$1,true)")
        .bind(p.tenant.to_string())
        .execute(&mut *tx)
        .await?;
    let digest = Sha256::digest(p.token.as_bytes()).to_vec();
    let (grant, protection): (Uuid, Option<String>) = sqlx::query_as(
        "SELECT id,password_hash FROM elembra.grants
        WHERE tenant_id=$1 AND digest=$2 AND NOT revoked AND expires_at>clock_timestamp()
        AND (locked_until IS NULL OR locked_until<=clock_timestamp()) FOR UPDATE",
    )
    .bind(p.tenant)
    .bind(&digest)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(MISSING)?;
    if let Some(stored) = protection {
        let valid = identity::check_link(p.password.unwrap_or_default(), stored).await?;
        sqlx::query("UPDATE elembra.grants SET attempts=CASE WHEN $3 THEN 0 ELSE (attempts+1)%5 END,
          locked_until=CASE WHEN NOT $3 AND attempts=4 THEN clock_timestamp()+interval '15 minutes' END
          WHERE tenant_id=$1 AND id=$2")
          .bind(p.tenant).bind(grant).bind(valid).execute(&mut *tx).await?;
        if !valid {
            tx.commit().await?;
            return Err(MISSING);
        }
    }
    let (id,hash,size,name):(Uuid,String,i64,String)=sqlx::query_as("SELECT i.id,v.hash,v.size,i.name FROM elembra.grants g
        JOIN elembra.items i ON i.id=g.item AND i.tenant_id=g.tenant_id
        JOIN elembra.tenants t ON t.tenant_id=i.tenant_id
        JOIN elembra.accounts u ON u.tenant_id=i.tenant_id AND u.account_id=i.owner_id
        JOIN elembra.versions v ON v.item=i.id AND v.tenant_id=i.tenant_id AND v.revision=i.revision
        WHERE g.tenant_id=$1 AND g.digest=$2 AND g.recipient IS NULL AND g.expires_at>clock_timestamp() AND NOT g.revoked
        AND NOT i.trashed AND t.active AND u.active")
        .bind(p.tenant).bind(digest).fetch_optional(&mut *tx).await?.ok_or(MISSING)?;
    let bytes = verified(&a, p.tenant, &hash, size).await?;
    audit(&mut tx, p.tenant, None, id, "public-read").await?;
    tx.commit().await?;
    let mut res = attachment(bytes);
    res.headers_mut()
        .insert("x-name-hex", hex::encode(name).parse().map_err(|_| BUSY)?);
    Ok(res)
}
