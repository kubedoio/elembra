use elembra_identity::*;
use sqlx::{
    postgres::{PgConnectOptions, PgPoolOptions},
    PgPool,
};
use uuid::Uuid;

fn password() -> String {
    "fixture passphrase for test only".into()
}

async fn tenant_update(admin: &PgPool, tenant: Uuid, statement: &str) {
    let mut tx = admin.begin().await.unwrap();
    sqlx::query("SELECT set_config('elembra.tenant_id',$1,true)")
        .bind(tenant.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(statement)
        .bind(tenant)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
#[ignore = "run through tests/test_identity.py in a disposable database"]
async fn isolation_and_lifecycle() {
    let db = std::env::var("PGDATABASE").unwrap();
    let role = std::env::var("TEST_ROLE").unwrap();
    assert!(
        db.starts_with("identity_test_")
            && role.starts_with("runtime_")
            && role.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    );
    let opts = PgConnectOptions::new().database(&db);
    let admin = PgPoolOptions::new()
        .connect_with(opts.clone())
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .after_connect(move |conn, _| {
            let statement = format!("SET ROLE {role}");
            Box::pin(async move {
                sqlx::query(&statement).execute(conn).await?;
                Ok(())
            })
        })
        .connect_with(opts)
        .await
        .unwrap();
    let a = provision(&admin, "A", "Admin", password()).await.unwrap();
    let b = provision(&admin, "B", "admin", password()).await.unwrap();
    assert!(matches!(
        provision(&admin, "C", "bob", "short".into()).await,
        Err(Error::Invalid)
    ));
    assert!(provision(&pool, "C", "bob", password()).await.is_err());
    let session = login(&pool, a, "ADMIN", password()).await.unwrap();
    let token = session.expose();
    let who = authenticate(&pool, a, token).await.unwrap();
    assert!(who.manages_members());
    assert_eq!(who.tenant(), a);
    assert_eq!(authenticate(&pool, b, token).await, Err(Error::Denied));
    assert_eq!(authenticate(&pool, a, "").await, Err(Error::Denied));
    assert_eq!(
        disable_member(&pool, a, token, who.account()).await,
        Err(Error::Denied)
    );
    assert!(matches!(
        login(&pool, a, "unknown", "dummy".into()).await,
        Err(Error::Denied)
    ));
    let member = add_member(&pool, a, token, "user", password())
        .await
        .unwrap();
    let m = login(&pool, a, "user", password()).await.unwrap();
    let principal = authenticate(&pool, a, m.expose()).await.unwrap();
    assert_eq!(principal.account(), member);
    assert!(!principal.manages_members());
    assert_eq!(
        add_member(&pool, a, m.expose(), "new", password()).await,
        Err(Error::Denied)
    );
    let other = login(&pool, b, "admin", password()).await.unwrap();
    assert_eq!(
        disable_member(&pool, b, other.expose(), member).await,
        Err(Error::Denied)
    );
    disable_member(&pool, a, token, member).await.unwrap();
    assert!(matches!(
        login(&pool, a, "user", password()).await,
        Err(Error::Denied)
    ));
    tenant_update(
        &admin,
        a,
        "UPDATE elembra.accounts SET active=true WHERE tenant_id=$1 AND role='member'",
    )
    .await;
    assert_eq!(authenticate(&pool, a, m.expose()).await, Err(Error::Denied));

    // RLS must filter an unscoped query even after many tenants reuse one connection.
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM elembra.accounts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('elembra.tenant_id',$1,true)")
        .bind(b.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let visible: Vec<Uuid> = sqlx::query_scalar("SELECT tenant_id FROM elembra.accounts")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    assert_eq!(visible, vec![b]);
    let err =
        sqlx::query("INSERT INTO elembra.sessions(tenant_id,account_id,digest) VALUES($1,$2,$3)")
            .bind(a)
            .bind(member)
            .bind(vec![0u8; 32])
            .execute(&mut *tx)
            .await
            .unwrap_err();
    assert_eq!(
        err.as_database_error().unwrap().code().as_deref(),
        Some("42501")
    );
    tx.rollback().await.unwrap();

    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('elembra.tenant_id',$1,true)")
        .bind(a.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let err = sqlx::query("UPDATE elembra.accounts SET role='manager' WHERE account_id=$1")
        .bind(member)
        .execute(&mut *tx)
        .await
        .unwrap_err();
    assert_eq!(
        err.as_database_error().unwrap().code().as_deref(),
        Some("42501")
    );
    tx.rollback().await.unwrap();
    for _ in 0..5 {
        assert!(matches!(
            login(&pool, a, "user", "incorrect".into()).await,
            Err(Error::Denied)
        ));
    }
    assert!(matches!(
        login(&pool, a, "user", password()).await,
        Err(Error::Denied)
    ));
    tenant_update(
        &admin,
        a,
        "UPDATE elembra.accounts SET locked_until=now()-interval '1 minute' WHERE tenant_id=$1",
    )
    .await;
    let renewed = login(&pool, a, "user", password()).await.unwrap();
    logout(&pool, a, renewed.expose()).await.unwrap();
    assert_eq!(
        authenticate(&pool, a, renewed.expose()).await,
        Err(Error::Denied)
    );
    tenant_update(&admin,a,"UPDATE elembra.sessions SET issued_at=now()-interval '9 hours',expires_at=now()-interval '1 hour' WHERE tenant_id=$1").await;
    assert_eq!(authenticate(&pool, a, token).await, Err(Error::Denied));
    tenant_update(
        &admin,
        b,
        "UPDATE elembra.tenants SET active=false WHERE tenant_id=$1",
    )
    .await;
    tenant_update(
        &admin,
        b,
        "UPDATE elembra.tenants SET active=true WHERE tenant_id=$1",
    )
    .await;
    assert_eq!(
        authenticate(&pool, b, other.expose()).await,
        Err(Error::Denied)
    );
    let session = login(&pool, a, "user", password()).await.unwrap();
    let replacement = Uuid::new_v4().to_string();
    reset_password(&admin, a, "user", replacement.clone())
        .await
        .unwrap();
    assert_eq!(
        authenticate(&pool, a, session.expose()).await,
        Err(Error::Denied)
    );
    assert!(matches!(
        login(&pool, a, "user", password()).await,
        Err(Error::Denied)
    ));
    login(&pool, a, "user", replacement).await.unwrap();
    reset_password(&admin, a, "user", password()).await.unwrap();
    let key = [9; 32];
    let setup = factors::enroll(&admin, a, "user", &key).await.unwrap();
    let totp = totp_rs::TOTP::from_url(&setup.uri).unwrap();

    assert!(matches!(
        login(&pool, a, "user", password()).await,
        Err(Error::Denied)
    ));
    if std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() % 30 >= 27 {
        std::thread::sleep(std::time::Duration::from_secs(4));
    }
    let code = totp.generate_current().unwrap();
    login_with_factor(&pool, a, "user", password(), Some((&key, &code)))
        .await
        .unwrap();
    assert!(matches!(
        login_with_factor(&pool, a, "user", password(), Some((&key, &code))).await,
        Err(Error::Denied)
    ));
    let recovery = &setup.recovery_codes[0];
    login_with_factor(&pool, a, "user", password(), Some((&key, recovery)))
        .await
        .unwrap();
    assert!(matches!(
        login_with_factor(&pool, a, "user", password(), Some((&key, recovery))).await,
        Err(Error::Denied)
    ));
    tenant_update(&admin,a,"UPDATE elembra.accounts SET issuer='https://id.example.invalid',subject='123' WHERE tenant_id=$1 AND role='manager'").await;
    assert!(matches!(
        login(&pool, a, "admin", password()).await,
        Err(Error::Denied)
    ));
    pool.close().await;
    admin.close().await;
}
