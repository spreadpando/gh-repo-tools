use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::Deserialize;

fn extract_api_message(body: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(body).ok()?;
    if let Some(errors) = parsed["errors"].as_array() {
        let messages: Vec<&str> = errors
            .iter()
            .filter_map(|e| e["message"].as_str())
            .collect();
        if !messages.is_empty() {
            return Some(messages.join("; "));
        }
    }
    parsed["message"].as_str().map(|s| s.to_string())
}

#[derive(Debug, Deserialize, Clone)]
pub struct Repo {
    pub name: String,
    pub full_name: String,
    pub private: bool,
    pub archived: bool,
    pub pushed_at: Option<DateTime<Utc>>,
    #[allow(dead_code)]
    pub html_url: String,
    pub description: Option<String>,
}

pub struct GitHubClient {
    client: reqwest::Client,
    token: String,
}

impl GitHubClient {
    pub fn new(token: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            token,
        }
    }

    pub async fn list_repos(&self) -> Result<Vec<Repo>> {
        let mut all_repos = Vec::new();
        let mut page = 1u32;

        loop {
            let resp = self
                .client
                .get("https://api.github.com/user/repos")
                .query(&[
                    ("per_page", "100"),
                    ("page", &page.to_string()),
                    ("affiliation", "owner"),
                    ("sort", "pushed"),
                ])
                .header("Authorization", format!("Bearer {}", self.token))
                .header("User-Agent", "gh-repo-tools")
                .header("Accept", "application/vnd.github+json")
                .send()
                .await
                .context("Failed to reach GitHub API")?;

            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                bail!("GitHub API error {status}: {body}");
            }

            let repos: Vec<Repo> = resp.json().await.context("Failed to parse repos")?;
            if repos.is_empty() {
                break;
            }
            all_repos.extend(repos);
            page += 1;
        }

        Ok(all_repos)
    }

    pub async fn set_visibility(&self, full_name: &str, private: bool) -> Result<()> {
        let url = format!("https://api.github.com/repos/{full_name}");
        let resp = self
            .client
            .patch(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("User-Agent", "gh-repo-tools")
            .header("Accept", "application/vnd.github+json")
            .json(&serde_json::json!({ "private": private }))
            .send()
            .await
            .context("Failed to update visibility")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let detail = extract_api_message(&body)
                .unwrap_or_else(|| format!("{status}"));
            bail!("{detail}");
        }
        Ok(())
    }

    pub async fn set_archived(&self, full_name: &str, archived: bool) -> Result<()> {
        let url = format!("https://api.github.com/repos/{full_name}");
        let resp = self
            .client
            .patch(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("User-Agent", "gh-repo-tools")
            .header("Accept", "application/vnd.github+json")
            .json(&serde_json::json!({ "archived": archived }))
            .send()
            .await
            .context("Failed to update archive status")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let detail = extract_api_message(&body)
                .unwrap_or_else(|| format!("{status}"));
            bail!("{detail}");
        }
        Ok(())
    }
}
