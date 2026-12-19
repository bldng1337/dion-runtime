use std::collections::HashMap;

use serde::{Deserialize, Serialize};
#[cfg(feature = "type")]
use specta::Type;

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Debug, Clone)]
#[cfg_attr(feature = "type", derive(Type))]
pub struct Account {
    pub domain: String,
    #[cfg_attr(feature = "type", specta(optional))]
    pub user_name: Option<String>,
    #[cfg_attr(feature = "type", specta(optional))]
    pub cover: Option<String>,
    pub auth: AuthData,
    #[cfg_attr(feature = "type", specta(optional))]
    pub creds: Option<AuthCreds>,
}

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[cfg_attr(feature = "type", derive(Type))]
#[serde(tag = "type")]
pub enum AuthCreds {
    Cookies {
        cookies: HashMap<String, Vec<String>>,
    },
    ApiKey {
        key: String,
    },
    UserPass {
        username: String,
        password: String,
    },
    OAuth {
        access_token: String,
        refresh_token: Option<String>,
        /// Unix time in seconds.
        expires_at: Option<u32>,
    },
}

const REDACTED: &str = "<redacted>";

/// Leaves secrets out, so formatting credentials in a log or error never leaks them.
impl std::fmt::Debug for AuthCreds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthCreds::Cookies { cookies } => f
                .debug_struct("Cookies")
                .field("domains", &cookies.keys().collect::<Vec<_>>())
                .finish(),
            AuthCreds::ApiKey { .. } => f.debug_struct("ApiKey").field("key", &REDACTED).finish(),
            AuthCreds::UserPass { username, .. } => f
                .debug_struct("UserPass")
                .field("username", username)
                .field("password", &REDACTED)
                .finish(),
            AuthCreds::OAuth {
                refresh_token,
                expires_at,
                ..
            } => f
                .debug_struct("OAuth")
                .field("access_token", &REDACTED)
                .field("refresh_token", &refresh_token.as_ref().map(|_| REDACTED))
                .field("expires_at", expires_at)
                .finish(),
        }
    }
}

/// flutter_rust_bridge:non_opaque
/// flutter_rust_bridge:unignore
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[cfg_attr(feature = "type", derive(Type))]
#[serde(tag = "type")]
pub enum AuthData {
    Cookie {
        loginpage: String,
        logonpage: String,
    },
    ApiKey,
    UserPass,
    OAuth {
        authorization_url: String,
        token_url: Option<String>,
        client_id: String,
        #[serde(default)]
        client_secret: Option<String>,
        scope: Option<String>,
    },
}

impl std::fmt::Debug for AuthData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthData::Cookie {
                loginpage,
                logonpage,
            } => f
                .debug_struct("Cookie")
                .field("loginpage", loginpage)
                .field("logonpage", logonpage)
                .finish(),
            AuthData::ApiKey => f.write_str("ApiKey"),
            AuthData::UserPass => f.write_str("UserPass"),
            AuthData::OAuth {
                authorization_url,
                token_url,
                client_id,
                client_secret,
                scope,
            } => f
                .debug_struct("OAuth")
                .field("authorization_url", authorization_url)
                .field("token_url", token_url)
                .field("client_id", client_id)
                .field("client_secret", &client_secret.as_ref().map(|_| REDACTED))
                .field("scope", scope)
                .finish(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_leaves_secrets_out() {
        let creds = AuthCreds::OAuth {
            access_token: "hunter2-access".to_string(),
            refresh_token: Some("hunter2-refresh".to_string()),
            expires_at: Some(1),
        };
        let data = AuthData::OAuth {
            authorization_url: "https://a.example".to_string(),
            token_url: None,
            client_id: "id".to_string(),
            client_secret: Some("hunter2-client".to_string()),
            scope: None,
        };
        let pass = AuthCreds::UserPass {
            username: "me".to_string(),
            password: "hunter2-pass".to_string(),
        };
        let printed = format!("{creds:?} {data:?} {pass:?}");
        assert!(!printed.contains("hunter2"), "{printed}");
    }
}
