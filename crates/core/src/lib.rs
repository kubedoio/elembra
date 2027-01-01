#![forbid(unsafe_code)]
pub mod file;
pub mod folder;
pub mod password;
pub type FileId = uuid::Uuid;
pub type FolderId = uuid::Uuid;
pub type UserId = uuid::Uuid;
pub mod file_version;
pub type VersionId = uuid::Uuid;

fn blob_key(tenant: uuid::Uuid, hash: &str) -> Option<String> {
    (hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then(|| format!("{tenant}/blobs/{hash}"))
}

#[test]
fn content_is_scoped_to_one_tenant() {
    let a = uuid::Uuid::new_v4();
    let b = uuid::Uuid::new_v4();
    let digest = "f".repeat(64);
    assert_ne!(blob_key(a, &digest), blob_key(b, &digest));
    assert!(blob_key(a, &"/".repeat(64)).is_none());
}
