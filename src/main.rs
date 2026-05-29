mod github;

use anyhow::{Context, Result, bail};
use chrono::{Duration, Utc};
use clap::{Parser, Subcommand};
use console::style;
use dialoguer::{Confirm, Select, theme::ColorfulTheme};
use github::{GitHubClient, Repo};

#[derive(Parser)]
#[command(name = "gh-repo-tools", about = "Fast GitHub repo admin tools")]
struct Cli {
    /// Actually apply changes (dry-run by default)
    #[arg(long, global = true)]
    execute: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Set a single repo to public, private, or archived
    Set {
        /// Repository name (owner/repo or just repo for your account)
        repo: String,
        /// Action: public, private, archive, unarchive
        action: String,
    },
    /// Bulk update repos not modified since N days ago
    Bulk {
        /// Number of days since last push
        #[arg(long)]
        older_than: i64,
        /// Action: public, private, archive
        action: String,
        /// Skip confirmation for each repo
        #[arg(long)]
        yes: bool,
    },
    /// Interactive walkthrough of your repos
    Walk {
        /// Filter: all, public, private, archived
        #[arg(default_value = "all")]
        filter: String,
    },
    /// List your repos with status info
    List {
        /// Filter: all, public, private, archived
        #[arg(default_value = "all")]
        filter: String,
    },
}

fn get_token() -> Result<String> {
    std::env::var("GITHUB_TOKEN")
        .or_else(|_| std::env::var("GH_TOKEN"))
        .context(
            "Set GITHUB_TOKEN or GH_TOKEN environment variable.\n\
             Create one at: https://github.com/settings/tokens\n\
             Required scope: repo",
        )
}

fn filter_repos(repos: &[Repo], filter: &str) -> Vec<Repo> {
    repos
        .iter()
        .filter(|r| match filter {
            "public" => !r.private && !r.archived,
            "private" => r.private && !r.archived,
            "archived" => r.archived,
            _ => true,
        })
        .cloned()
        .collect()
}

fn format_repo_line(r: &Repo) -> String {
    let visibility = if r.archived {
        style("archived").yellow().to_string()
    } else if r.private {
        style("private").red().to_string()
    } else {
        style("public").green().to_string()
    };

    let age = r
        .pushed_at
        .map(|d| {
            let days = (Utc::now() - d).num_days();
            if days == 0 {
                "today".to_string()
            } else if days == 1 {
                "1 day ago".to_string()
            } else {
                format!("{days} days ago")
            }
        })
        .unwrap_or_else(|| "unknown".to_string());

    format!("{} [{}] (last push: {})", r.full_name, visibility, age)
}

async fn resolve_full_name(client: &GitHubClient, repo: &str) -> Result<String> {
    if repo.contains('/') {
        return Ok(repo.to_string());
    }
    let repos = client.list_repos().await?;
    repos
        .iter()
        .find(|r| r.name == repo)
        .map(|r| r.full_name.clone())
        .context(format!("Repo '{repo}' not found in your account"))
}

fn dry_run_banner() {
    println!(
        "{} Pass {} to apply changes.\n",
        style("DRY RUN:").yellow().bold(),
        style("--execute").cyan()
    );
}

async fn cmd_set(client: &GitHubClient, repo: &str, action: &str, execute: bool) -> Result<()> {
    let full_name = resolve_full_name(client, repo).await?;

    match action {
        "public" | "private" | "archive" | "unarchive" => {}
        _ => bail!("Unknown action '{action}'. Use: public, private, archive, unarchive"),
    }

    if !execute {
        dry_run_banner();
        println!("  Would set {} → {}", full_name, action);
        return Ok(());
    }

    let result = match action {
        "public" => {
            println!("Setting {} to public...", full_name);
            client.set_visibility(&full_name, false).await
        }
        "private" => {
            println!("Setting {} to private...", full_name);
            client.set_visibility(&full_name, true).await
        }
        "archive" => {
            println!("Archiving {}...", full_name);
            client.set_archived(&full_name, true).await
        }
        "unarchive" => {
            println!("Unarchiving {}...", full_name);
            client.set_archived(&full_name, false).await
        }
        _ => unreachable!(),
    };

    match result {
        Ok(()) => println!("{}", style("Done.").green().bold()),
        Err(e) => println!("{} {}", style("Failed:").red().bold(), e),
    }
    Ok(())
}

async fn cmd_bulk(client: &GitHubClient, older_than: i64, action: &str, auto_yes: bool, execute: bool) -> Result<()> {
    if !matches!(action, "public" | "private" | "archive") {
        bail!("Bulk action must be: public, private, or archive");
    }

    let repos = client.list_repos().await?;
    let cutoff = Utc::now() - Duration::days(older_than);
    let stale: Vec<&Repo> = repos
        .iter()
        .filter(|r| {
            !r.archived
                && r.pushed_at
                    .map(|d| d < cutoff)
                    .unwrap_or(true)
        })
        .collect();

    if stale.is_empty() {
        println!("No repos older than {older_than} days found.");
        return Ok(());
    }

    if !execute {
        dry_run_banner();
        println!("Found {} repos not pushed to in {older_than}+ days:\n", stale.len());
        for r in &stale {
            println!("  Would {action}: {}", format_repo_line(r));
        }
        return Ok(());
    }

    println!(
        "\nFound {} repos not pushed to in {older_than}+ days:\n",
        stale.len()
    );
    for r in &stale {
        println!("  {}", format_repo_line(r));
    }
    println!();

    if !auto_yes {
        let proceed = Confirm::with_theme(&ColorfulTheme::default())
            .with_prompt(format!("Set all {} repos to '{action}'?", stale.len()))
            .default(false)
            .interact()?;
        if !proceed {
            println!("Aborted.");
            return Ok(());
        }
    }

    let mut failed: Vec<(&str, String)> = Vec::new();

    for r in &stale {
        print!("  {} ... ", r.full_name);
        let result = match action {
            "public" => client.set_visibility(&r.full_name, false).await,
            "private" => client.set_visibility(&r.full_name, true).await,
            "archive" => client.set_archived(&r.full_name, true).await,
            _ => unreachable!(),
        };
        match result {
            Ok(()) => println!("{}", style("ok").green()),
            Err(e) => {
                println!("{}", style(format!("FAIL ({e})")).red());
                failed.push((&r.full_name, e.to_string()));
            }
        }
    }

    if failed.is_empty() {
        println!("\n{}", style("All done.").green().bold());
    } else {
        println!(
            "\n{} {} succeeded, {} failed:",
            style("Done.").bold(),
            stale.len() - failed.len(),
            failed.len()
        );
        for (name, reason) in &failed {
            println!("  {} {}: {}", style("✗").red(), name, reason);
        }
    }
    Ok(())
}

async fn cmd_walk(client: &GitHubClient, filter: &str, execute: bool) -> Result<()> {
    let repos = client.list_repos().await?;
    let filtered = filter_repos(&repos, filter);

    if filtered.is_empty() {
        println!("No repos found with filter '{filter}'.");
        return Ok(());
    }

    if !execute {
        dry_run_banner();
    }

    println!(
        "\nWalking {} repos (filter: {}).\n\
         For each repo, choose an action or skip.\n\
         Select 'Quit' to stop early.\n",
        filtered.len(),
        filter
    );

    let actions = &["Skip", "Public", "Private", "Archive", "Unarchive", "Quit"];

    for (i, r) in filtered.iter().enumerate() {
        println!(
            "\n{} [{}/{}]",
            style(format_repo_line(r)).bold(),
            i + 1,
            filtered.len()
        );
        if let Some(desc) = &r.description {
            if !desc.is_empty() {
                println!("  {}", style(desc).dim());
            }
        }

        let selection = Select::with_theme(&ColorfulTheme::default())
            .with_prompt("Action")
            .items(actions)
            .default(0)
            .interact()?;

        match actions[selection] {
            "Skip" => continue,
            "Quit" => {
                println!("Stopped.");
                return Ok(());
            }
            "Public" if execute => match client.set_visibility(&r.full_name, false).await {
                Ok(()) => println!("  {} set to public", style("✓").green()),
                Err(e) => println!("  {} {}", style("✗").red(), e),
            },
            "Private" if execute => match client.set_visibility(&r.full_name, true).await {
                Ok(()) => println!("  {} set to private", style("✓").green()),
                Err(e) => println!("  {} {}", style("✗").red(), e),
            },
            "Archive" if execute => match client.set_archived(&r.full_name, true).await {
                Ok(()) => println!("  {} archived", style("✓").green()),
                Err(e) => println!("  {} {}", style("✗").red(), e),
            },
            "Unarchive" if execute => match client.set_archived(&r.full_name, false).await {
                Ok(()) => println!("  {} unarchived", style("✓").green()),
                Err(e) => println!("  {} {}", style("✗").red(), e),
            },
            action_name @ ("Public" | "Private" | "Archive" | "Unarchive") => {
                println!("  {} would {}", style("~").yellow(), action_name.to_lowercase());
            }
            _ => unreachable!(),
        }
    }

    println!("\n{}", style("Walk complete.").green().bold());
    Ok(())
}

async fn cmd_list(client: &GitHubClient, filter: &str) -> Result<()> {
    let repos = client.list_repos().await?;
    let filtered = filter_repos(&repos, filter);

    if filtered.is_empty() {
        println!("No repos found with filter '{filter}'.");
        return Ok(());
    }

    println!("\n{} repos (filter: {}):\n", filtered.len(), filter);
    for r in &filtered {
        println!("  {}", format_repo_line(r));
    }
    println!();
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let token = get_token()?;
    let client = GitHubClient::new(token);

    match cli.command {
        Commands::Set { repo, action } => cmd_set(&client, &repo, &action, cli.execute).await,
        Commands::Bulk { older_than, action, yes } => {
            cmd_bulk(&client, older_than, &action, yes, cli.execute).await
        }
        Commands::Walk { filter } => cmd_walk(&client, &filter, cli.execute).await,
        Commands::List { filter } => cmd_list(&client, &filter).await,
    }
}
