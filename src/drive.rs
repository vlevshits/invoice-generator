use crate::db::Db;
use crate::models::{InvoiceFilter, InvoicePayload};
use crate::templates;
use crate::typst;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleOAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: u64,
}

pub fn default_google_client_id() -> String {
    std::env::var("GOOGLE_CLIENT_ID")
        .or_else(|_| std::env::var("VITE_GOOGLE_CLIENT_ID"))
        .ok()
        .or_else(|| option_env!("VITE_GOOGLE_CLIENT_ID").map(str::to_string))
        .unwrap_or_default()
        .trim()
        .to_string()
}

pub fn default_google_client_secret() -> String {
    std::env::var("GOOGLE_CLIENT_SECRET")
        .or_else(|_| std::env::var("VITE_GOOGLE_CLIENT_SECRET"))
        .ok()
        .or_else(|| option_env!("VITE_GOOGLE_CLIENT_SECRET").map(str::to_string))
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn generate_pkce_pair() -> (String, String) {
    let mut raw = [0u8; 48];
    rand::rng().fill_bytes(&mut raw);
    let verifier = URL_SAFE_NO_PAD.encode(raw);
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let hash = hasher.finalize();
    let challenge = URL_SAFE_NO_PAD.encode(hash);
    (verifier, challenge)
}

pub async fn start_google_oauth(
    client_id: String,
    client_secret: Option<String>,
) -> Result<GoogleOAuthTokens, String> {
    let client_id = client_id.trim().to_string();
    if client_id.is_empty() {
        return Err("Google OAuth Client ID is empty. Please configure it in Settings or .env.".to_string());
    }

    let port = 9876;
    let redirect_uri = format!("http://127.0.0.1:{}/callback", port);
    let server = tiny_http::Server::http(format!("127.0.0.1:{}", port))
        .map_err(|e| format!("Failed to bind local loopback server: {}", e))?;

    let (code_verifier, code_challenge) = generate_pkce_pair();
    let scope = "https://www.googleapis.com/auth/drive.file";

    let mut auth_url = url::Url::parse("https://accounts.google.com/o/oauth2/v2/auth")
        .map_err(|e| e.to_string())?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", &client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", scope)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("code_challenge", &code_challenge)
        .append_pair("code_challenge_method", "S256");

    let _ = open::that(auth_url.as_str());

    let code = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let mut auth_code = None;
        if let Ok(Some(request)) = server.recv_timeout(Duration::from_secs(60)) {
            let url_str = request.url().to_string();
            if let Ok(parsed_url) = url::Url::parse(&format!("http://localhost{}", url_str)) {
                for (k, v) in parsed_url.query_pairs() {
                    if k == "code" {
                        auth_code = Some(v.to_string());
                        break;
                    }
                }
            }

            let response_html = "<html><body style='font-family:sans-serif;text-align:center;padding-top:50px;'><h2>Google Drive Authorization Successful!</h2><p>You may now close this browser tab and return to the Invoice Generator app.</p></body></html>";
            let mut response = tiny_http::Response::from_string(response_html);
            if let Ok(header) = tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"text/html"[..]) {
                response = response.with_header(header);
            }
            let _ = request.respond(response);
        }

        auth_code.ok_or_else(|| {
            "Google Drive login timed out or was closed in the browser. Click 'Sign in with Google Drive' to try again."
                .to_string()
        })
    })
    .await
    .map_err(|e| format!("OAuth task join error: {}", e))??;

    let client = reqwest::Client::new();
    let mut params = vec![
        ("client_id", client_id),
        ("code", code),
        ("grant_type", "authorization_code".to_string()),
        ("redirect_uri", redirect_uri),
        ("code_verifier", code_verifier),
    ];

    if let Some(secret) = client_secret.filter(|s| !s.trim().is_empty()) {
        params.push(("client_secret", secret.trim().to_string()));
    }

    let token_resp = client
        .post("https://oauth2.googleapis.com/token")
        .form(&params)
        .send()
        .await
        .map_err(|e| format!("Failed to request tokens from Google: {}", e))?;

    if !token_resp.status().is_success() {
        let err_text = token_resp.text().await.unwrap_or_default();
        return Err(format!("Google OAuth token error: {}", err_text));
    }

    token_resp
        .json::<GoogleOAuthTokens>()
        .await
        .map_err(|e| format!("Failed to parse Google OAuth tokens: {}", e))
}

pub async fn get_or_create_drive_folder(
    client: &reqwest::Client,
    access_token: &str,
    folder_name: &str,
) -> Result<String, String> {
    let q = format!(
        "name = '{}' and mimeType = 'application/vnd.google-apps.folder' and trashed = false",
        folder_name.replace('\'', "\\'")
    );

    let search_res = client
        .get("https://www.googleapis.com/drive/v3/files")
        .bearer_auth(access_token)
        .query(&[("q", q.as_str()), ("fields", "files(id, name)")])
        .send()
        .await
        .map_err(|e| format!("Folder search request failed: {}", e))?;

    if search_res.status().is_success() {
        let json: serde_json::Value = search_res
            .json()
            .await
            .map_err(|e| format!("Failed to parse search response: {}", e))?;
        if let Some(id) = json
            .get("files")
            .and_then(|f| f.as_array())
            .and_then(|arr| arr.first())
            .and_then(|first| first.get("id"))
            .and_then(|i| i.as_str())
        {
            return Ok(id.to_string());
        }
    }

    let create_payload = serde_json::json!({
        "name": folder_name,
        "mimeType": "application/vnd.google-apps.folder"
    });

    let create_res = client
        .post("https://www.googleapis.com/drive/v3/files")
        .bearer_auth(access_token)
        .json(&create_payload)
        .send()
        .await
        .map_err(|e| format!("Folder creation request failed: {}", e))?;

    if !create_res.status().is_success() {
        let err = create_res.text().await.unwrap_or_default();
        return Err(format!("Drive API folder creation error: {}", err));
    }

    let created_json: serde_json::Value = create_res
        .json()
        .await
        .map_err(|e| format!("Failed to parse created folder response: {}", e))?;

    created_json
        .get("id")
        .and_then(|i| i.as_str())
        .map(str::to_string)
        .ok_or_else(|| "No folder ID returned from Drive API".to_string())
}

async fn upsert_drive_file(
    client: &reqwest::Client,
    access_token: &str,
    folder_id: &str,
    file_name: &str,
    upload_mime: &str,
    target_mime: &str,
    file_bytes: &[u8],
) -> Result<String, String> {
    let q = format!(
        "'{}' in parents and name = '{}' and trashed = false",
        folder_id,
        file_name.replace('\'', "\\'")
    );

    let search_res = client
        .get("https://www.googleapis.com/drive/v3/files")
        .bearer_auth(access_token)
        .query(&[("q", q.as_str()), ("fields", "files(id, name)")])
        .send()
        .await
        .map_err(|e| format!("File search request failed: {}", e))?;

    let mut existing_id: Option<String> = None;
    if search_res.status().is_success() {
        if let Ok(json) = search_res.json::<serde_json::Value>().await {
            if let Some(id) = json
                .get("files")
                .and_then(|f| f.as_array())
                .and_then(|arr| arr.first())
                .and_then(|first| first.get("id"))
                .and_then(|i| i.as_str())
            {
                existing_id = Some(id.to_string());
            }
        }
    }

    let boundary = "foo_bar_baz_upsert_boundary";
    let mut body = Vec::new();

    if let Some(ref file_id) = existing_id {
        let metadata = serde_json::json!({
            "name": file_name,
            "mimeType": target_mime
        });
        body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
        body.extend_from_slice(b"Content-Type: application/json; charset=UTF-8\r\n\r\n");
        body.extend_from_slice(metadata.to_string().as_bytes());
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
        body.extend_from_slice(format!("Content-Type: {}\r\n\r\n", upload_mime).as_bytes());
        body.extend_from_slice(file_bytes);
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(format!("--{}--\r\n", boundary).as_bytes());

        let patch_url = format!(
            "https://www.googleapis.com/upload/drive/v3/files/{}?uploadType=multipart",
            file_id
        );
        let res = client
            .patch(&patch_url)
            .bearer_auth(access_token)
            .header(
                "Content-Type",
                format!("multipart/related; boundary={}", boundary),
            )
            .body(body)
            .send()
            .await
            .map_err(|e| format!("Drive API update failed: {}", e))?;

        if !res.status().is_success() {
            let err = res.text().await.unwrap_or_default();
            return Err(format!("Drive API file update error: {}", err));
        }
        Ok(res.text().await.unwrap_or_default())
    } else {
        let metadata = serde_json::json!({
            "name": file_name,
            "mimeType": target_mime,
            "parents": [folder_id]
        });
        body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
        body.extend_from_slice(b"Content-Type: application/json; charset=UTF-8\r\n\r\n");
        body.extend_from_slice(metadata.to_string().as_bytes());
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(format!("--{}\r\n", boundary).as_bytes());
        body.extend_from_slice(format!("Content-Type: {}\r\n\r\n", upload_mime).as_bytes());
        body.extend_from_slice(file_bytes);
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(format!("--{}--\r\n", boundary).as_bytes());

        let res = client
            .post("https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart")
            .bearer_auth(access_token)
            .header(
                "Content-Type",
                format!("multipart/related; boundary={}", boundary),
            )
            .body(body)
            .send()
            .await
            .map_err(|e| format!("Drive API creation failed: {}", e))?;

        if !res.status().is_success() {
            let err = res.text().await.unwrap_or_default();
            return Err(format!("Drive API file creation error: {}", err));
        }
        Ok(res.text().await.unwrap_or_default())
    }
}

pub async fn perform_full_google_drive_sync<F>(
    db: Db,
    access_token: String,
    folder_name: String,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(String) + Send,
{
    if access_token.trim().is_empty() {
        return Err("Google Drive is not connected. Please sign in first.".to_string());
    }

    let client = reqwest::Client::new();
    let folder = if folder_name.trim().is_empty() {
        "Invoice Generator".to_string()
    } else {
        folder_name.trim().to_string()
    };

    on_progress("Locating / creating Drive folder...".to_string());
    let folder_id = get_or_create_drive_folder(&client, &access_token, &folder).await?;

    on_progress("Fetching invoices ledger data...".to_string());
    let invoices = db.get_invoices(&InvoiceFilter::default())?;
    if invoices.is_empty() {
        on_progress("No invoices found to sync.".to_string());
        return Ok(());
    }
    let profile = db.get_profile()?;
    let custom_templates = db.get_custom_templates()?;

    on_progress("Updating Invoices Summary Google Sheet...".to_string());
    let mut csv = String::from(
        "Invoice Number,Issue Date,Due Date,Paid Date,Buyer Name,Buyer Tax ID,Currency,Total Amount,Status\n",
    );
    for det in &invoices {
        let buyer_name = det
            .counterparty
            .as_ref()
            .map(|c| c.business_name.replace('"', "\"\""))
            .unwrap_or_default();
        let tax_id = det
            .counterparty
            .as_ref()
            .map(|c| c.tax_id.as_str())
            .unwrap_or("");
        csv.push_str(&format!(
            "\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",{:.2},\"{}\"\n",
            det.invoice.invoice_number,
            det.invoice.issue_date,
            det.invoice.due_date.as_deref().unwrap_or(""),
            det.invoice.paid_date.as_deref().unwrap_or(""),
            buyer_name,
            tax_id,
            det.invoice.currency.as_str(),
            det.invoice.total_amount,
            det.invoice.status.as_str(),
        ));
    }

    upsert_drive_file(
        &client,
        &access_token,
        &folder_id,
        "Invoices Ledger Summary",
        "text/csv; charset=UTF-8",
        "application/vnd.google-apps.spreadsheet",
        csv.as_bytes(),
    )
    .await?;

    let total = invoices.len();
    for (idx, det) in invoices.iter().enumerate() {
        on_progress(format!(
            "Syncing PDF ({}/{}): {}...",
            idx + 1,
            total,
            det.invoice.invoice_number
        ));

        let inv_profile = det.profile.as_ref().or(profile.as_ref());
        let resolved_markup = templates::resolve_template_markup(
            det.invoice.template_id.as_deref(),
            det.invoice.template_markup.as_deref(),
            inv_profile.and_then(|p| p.custom_typst_template.as_deref()),
            &custom_templates,
        );

        let payload = InvoicePayload::from_invoice(det, inv_profile, Some(resolved_markup));
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let temp_pdf = std::env::temp_dir().join(format!(
            "drive_sync_{}_{}_{}.pdf",
            det.invoice.invoice_number.replace('/', "_"),
            idx,
            millis
        ));
        let generated = typst::generate_pdf(&payload, &temp_pdf)?;
        let bytes = fs::read(&generated)
            .map_err(|e| format!("Failed to read generated PDF for Drive sync: {}", e))?;
        let _ = fs::remove_file(&generated);

        let file_name = format!("Invoice_{}.pdf", det.invoice.invoice_number);
        upsert_drive_file(
            &client,
            &access_token,
            &folder_id,
            &file_name,
            "application/pdf",
            "application/pdf",
            &bytes,
        )
        .await?;
    }

    on_progress("Full Google Drive Sync completed successfully!".to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::generate_pkce_pair;

    #[test]
    fn pkce_pair_is_valid_url_safe_and_unique() {
        let (v1, c1) = generate_pkce_pair();
        let (v2, c2) = generate_pkce_pair();
        assert_eq!(v1.len(), 64);
        assert_eq!(c1.len(), 43);
        assert!(!v1.contains('+') && !v1.contains('/') && !v1.contains('='));
        assert!(!c1.contains('+') && !c1.contains('/') && !c1.contains('='));
        assert_ne!(v1, v2);
        assert_ne!(c1, c2);
    }
}
