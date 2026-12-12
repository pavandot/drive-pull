use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use url::Url;

use crate::models::{AuthState, AuthStatus, OAuthCredentials};

const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo";
const OAUTH_SCOPES: &str =
    "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredToken {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expiry: DateTime<Utc>,
    pub email: Option<String>,
    pub name: Option<String>,
    #[serde(default)]
    pub expired: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("Google OAuth is not configured yet.")]
    NotConfigured,
    #[error("Please sign in with your Google account first.")]
    SignedOut,
    #[error("Your Google sign-in has expired. Please click 'Sign in again' to reconnect.")]
    Expired,
    #[error("Sign-in was cancelled.")]
    Cancelled,
    #[error("{0}")]
    Message(String),
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    token_type: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleUserInfo {
    email: Option<String>,
    name: Option<String>,
}

pub fn builtin_oauth_credentials() -> Option<OAuthCredentials> {
    let id = option_env!("GOOGLE_CLIENT_ID")
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let secret = option_env!("GOOGLE_CLIENT_SECRET")
        .map(str::trim)
        .filter(|s| !s.is_empty());

    match (id, secret) {
        (Some(client_id), Some(client_secret)) => Some(OAuthCredentials {
            client_id: client_id.to_string(),
            client_secret: client_secret.to_string(),
        }),
        _ => None,
    }
}

pub fn oauth_config_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("oauth_config.json")
}

pub fn token_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("auth_token.json")
}

pub fn rclone_config_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("rclone.conf")
}

pub fn load_oauth_credentials(app_data_dir: &Path) -> Option<OAuthCredentials> {
    if let Some(creds) = builtin_oauth_credentials() {
        return Some(creds);
    }

    if let (Ok(id), Ok(secret)) = (
        std::env::var("GOOGLE_CLIENT_ID"),
        std::env::var("GOOGLE_CLIENT_SECRET"),
    ) {
        let id = id.trim();
        let secret = secret.trim();
        if !id.is_empty() && !secret.is_empty() {
            return Some(OAuthCredentials {
                client_id: id.to_string(),
                client_secret: secret.to_string(),
            });
        }
    }

    let path = oauth_config_path(app_data_dir);
    let raw = fs::read_to_string(path).ok()?;
    let creds: OAuthCredentials = serde_json::from_str(&raw).ok()?;
    if creds.client_id.trim().is_empty() || creds.client_secret.trim().is_empty() {
        return None;
    }
    Some(creds)
}

pub fn save_oauth_credentials(
    app_data_dir: &Path,
    creds: &OAuthCredentials,
) -> Result<(), AuthError> {
    let client_id = creds.client_id.trim();
    let client_secret = creds.client_secret.trim();
    if client_id.is_empty() || client_secret.is_empty() {
        return Err(AuthError::Message(
            "Both Google Client ID and Client Secret are required.".to_string(),
        ));
    }

    fs::create_dir_all(app_data_dir)
        .map_err(|e| AuthError::Message(format!("Could not create app folder: {e}")))?;

    let clean = OAuthCredentials {
        client_id: client_id.to_string(),
        client_secret: client_secret.to_string(),
    };
    let json = serde_json::to_string_pretty(&clean)
        .map_err(|e| AuthError::Message(format!("Failed to serialize OAuth config: {e}")))?;
    write_private_file(&oauth_config_path(app_data_dir), &json)?;
    Ok(())
}

pub fn load_stored_token(app_data_dir: &Path) -> Option<StoredToken> {
    let raw = fs::read_to_string(token_path(app_data_dir)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_stored_token(
    app_data_dir: &Path,
    creds: &OAuthCredentials,
    token: &StoredToken,
) -> Result<(), AuthError> {
    fs::create_dir_all(app_data_dir)
        .map_err(|e| AuthError::Message(format!("Could not create app folder: {e}")))?;

    let json = serde_json::to_string_pretty(token)
        .map_err(|e| AuthError::Message(format!("Failed to serialize token: {e}")))?;
    write_private_file(&token_path(app_data_dir), &json)?;

    if !token.expired {
        write_rclone_conf(app_data_dir, creds, token)?;
    }

    Ok(())
}

pub fn mark_token_expired(app_data_dir: &Path) {
    if let Some(mut token) = load_stored_token(app_data_dir) {
        token.expired = true;
        if let Ok(json) = serde_json::to_string_pretty(&token) {
            let _ = write_private_file(&token_path(app_data_dir), &json);
        }
    }
}

pub fn clear_auth(app_data_dir: &Path) {
    let _ = fs::remove_file(token_path(app_data_dir));
    let _ = fs::remove_file(rclone_config_path(app_data_dir));
}

pub fn write_rclone_conf(
    app_data_dir: &Path,
    creds: &OAuthCredentials,
    token: &StoredToken,
) -> Result<(), AuthError> {
    let rclone_token = serde_json::json!({
        "access_token": token.access_token,
        "token_type": if token.token_type.is_empty() { "Bearer" } else { &token.token_type },
        "refresh_token": token.refresh_token,
        "expiry": token.expiry.to_rfc3339(),
    });

    let conf = format!(
        "[gdrive]\ntype = drive\nclient_id = {}\nclient_secret = {}\nscope = drive.readonly\ntoken = {}\n",
        creds.client_id.trim(),
        creds.client_secret.trim(),
        rclone_token
    );

    write_private_file(&rclone_config_path(app_data_dir), &conf)
}

fn write_private_file(path: &Path, content: &str) -> Result<(), AuthError> {
    fs::write(path, content)
        .map_err(|e| AuthError::Message(format!("Failed to write {}: {e}", path.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Checks current auth state and refreshes the token if needed so the UI always knows
/// immediately if the friend's Google sign-in has expired.
pub async fn check_auth_state(app_data_dir: &Path) -> AuthState {
    let has_builtin = builtin_oauth_credentials().is_some();
    let Some(creds) = load_oauth_credentials(app_data_dir) else {
        return AuthState {
            status: AuthStatus::NotConfigured,
            email: None,
            name: None,
            has_builtin_oauth: has_builtin,
            message: Some(
                "Google OAuth credentials are not configured in this build yet.".to_string(),
            ),
        };
    };

    let Some(token) = load_stored_token(app_data_dir) else {
        return AuthState {
            status: AuthStatus::SignedOut,
            email: None,
            name: None,
            has_builtin_oauth: has_builtin,
            message: None,
        };
    };

    if token.expired {
        return AuthState {
            status: AuthStatus::Expired,
            email: token.email,
            name: token.name,
            has_builtin_oauth: has_builtin,
            message: Some(
                "Your Google sign-in expired. Click below to sign in again.".to_string(),
            ),
        };
    }

    match ensure_valid_token(app_data_dir).await {
        Ok(valid) => {
            // Ensure rclone.conf stays in sync
            let _ = write_rclone_conf(app_data_dir, &creds, &valid);
            AuthState {
                status: AuthStatus::SignedIn,
                email: valid.email,
                name: valid.name,
                has_builtin_oauth: has_builtin,
                message: None,
            }
        }
        Err(AuthError::Expired) => AuthState {
            status: AuthStatus::Expired,
            email: token.email,
            name: token.name,
            has_builtin_oauth: has_builtin,
            message: Some(
                "Your Google sign-in expired. Click below to sign in again.".to_string(),
            ),
        },
        Err(_) => {
            // Transient network error (e.g. offline at app startup): keep showing SignedIn
            // rather than falsely telling the user their login expired.
            AuthState {
                status: AuthStatus::SignedIn,
                email: token.email,
                name: token.name,
                has_builtin_oauth: has_builtin,
                message: None,
            }
        }
    }
}

/// Ensures we have a fresh access token, refreshing with Google if it expires within 2 minutes.
pub async fn ensure_valid_token(app_data_dir: &Path) -> Result<StoredToken, AuthError> {
    let creds = load_oauth_credentials(app_data_dir).ok_or(AuthError::NotConfigured)?;
    let mut token = load_stored_token(app_data_dir).ok_or(AuthError::SignedOut)?;

    if token.expired {
        return Err(AuthError::Expired);
    }

    let needs_refresh = token.expiry <= Utc::now() + chrono::Duration::seconds(120);
    if !needs_refresh {
        return Ok(token);
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| AuthError::Message(format!("HTTP client error: {e}")))?;

    let resp = client
        .post(GOOGLE_TOKEN_URL)
        .form(&[
            ("client_id", creds.client_id.as_str()),
            ("client_secret", creds.client_secret.as_str()),
            ("refresh_token", token.refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await
        .map_err(|e| {
            AuthError::Message(format!(
                "Could not reach Google to verify your sign-in. Check your internet connection ({e})."
            ))
        })?;

    let status = resp.status();
    let body: GoogleTokenResponse = resp
        .json()
        .await
        .map_err(|e| AuthError::Message(format!("Unexpected response from Google: {e}")))?;

    if !status.is_success() || body.error.is_some() {
        let err_code = body.error.as_deref().unwrap_or("");
        if err_code == "invalid_grant" || status.as_u16() == 401 {
            mark_token_expired(app_data_dir);
            return Err(AuthError::Expired);
        }
        let desc = body
            .error_description
            .or(body.error)
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(AuthError::Message(format!(
            "Google token refresh failed: {desc}"
        )));
    }

    let access_token = body.access_token.ok_or_else(|| {
        AuthError::Message("Google did not return an access token.".to_string())
    })?;
    let expires_in = body.expires_in.unwrap_or(3600);

    token.access_token = access_token;
    if let Some(new_refresh) = body.refresh_token {
        if !new_refresh.is_empty() {
            token.refresh_token = new_refresh;
        }
    }
    if let Some(tt) = body.token_type {
        token.token_type = tt;
    }
    token.expiry = Utc::now() + chrono::Duration::seconds(expires_in);
    token.expired = false;

    save_stored_token(app_data_dir, &creds, &token)?;
    Ok(token)
}

/// Starts the loopback OAuth 2.0 PKCE flow: binds a local port, builds the Google sign-in URL,
/// and returns `(auth_url, future_that_waits_for_callback)`.
pub async fn prepare_oauth_login(
    app_data_dir: &Path,
) -> Result<(String, OAuthPendingFlow), AuthError> {
    let creds = load_oauth_credentials(app_data_dir).ok_or(AuthError::NotConfigured)?;

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| AuthError::Message(format!("Failed to start local sign-in listener: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| AuthError::Message(format!("Failed to read local port: {e}")))?
        .port();

    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let state = random_urlsafe(24);
    let code_verifier = random_urlsafe(48);
    let code_challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()));

    let mut auth_url = Url::parse(GOOGLE_AUTH_URL).expect("valid static URL");
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", &creds.client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", OAUTH_SCOPES)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("code_challenge", &code_challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state);

    Ok((
        auth_url.to_string(),
        OAuthPendingFlow {
            listener,
            creds,
            redirect_uri,
            expected_state: state,
            code_verifier,
            app_data_dir: app_data_dir.to_path_buf(),
        },
    ))
}

pub struct OAuthPendingFlow {
    listener: TcpListener,
    creds: OAuthCredentials,
    redirect_uri: String,
    expected_state: String,
    code_verifier: String,
    app_data_dir: PathBuf,
}

impl OAuthPendingFlow {
    pub async fn complete(
        self,
        mut cancel_rx: oneshot::Receiver<()>,
    ) -> Result<AuthState, AuthError> {
        let code = tokio::select! {
            _ = &mut cancel_rx => {
                return Err(AuthError::Cancelled);
            }
            res = tokio::time::timeout(Duration::from_secs(300), wait_for_oauth_code(&self.listener, &self.expected_state)) => {
                match res {
                    Ok(inner) => inner?,
                    Err(_) => return Err(AuthError::Message("Sign-in timed out after 5 minutes. Please try again.".to_string())),
                }
            }
        };

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(25))
            .build()
            .map_err(|e| AuthError::Message(format!("HTTP client error: {e}")))?;

        let resp = client
            .post(GOOGLE_TOKEN_URL)
            .form(&[
                ("code", code.as_str()),
                ("client_id", self.creds.client_id.as_str()),
                ("client_secret", self.creds.client_secret.as_str()),
                ("redirect_uri", self.redirect_uri.as_str()),
                ("code_verifier", self.code_verifier.as_str()),
                ("grant_type", "authorization_code"),
            ])
            .send()
            .await
            .map_err(|e| {
                AuthError::Message(format!("Could not complete sign-in with Google: {e}"))
            })?;

        let status = resp.status();
        let token_resp: GoogleTokenResponse = resp
            .json()
            .await
            .map_err(|e| AuthError::Message(format!("Invalid token response from Google: {e}")))?;

        if !status.is_success() || token_resp.error.is_some() {
            let desc = token_resp
                .error_description
                .or(token_resp.error)
                .unwrap_or_else(|| format!("HTTP {status}"));
            return Err(AuthError::Message(format!(
                "Google rejected the sign-in: {desc}"
            )));
        }

        let access_token = token_resp.access_token.ok_or_else(|| {
            AuthError::Message("Google did not return an access token.".to_string())
        })?;
        let existing_refresh = load_stored_token(&self.app_data_dir)
            .map(|t| t.refresh_token)
            .filter(|r| !r.is_empty());
        let refresh_token = token_resp
            .refresh_token
            .filter(|r| !r.is_empty())
            .or(existing_refresh)
            .ok_or_else(|| {
                AuthError::Message(
                    "Google did not issue a refresh token. Please try signing in again.".to_string(),
                )
            })?;
        let expires_in = token_resp.expires_in.unwrap_or(3600);

        let userinfo = fetch_userinfo(&client, &access_token).await;

        let stored = StoredToken {
            access_token,
            refresh_token,
            token_type: token_resp
                .token_type
                .unwrap_or_else(|| "Bearer".to_string()),
            expiry: Utc::now() + chrono::Duration::seconds(expires_in),
            email: userinfo.as_ref().and_then(|u| u.email.clone()),
            name: userinfo.as_ref().and_then(|u| u.name.clone()),
            expired: false,
        };

        save_stored_token(&self.app_data_dir, &self.creds, &stored)?;

        Ok(AuthState {
            status: AuthStatus::SignedIn,
            email: stored.email,
            name: stored.name,
            has_builtin_oauth: builtin_oauth_credentials().is_some(),
            message: None,
        })
    }
}

async fn fetch_userinfo(client: &reqwest::Client, access_token: &str) -> Option<GoogleUserInfo> {
    let resp = client
        .get(GOOGLE_USERINFO_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<GoogleUserInfo>().await.ok()
}

async fn wait_for_oauth_code(
    listener: &TcpListener,
    expected_state: &str,
) -> Result<String, AuthError> {
    loop {
        let (mut stream, _) = listener
            .accept()
            .await
            .map_err(|e| AuthError::Message(format!("Local sign-in listener error: {e}")))?;

        let mut buf = vec![0u8; 8192];
        let n = match stream.read(&mut buf).await {
            Ok(0) => continue,
            Ok(n) => n,
            Err(_) => continue,
        };

        let request = String::from_utf8_lossy(&buf[..n]);
        let first_line = request.lines().next().unwrap_or("");
        let path_part = first_line.split_whitespace().nth(1).unwrap_or("/");

        if !path_part.starts_with("/callback") {
            let _ = write_http_response(
                &mut stream,
                "404 Not Found",
                "<html><body>Not found</body></html>",
            )
            .await;
            continue;
        }

        let full_url = format!("http://127.0.0.1{path_part}");
        let parsed = Url::parse(&full_url)
            .map_err(|_| AuthError::Message("Invalid OAuth callback received.".to_string()))?;

        let mut code = None;
        let mut state = None;
        let mut error = None;

        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "code" => code = Some(v.into_owned()),
                "state" => state = Some(v.into_owned()),
                "error" => error = Some(v.into_owned()),
                _ => {}
            }
        }

        if let Some(err) = error {
            let html = callback_html(
                false,
                "Sign-in Cancelled",
                "You can close this tab and try again from DrivePull whenever you're ready.",
            );
            let _ = write_http_response(&mut stream, "200 OK", &html).await;
            if err == "access_denied" {
                return Err(AuthError::Cancelled);
            }
            return Err(AuthError::Message(format!("Google sign-in error: {err}")));
        }

        if state.as_deref() != Some(expected_state) {
            let html = callback_html(
                false,
                "Sign-in Could Not Be Verified",
                "Please close this tab and click Sign in with Google in DrivePull again.",
            );
            let _ = write_http_response(&mut stream, "400 Bad Request", &html).await;
            return Err(AuthError::Message(
                "Sign-in verification failed (state mismatch). Please try again.".to_string(),
            ));
        }

        if let Some(auth_code) = code {
            let html = callback_html(
                true,
                "You're Signed In!",
                "DrivePull is now connected to your Google account. You can close this tab and return to the app.",
            );
            let _ = write_http_response(&mut stream, "200 OK", &html).await;
            return Ok(auth_code);
        }

        let html = callback_html(
            false,
            "Missing Authorization Code",
            "Please close this tab and try signing in again from DrivePull.",
        );
        let _ = write_http_response(&mut stream, "400 Bad Request", &html).await;
        return Err(AuthError::Message(
            "Google did not return an authorization code.".to_string(),
        ));
    }
}

async fn write_http_response(
    stream: &mut tokio::net::TcpStream,
    status: &str,
    body: &str,
) -> std::io::Result<()> {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await
}

fn callback_html(success: bool, title: &str, message: &str) -> String {
    let (accent, icon) = if success {
        ("#16a34a", "&#10003;")
    } else {
        ("#d97706", "!")
    };
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>{title} — DrivePull</title>
  <style>
    body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; background: #f8fafc; color: #0f172a; display: flex; align-items: center; justify-content: center; min-height: 100vh; margin: 0; }}
    .card {{ background: white; border-radius: 16px; box-shadow: 0 10px 30px rgba(15, 23, 42, 0.08); padding: 40px 36px; max-width: 420px; text-align: center; }}
    .badge {{ width: 56px; height: 56px; border-radius: 50%; background: {accent}; color: white; font-size: 28px; font-weight: bold; display: inline-flex; align-items: center; justify-content: center; margin-bottom: 18px; }}
    h1 {{ font-size: 22px; margin: 0 0 10px; }}
    p {{ font-size: 15px; line-height: 1.5; color: #475569; margin: 0; }}
  </style>
</head>
<body>
  <div class="card">
    <div class="badge">{icon}</div>
    <h1>{title}</h1>
    <p>{message}</p>
  </div>
</body>
</html>"#
    )
}

fn random_urlsafe(num_bytes: usize) -> String {
    let mut bytes = vec![0u8; num_bytes];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}
