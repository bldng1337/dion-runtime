use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, anyhow, bail};
use dion_runtime::data::auth::{Account, AuthCreds, AuthData};
use dion_runtime::store::ExtensionStore;
use reqwest::{StatusCode, header};

use crate::extension::container::InnerExtension;

const EXPIRY_MARGIN_SECS: u64 = 60;

#[derive(Debug, PartialEq)]
pub(crate) struct RefreshGrant {
    token_url: String,
    client_id: String,
    client_secret: Option<String>,
    refresh_token: String,
}

pub(crate) fn due_refresh(account: &Account, now: u64) -> Option<RefreshGrant> {
    let Some(AuthCreds::OAuth {
        refresh_token: Some(refresh_token),
        expires_at: Some(expires_at),
        ..
    }) = &account.creds
    else {
        return None;
    };
    let AuthData::OAuth {
        token_url: Some(token_url),
        client_id,
        client_secret,
        ..
    } = &account.auth
    else {
        return None;
    };
    if u64::from(*expires_at) > now + EXPIRY_MARGIN_SECS {
        return None;
    }
    Some(RefreshGrant {
        token_url: token_url.clone(),
        client_id: client_id.clone(),
        client_secret: client_secret.clone(),
        refresh_token: refresh_token.clone(),
    })
}

pub(crate) fn parse_token_response(
    body: &str,
    previous_refresh_token: &str,
    now: u64,
) -> Result<AuthCreds> {
    let json: serde_json::Value = serde_json::from_str(body)?;
    let access_token = json
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| anyhow!("Token response has no access_token"))?;
    let refresh_token = json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
        .unwrap_or(previous_refresh_token);
    // Some servers send expires_in as a string.
    let expires_in = json.get("expires_in").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_f64().map(|f| f as u64))
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
    });
    Ok(AuthCreds::OAuth {
        access_token: access_token.to_string(),
        refresh_token: Some(refresh_token.to_string()),
        expires_at: expires_in.map(|secs| u32::try_from(now + secs).unwrap_or(u32::MAX)),
    })
}

enum RefreshError {
    Rejected(anyhow::Error),
    Failed(anyhow::Error),
}

async fn request_refresh(
    data: &InnerExtension,
    grant: &RefreshGrant,
    now: u64,
) -> Result<AuthCreds, RefreshError> {
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", grant.refresh_token.as_str()),
        ("client_id", grant.client_id.as_str()),
    ];
    if let Some(secret) = &grant.client_secret {
        form.push(("client_secret", secret.as_str()));
    }
    let response = data
        .network
        .nclient
        .post(&grant.token_url)
        .header(header::ACCEPT, "application/json")
        .form(&form)
        .send()
        .await
        .map_err(|e| RefreshError::Failed(e.into()))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| RefreshError::Failed(e.into()))?;
    if status == StatusCode::BAD_REQUEST || status == StatusCode::UNAUTHORIZED {
        return Err(RefreshError::Rejected(anyhow!(
            "Token endpoint refused the refresh ({status}): {body}"
        )));
    }
    if !status.is_success() {
        return Err(RefreshError::Failed(anyhow!(
            "Token endpoint answered {status}"
        )));
    }
    parse_token_response(&body, &grant.refresh_token, now).map_err(RefreshError::Failed)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

pub(crate) async fn current_creds(
    data: &InnerExtension,
    domain: &str,
) -> Result<Option<AuthCreds>> {
    let account = |store: &ExtensionStore| {
        store
            .auth
            .get_accounts()
            .iter()
            .find(|acc| acc.domain == domain)
            .cloned()
            .ok_or_else(|| anyhow!("Account for domain {domain} not found"))
    };
    let current = account(&*data.store.read().await)?;
    if due_refresh(&current, unix_now()).is_none() {
        return Ok(current.creds);
    }
    let _guard = data.oauth_refresh.lock().await;
    let current = account(&*data.store.read().await)?;
    let now = unix_now();
    let Some(grant) = due_refresh(&current, now) else {
        return Ok(current.creds);
    };
    let renewed = match request_refresh(data, &grant, now).await {
        Ok(creds) => Some(creds),
        Err(RefreshError::Rejected(err)) => {
            log::warn!("Signing out of {domain}: {err:#}");
            None
        }
        Err(RefreshError::Failed(err)) => {
            log::warn!("Could not refresh the token for {domain}: {err:#}");
            return Ok(current.creds);
        }
    };
    let auth = {
        let mut store = data.store.write().await;
        let Some(account) = store.auth.get_mut(domain) else {
            bail!("Account for domain {domain} not found");
        };
        // Signed out or signed in anew meanwhile: that wins over this refresh.
        if account.creds != current.creds {
            return Ok(account.creds.clone());
        }
        account.creds = renewed.clone();
        store.auth.clone()
    };
    if let Err(err) = auth.save_state(data.client.as_ref()).await {
        log::warn!("Failed to persist the refreshed token for {domain}: {err:#}");
    }
    Ok(renewed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(expires_at: Option<u32>, refresh: Option<&str>, token_url: Option<&str>) -> Account {
        Account {
            domain: "example.com".to_string(),
            user_name: None,
            cover: None,
            auth: AuthData::OAuth {
                authorization_url: "https://example.com/authorize".to_string(),
                token_url: token_url.map(str::to_string),
                client_id: "client".to_string(),
                client_secret: None,
                scope: None,
            },
            creds: Some(AuthCreds::OAuth {
                access_token: "access".to_string(),
                refresh_token: refresh.map(str::to_string),
                expires_at,
            }),
        }
    }

    #[test]
    fn refreshes_only_renewable_tokens_close_to_expiry() {
        let url = Some("https://example.com/token");
        assert!(due_refresh(&account(Some(1_000), Some("r"), url), 1_000).is_some());
        assert!(due_refresh(&account(Some(1_050), Some("r"), url), 1_000).is_some());
        assert!(due_refresh(&account(Some(2_000), Some("r"), url), 1_000).is_none());
        assert!(due_refresh(&account(None, Some("r"), url), 1_000).is_none());
        assert!(due_refresh(&account(Some(1_000), None, url), 1_000).is_none());
        assert!(due_refresh(&account(Some(1_000), Some("r"), None), 1_000).is_none());
    }

    #[test]
    fn token_response_keeps_the_old_refresh_token_when_none_is_sent() {
        let creds = parse_token_response(
            r#"{"access_token":"new","expires_in":"3600"}"#,
            "old-refresh",
            100,
        )
        .unwrap();
        assert_eq!(
            creds,
            AuthCreds::OAuth {
                access_token: "new".to_string(),
                refresh_token: Some("old-refresh".to_string()),
                expires_at: Some(3_700),
            }
        );
        let rotated = parse_token_response(
            r#"{"access_token":"new","refresh_token":"next","expires_in":60}"#,
            "old-refresh",
            100,
        )
        .unwrap();
        assert!(matches!(
            rotated,
            AuthCreds::OAuth { refresh_token: Some(r), expires_at: Some(160), .. } if r == "next"
        ));
        assert!(parse_token_response(r#"{"error":"invalid_grant"}"#, "r", 0).is_err());
    }
}
