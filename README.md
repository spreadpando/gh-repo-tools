# gh-repo-tools

Fast CLI for managing GitHub repository visibility and archive status — because clicking through the web UI for dozens of repos is painful.

## Setup

1. Create a [GitHub personal access token](https://github.com/settings/tokens) with `repo` scope
2. Export it:
   ```bash
   export GITHUB_TOKEN=ghp_...
   ```
3. Build and run:
   ```bash
   cargo build --release
   ./target/release/gh-repo-tools --help
   ```

## Dry-run by default

All commands that modify repos are **dry-run by default** — they show what would happen without making changes. Pass `--execute` to apply:

```bash
gh-repo-tools set my-repo private              # shows what would change
gh-repo-tools --execute set my-repo private     # actually does it
```

## Commands

### `set` — Change a single repo

```bash
gh-repo-tools set my-repo private
gh-repo-tools set my-repo public
gh-repo-tools set my-repo archive
gh-repo-tools set my-repo unarchive
gh-repo-tools set owner/repo private   # full name works too
```

### `bulk` — Batch update stale repos

Find repos not pushed to in N+ days and apply an action to all of them.

```bash
gh-repo-tools bulk --older-than 365 archive        # dry-run: shows stale repos
gh-repo-tools --execute bulk --older-than 365 archive   # archives them
gh-repo-tools --execute bulk --older-than 90 archive --yes  # skip confirmation too
```

### `walk` — Interactive walkthrough

Step through repos one by one, choosing an action for each. In dry-run mode you can still walk through and pick actions — it just won't apply them.

```bash
gh-repo-tools walk            # all repos (dry-run)
gh-repo-tools --execute walk public     # walk public repos, apply changes
gh-repo-tools walk private    # only private repos
gh-repo-tools walk archived   # only archived repos
```

For each repo you'll see its name, visibility, last push date, and description, then pick: Skip, Public, Private, Archive, Unarchive, or Quit.

### `list` — View repos

```bash
gh-repo-tools list            # all repos
gh-repo-tools list public     # only public
gh-repo-tools list archived   # only archived
```

## Environment Variables

| Variable | Description |
|----------|-------------|
| `GITHUB_TOKEN` | GitHub personal access token (primary) |
| `GH_TOKEN` | GitHub token (fallback, compatible with `gh` CLI) |
