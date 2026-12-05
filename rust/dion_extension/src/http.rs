use anyhow::{Result, bail};

/// Largest response body an extension's `fetch` may receive.
pub const MAX_FETCH_BYTES: usize = 256 * 1024 * 1024;
/// Largest extension bundle or repository index downloaded during installs.
pub const MAX_DOWNLOAD_BYTES: usize = 64 * 1024 * 1024;

/// Reads a response body, failing once it grows past `max` bytes instead of
/// buffering whatever the server sends.
pub async fn read_body(mut response: reqwest::Response, max: usize) -> Result<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|len| len > max as u64)
    {
        bail!("Response from {} exceeds {max} bytes", response.url());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > max {
            bail!("Response from {} exceeds {max} bytes", response.url());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub async fn read_text(response: reqwest::Response, max: usize) -> Result<String> {
    let body = read_body(response, max).await?;
    Ok(String::from_utf8(body)
        .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned()))
}
