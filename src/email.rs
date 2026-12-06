use std::time::Duration;

use serde_json::json;

use crate::config::{EmailConfig, EmailTransport};

#[derive(Clone)]
pub struct Mailer {
    config: EmailConfig,
    client: reqwest::Client,
}

#[derive(Debug, thiserror::Error)]
pub enum MailError {
    #[error("email provider request failed")]
    Request,
}

impl Mailer {
    pub fn new(config: EmailConfig) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_default();
        Self { config, client }
    }

    pub async fn send_password_reset(
        &self,
        to: &str,
        reset_url: &str,
    ) -> Result<(), MailError> {
        if self.config.transport == EmailTransport::Log {
            tracing::info!(target: "prefill::email", "password reset for {to}: {reset_url}");
            return Ok(());
        }

        let html = format!(
            r#"<!doctype html><html><body style="margin:0;background:#000;color:#f5f5f5;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;padding:32px">
<div style="max-width:560px;margin:0 auto;border:1px solid #262626;background:#111;padding:24px">
<div style="font-size:12px;letter-spacing:.08em;color:#a3a3a3">PREFILL / PASSWORD RESET</div>
<h1 style="font-size:20px;margin:16px 0 8px">Set a new password</h1>
<p style="font-size:13px;line-height:20px;color:#a3a3a3">A reset was requested for this email address. The link expires in 30 minutes and can only be used once.</p>
<p style="margin:24px 0"><a href="{url}" style="display:inline-block;background:#fff;color:#000;text-decoration:none;padding:10px 14px;border-radius:2px;font-size:13px">Reset password</a></p>
<p style="font-size:12px;line-height:18px;color:#a3a3a3">If you didn't request this, ignore the email. Your password has not changed.</p>
<p style="font-size:11px;color:#525252;word-break:break-all">{url}</p>
</div></body></html>"#,
            url = html_escape::encode_double_quoted_attribute(reset_url)
        );
        let text = format!(
            "prefill — set a new password\n\nOpen this link within 30 minutes: {reset_url}\n\nIf you didn't request this, ignore the email."
        );

        let api_key = self
            .config
            .resend_api_key
            .as_deref()
            .ok_or(MailError::Request)?;
        let response = self
            .client
            .post("https://api.resend.com/emails")
            .bearer_auth(api_key)
            .json(&json!({
                "from": self.config.from,
                "to": [to],
                "subject": "Reset your prefill password",
                "html": html,
                "text": text,
            }))
            .send()
            .await
            .map_err(|error| {
                tracing::error!("resend request failed: {error}");
                MailError::Request
            })?;
        if !response.status().is_success() {
            tracing::error!("resend rejected message with status {}", response.status());
            return Err(MailError::Request);
        }
        Ok(())
    }

    pub async fn send_nudge(
        &self,
        to: &str,
        name: &str,
        summary: &str,
        link: &str,
        date: chrono::NaiveDate,
    ) -> Result<(), MailError> {
        if self.config.transport == EmailTransport::Log {
            tracing::info!(target: "prefill::email", "evening nudge for {to} on {date}: {summary} {link}");
            return Ok(());
        }
        let safe_name = html_escape::encode_text(name);
        let safe_summary = html_escape::encode_text(summary);
        let html = format!(
            r#"<!doctype html><html><body style="margin:0;background:#000;color:#f5f5f5;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;padding:32px">
<div style="max-width:560px;margin:0 auto;border:1px solid #262626;background:#111;padding:24px">
<div style="font-size:12px;letter-spacing:.08em;color:#a3a3a3">PREFILL / EVENING NUDGE</div>
<h1 style="font-size:20px;margin:16px 0 8px">{safe_name}, close the day</h1>
<p style="font-size:13px;line-height:20px;color:#a3a3a3">{safe_summary}. A short review now is worth more than a perfect one tomorrow.</p>
<p style="margin:24px 0"><a href="{link}" style="display:inline-block;background:#fff;color:#000;text-decoration:none;padding:10px 14px;border-radius:2px;font-size:13px">Open prefill</a></p>
<p style="font-size:11px;color:#525252">Turn this off in Settings → Reminders.</p>
</div></body></html>"#,
            link = html_escape::encode_double_quoted_attribute(link)
        );
        let text = format!(
            "prefill — evening nudge\n\n{name}, {summary}.\n\nOpen prefill: {link}\n\nTurn this off in Settings -> Reminders."
        );
        let api_key = self
            .config
            .resend_api_key
            .as_deref()
            .ok_or(MailError::Request)?;
        let response = self
            .client
            .post("https://api.resend.com/emails")
            .bearer_auth(api_key)
            .json(&json!({
                "from": self.config.from,
                "to": [to],
                "subject": "A quiet nudge to close the day",
                "html": html,
                "text": text,
            }))
            .send()
            .await
            .map_err(|error| {
                tracing::error!("resend nudge request failed: {error}");
                MailError::Request
            })?;
        if !response.status().is_success() {
            tracing::error!("resend rejected nudge with status {}", response.status());
            return Err(MailError::Request);
        }
        Ok(())
    }
}
