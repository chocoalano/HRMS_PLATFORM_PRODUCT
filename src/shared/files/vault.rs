//! Files on the private disk, encrypted with the application's key: whoever copies the folder
//! without the key reads nothing. The folder has to be backed up with the databases.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::{crypt, storage, str};

/// Above what the largest upload becomes once encoded and encrypted.
const LARGEST: u64 = 20 * 1024 * 1024;

/// Keeps the contents under a new name in the folder, and returns its path. The name says nothing
/// of whom or what it is.
pub async fn put(folder: &str, contents: &[u8]) -> laravel::Result<String> {
    let path = format!("{folder}/{}", str::uuid());
    let sealed = crypt::encrypt_string(&STANDARD.encode(contents))?;
    storage::disk("local")?.put(&path, sealed).await?;

    Ok(path)
}

pub async fn get(path: &str) -> laravel::Result<Vec<u8>> {
    let sealed = storage::disk("local")?.get_with_limit(path, LARGEST).await?;
    let sealed = std::str::from_utf8(&sealed)?;
    let encoded = crypt::decrypt_string(sealed)?;

    Ok(STANDARD.decode(encoded)?)
}

pub async fn delete(path: &str) -> laravel::Result<()> {
    storage::disk("local")?.delete(path).await?;

    Ok(())
}
