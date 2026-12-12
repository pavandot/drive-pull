use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::sync::oneshot;
use url::Url;

use crate::models::{AuthState, AuthStatus, OAuthCredentials};
use crate::rclone::{is_auth_expired_text, resolve_rclone_binary};

const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo";
const GOOGLE_DRIVE_ABOUT_URL: &str =
    "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress,displayName)";
const OAUTH_SCOPES: &str =
    "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile";

/// Base64 of `{"scope":"drive.readonly"}` passed to `rclone authorize "drive"`.
const RCLONE_DRIVE_READONLY_CONFIG_B64: &str = "eyJzY29wZSI6ImRyaXZlLnJlYWRvbmx5In0";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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
    #[serde(default)]
    pub uses_rclone_builtin: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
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
struct RcloneTokenJson {
    access_token: String,
    #[serde(default)]
    token_type: String,
    #[serde(default)]
    refresh_token: String,
    expiry: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
struct GoogleUserInfo {
    email: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DriveAboutResponse {
    user: Option<DriveAboutUser>,
}

#[derive(Debug, Deserialize)]
struct DriveAboutUser {
    #[serde(rename = "emailAddress")]
    email_address: Option<String>,
    #[serde(rename = "displayName")]
    display_name: Option<String>,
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
    creds: Option<&OAuthCredentials>,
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
    creds: Option<&OAuthCredentials>,
    token: &StoredToken,
) -> Result<(), AuthError> {
    let rclone_token = serde_json::json!({
        "access_token": token.access_token,
        "token_type": if token.token_type.is_empty() { "Bearer" } else { &token.token_type },
        "refresh_token": token.refresh_token,
        "expiry": token.expiry.to_rfc3339(),
    });

    let conf = match creds {
        Some(c) if !token.uses_rclone_builtin => format!(
            "[gdrive]\ntype = drive\nclient_id = {}\nclient_secret = {}\nscope = drive.readonly\ntoken = {}\n",
            c.client_id.trim(),
            c.client_secret.trim(),
            rclone_token
        ),
        _ => format!(
            "[gdrive]\ntype = drive\nscope = drive.readonly\ntoken = {}\n",
            rclone_token
        ),
    };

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

/// Checks current auth state and refreshes the token if needed.
/// Never requires manual OAuth Client ID setup — defaults to rclone's built-in Google-verified OAuth.
pub async fn check_auth_state(app_data_dir: &Path) -> AuthState {
    let creds = load_oauth_credentials(app_data_dir);
    let has_builtin = true;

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
            message: Some("Sign-in expired. Click below to reconnect.".to_string()),
        };
    }

    match ensure_valid_token(app_data_dir).await {
        Ok(valid) => {
            let _ = write_rclone_conf(app_data_dir, creds.as_ref(), &valid);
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
            message: Some("Sign-in expired. Click below to reconnect.".to_string()),
        },
        Err(_) => AuthState {
            status: AuthStatus::SignedIn,
            email: token.email,
            name: token.name,
            has_builtin_oauth: has_builtin,
            message: None,
        },
    }
}

/// Ensures we have a fresh access token, refreshing automatically via either rclone's built-in
/// OAuth client or custom Google OAuth credentials.
pub async fn ensure_valid_token(app_data_dir: &Path) -> Result<StoredToken, AuthError> {
    let mut token = load_stored_token(app_data_dir).ok_or(AuthError::SignedOut)?;

    if token.expired {
        return Err(AuthError::Expired);
    }

    let needs_refresh = token.expiry <= Utc::now() + chrono::Duration::seconds(120);
    if !needs_refresh {
        return Ok(token);
    }

    if token.uses_rclone_builtin {
        return refresh_via_rclone(app_data_dir, token).await;
    }

    let Some(creds) = load_oauth_credentials(app_data_dir) else {
        // Fallback: if custom credentials are gone, ask rclone to refresh
        token.uses_rclone_builtin = true;
        return refresh_via_rclone(app_data_dir, token).await;
    };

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
                "Could not reach Google. Check your internet connection ({e})."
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

    save_stored_token(app_data_dir, Some(&creds), &token)?;
    Ok(token)
}

/// Refreshes a token issued by rclone's built-in Google OAuth client by running `rclone about`,
/// which automatically refreshes and updates `rclone.conf` in-place.
async fn refresh_via_rclone(
    app_data_dir: &Path,
    mut token: StoredToken,
) -> Result<StoredToken, AuthError> {
    let rclone_bin = resolve_rclone_binary().map_err(AuthError::Message)?;
    let conf_path = rclone_config_path(app_data_dir);
    if !conf_path.is_file() {
        write_rclone_conf(app_data_dir, None, &token)?;
    }

    let mut cmd = Command::new(&rclone_bin);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(Stdio::null())
        .args(["about", "gdrive:", "--json", "--config"])
        .arg(&conf_path)
        .args(["--retries", "1", "--low-level-retries", "2"]);

    let output = tokio::time::timeout(Duration::from_secs(25), cmd.output())
        .await
        .map_err(|_| AuthError::Message("Timed out contacting Google Drive.".to_string()))?
        .map_err(|e| AuthError::Message(format!("Failed to run rclone: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if is_auth_expired_text(&stderr) {
            mark_token_expired(app_data_dir);
            return Err(AuthError::Expired);
        }
        return Err(AuthError::Message(format!(
            "Could not refresh Google session: {}",
            stderr.trim()
        )));
    }

    if let Ok(conf_text) = fs::read_to_string(&conf_path) {
        if let Some(refreshed) = parse_token_from_rclone_conf(&conf_text) {
            token.access_token = refreshed.access_token;
            if !refreshed.refresh_token.is_empty() {
                token.refresh_token = refreshed.refresh_token;
            }
            if !refreshed.token_type.is_empty() {
                token.token_type = refreshed.token_type;
            }
            token.expiry = refreshed.expiry;
            token.expired = false;
            save_stored_token(app_data_dir, None, &token)?;
        }
    }

    Ok(token)
}

/// Runs the zero-config Google OAuth browser flow using bundled `rclone authorize`.
/// Calls `open_url` with the local auth URL so the user's default browser opens immediately.
pub async fn sign_in_with_rclone<F>(
    app_data_dir: &Path,
    mut cancel_rx: oneshot::Receiver<()>,
    open_url: F,
) -> Result<AuthState, AuthError>
where
    F: FnOnce(&str) -> Result<(), String>,
{
    let rclone_bin = resolve_rclone_binary().map_err(AuthError::Message)?;
    fs::create_dir_all(app_data_dir)
        .map_err(|e| AuthError::Message(format!("Could not create app folder: {e}")))?;

    let conf_path = rclone_config_path(app_data_dir);
    let mut cmd = Command::new(&rclone_bin);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args([
            "authorize",
            "drive",
            RCLONE_DRIVE_READONLY_CONFIG_B64,
            "--auth-no-open-browser",
            "--config",
        ])
        .arg(&conf_path);

    let mut child = cmd
        .spawn()
        .map_err(|e| AuthError::Message(format!("Could not start sign-in helper: {e}")))?;

    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AuthError::Message("Failed to capture sign-in output.".to_string()))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| AuthError::Message("Failed to capture sign-in token.".to_string()))?;

    let mut stderr_lines = BufReader::new(stderr).lines();
    let mut auth_url: Option<String> = None;
    let mut stderr_log = String::new();

    // Wait up to 15 seconds for rclone to print the local browser auth link
    let find_url_res = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            tokio::select! {
                _ = &mut cancel_rx => {
                    return Err(AuthError::Cancelled);
                }
                line_res = stderr_lines.next_line() => {
                    match line_res {
                        Ok(Some(line)) => {
                            stderr_log.push_str(&line);
                            stderr_log.push('\n');
                            if let Some(url) = extract_rclone_auth_url(&line) {
                                auth_url = Some(url);
                                return Ok(());
                            }
                        }
                        Ok(None) => return Ok(()),
                        Err(e) => return Err(AuthError::Message(format!("Sign-in error: {e}"))),
                    }
                }
            }
        }
    })
    .await;

    match find_url_res {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            let _ = child.kill().await;
            return Err(e);
        }
        Err(_) => {
            let _ = child.kill().await;
            return Err(AuthError::Message(
                "Sign-in helper took too long to start. Please try again.".to_string(),
            ));
        }
    }

    let Some(url) = auth_url else {
        let _ = child.kill().await;
        return Err(AuthError::Message(format!(
            "Could not start browser sign-in: {}",
            stderr_log.trim()
        )));
    };

    if let Err(e) = open_url(&url) {
        let _ = child.kill().await;
        return Err(AuthError::Message(e));
    }

    // Drain remaining stderr in background so rclone never blocks on a full pipe
    let stderr_drain = tokio::spawn(async move {
        let mut rest = String::new();
        while let Ok(Some(line)) = stderr_lines.next_line().await {
            rest.push_str(&line);
            rest.push('\n');
        }
        rest
    });

    let stdout_read = tokio::spawn(async move {
        let mut buf = String::new();
        let _ = stdout.read_to_string(&mut buf).await;
        buf
    });

    // Wait for the user to finish Google sign-in in their browser (5 min timeout)
    let wait_status = tokio::select! {
        _ = &mut cancel_rx => {
            let _ = child.kill().await;
            return Err(AuthError::Cancelled);
        }
        res = tokio::time::timeout(Duration::from_secs(300), child.wait()) => {
            match res {
                Ok(Ok(status)) => status,
                Ok(Err(e)) => return Err(AuthError::Message(format!("Sign-in interrupted: {e}"))),
                Err(_) => {
                    let _ = child.kill().await;
                    return Err(AuthError::Message("Sign-in timed out. Please try again.".to_string()));
                }
            }
        }
    };

    let stdout_text = stdout_read.await.unwrap_or_default();
    let extra_stderr = stderr_drain.await.unwrap_or_default();
    stderr_log.push_str(&extra_stderr);

    if !wait_status.success() {
        return Err(AuthError::Message(format!(
            "Google sign-in did not complete: {}",
            stderr_log.lines().last().unwrap_or("cancelled or failed")
        )));
    }

    let parsed = extract_rclone_token_json(&stdout_text).ok_or_else(|| {
        AuthError::Message(
            "Sign-in completed, but no token was returned. Please try again.".to_string(),
        )
    })?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .ok();
    let (email, name) = match client {
        Some(ref c) => fetch_drive_about_user(c, &parsed.access_token).await,
        None => (None, None),
    };

    let stored = StoredToken {
        access_token: parsed.access_token,
        refresh_token: parsed.refresh_token,
        token_type: if parsed.token_type.is_empty() {
            "Bearer".to_string()
        } else {
            parsed.token_type
        },
        expiry: parsed.expiry,
        email: email.clone(),
        name: name.clone(),
        expired: false,
        uses_rclone_builtin: true,
    };

    save_stored_token(app_data_dir, None, &stored)?;

    Ok(AuthState {
        status: AuthStatus::SignedIn,
        email,
        name,
        has_builtin_oauth: true,
        message: None,
    })
}

/// Starts direct PKCE loopback OAuth when custom `GOOGLE_CLIENT_ID` / `GOOGLE_CLIENT_SECRET`
/// are explicitly provided.
pub async fn prepare_custom_oauth_login(
    app_data_dir: &Path,
    creds: OAuthCredentials,
) -> Result<(String, OAuthPendingFlow), AuthError> {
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
                    Err(_) => return Err(AuthError::Message("Sign-in timed out. Please try again.".to_string())),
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
            uses_rclone_builtin: false,
        };

        save_stored_token(&self.app_data_dir, Some(&self.creds), &stored)?;

        Ok(AuthState {
            status: AuthStatus::SignedIn,
            email: stored.email,
            name: stored.name,
            has_builtin_oauth: true,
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

async fn fetch_drive_about_user(
    client: &reqwest::Client,
    access_token: &str,
) -> (Option<String>, Option<String>) {
    let Ok(resp) = client
        .get(GOOGLE_DRIVE_ABOUT_URL)
        .bearer_auth(access_token)
        .send()
        .await
    else {
        return (None, None);
    };
    if !resp.status().is_success() {
        return (None, None);
    }
    match resp.json::<DriveAboutResponse>().await {
        Ok(about) => match about.user {
            Some(u) => (u.email_address, u.display_name),
            None => (None, None),
        },
        Err(_) => (None, None),
    }
}

pub fn extract_rclone_auth_url(line: &str) -> Option<String> {
    let idx = line.find("http://127.0.0.1:")?;
    let rest = &line[idx..];
    let end = rest
        .find(|c: char| c.is_whitespace())
        .unwrap_or(rest.len());
    let candidate = &rest[..end];
    if candidate.contains("/auth") {
        Some(candidate.to_string())
    } else {
        None
    }
}

fn extract_rclone_token_json(stdout: &str) -> Option<RcloneTokenJson> {
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('{') && trimmed.ends_with('}') && trimmed.contains("access_token") {
            if let Ok(parsed) = serde_json::from_str::<RcloneTokenJson>(trimmed) {
                return Some(parsed);
            }
        }
    }
    None
}

fn parse_token_from_rclone_conf(conf_text: &str) -> Option<RcloneTokenJson> {
    for line in conf_text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("token") {
            let rest = rest.trim_start();
            if let Some(json_str) = rest.strip_prefix('=') {
                if let Ok(parsed) = serde_json::from_str::<RcloneTokenJson>(json_str.trim()) {
                    return Some(parsed);
                }
            }
        }
    }
    None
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
            let html = callback_html(false, "Sign-in Cancelled", "You can close this tab.");
            let _ = write_http_response(&mut stream, "200 OK", &html).await;
            if err == "access_denied" {
                return Err(AuthError::Cancelled);
            }
            return Err(AuthError::Message(format!("Google sign-in error: {err}")));
        }

        if state.as_deref() != Some(expected_state) {
            let html = callback_html(false, "Verification Failed", "Close this tab and try again.");
            let _ = write_http_response(&mut stream, "400 Bad Request", &html).await;
            return Err(AuthError::Message(
                "Sign-in verification failed. Please try again.".to_string(),
            ));
        }

        if let Some(auth_code) = code {
            let html = callback_html(true, "Signed In", "You can close this tab and return to DrivePull.");
            let _ = write_http_response(&mut stream, "200 OK", &html).await;
            return Ok(auth_code);
        }

        let html = callback_html(false, "Sign-in Incomplete", "Close this tab and try again.");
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
    .card {{ background: white; border-radius: 16px; box-shadow: 0 10px 30px rgba(15, 23, 42, 0.08); padding: 40px 36px; max-width: 380px; text-align: center; }}
    .badge {{ width: 52px; height: 52px; border-radius: 50%; background: {accent}; color: white; font-size: 26px; font-weight: bold; display: inline-flex; align-items: center; justify-content: center; margin-bottom: 16px; }}
    h1 {{ font-size: 20px; margin: 0 0 8px; }}
    p {{ font-size: 14px; line-height: 1.5; color: #475569; margin: 0; }}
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_rclone_auth_url_from_notice() {
        let line = "2026/12/12 22:04:16 NOTICE: Please go to the following link: http://127.0.0.1:53682/auth?state=DiLDldqyTGWSS4eiIKSZtw";
        assert_eq!(
            extract_rclone_auth_url(line).as_deref(),
            Some("http://127.0.0.1:53682/auth?state=DiLDldqyTGWSS4eiIKSZtw")
        );
    }

    #[test]
    fn extracts_rclone_token_from_stdout() {
        let out = "Paste the following into your remote machine --->\n{\"access_token\":\"ya29.abc\",\"token_type\":\"Bearer\",\"refresh_token\":\"1//xyz\",\"expiry\":\"2026-12-12T23:00:00Z\"}\n<---End paste\n";
        let tok = extract_rclone_token_json(out).expect("should parse token");
        assert_eq!(tok.access_token, "ya29.abc");
        assert_eq!(tok.refresh_token, "1//xyz");
    }

    #[test]
    fn parses_refreshed_token_from_rclone_conf() {
        let conf = "[gdrive]\ntype = drive\nscope = drive.readonly\ntoken = {\"access_token\":\"ya29.new\",\"token_type\":\"Bearer\",\"refresh_token\":\"1//xyz\",\"expiry\":\"2026-12-12T23:30:00Z\"}\n";
        let tok = parse_token_from_rclone_conf(conf).expect("should parse conf token");
        assert_eq!(tok.access_token, "ya29.new");
    }
}
