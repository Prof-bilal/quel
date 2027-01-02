use crate::models::McpPlugin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpCatalogCategory {
    GoogleProductivity,
    CommsCrm,
    CodingDev,
    CloudDb,
    SocialGrowth,
    SearchMedia,
}

impl McpCatalogCategory {
    pub const ALL: &'static [McpCatalogCategory] = &[
        Self::GoogleProductivity,
        Self::CommsCrm,
        Self::CodingDev,
        Self::CloudDb,
        Self::SocialGrowth,
        Self::SearchMedia,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::GoogleProductivity => "Google & Productivity",
            Self::CommsCrm => "Comms & CRM",
            Self::CodingDev => "Coding & Dev",
            Self::CloudDb => "Cloud & DB",
            Self::SocialGrowth => "Social & Growth",
            Self::SearchMedia => "Search & Media",
        }
    }

    pub fn next_filter(current: Option<Self>) -> Option<Self> {
        match current {
            None => Some(Self::GoogleProductivity),
            Some(Self::GoogleProductivity) => Some(Self::CommsCrm),
            Some(Self::CommsCrm) => Some(Self::CodingDev),
            Some(Self::CodingDev) => Some(Self::CloudDb),
            Some(Self::CloudDb) => Some(Self::SocialGrowth),
            Some(Self::SocialGrowth) => Some(Self::SearchMedia),
            Some(Self::SearchMedia) => None,
        }
    }
}

/// 4-tier 1-click authentication waterfall for MCP connectors (eliminates manual token friction).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpAuthKind {
    /// Zero credentials needed (Tier-0 Native Rust built-ins or public endpoints).
    NoAuth,
    /// Tier A: Native MCP OAuth 2.1 + S256 PKCE + RFC 9728 / RFC 8414 discovery + CIMD / RFC 7591.
    OAuthMcp21,
    /// Tier B: Browser Desktop PKCE / Device Flow or existing CLI auth (`gh`, `gcloud`, `wrangler`).
    OAuthDesktopPkce,
    /// Tier D: Smart deep-link straight to the provider's token creation page + OS Keychain storage.
    DeepLinkApiKey,
}

impl McpAuthKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::NoAuth => "0-click · No Key",
            Self::OAuthMcp21 => "1-Click OAuth 2.1",
            Self::OAuthDesktopPkce => "1-Click Browser Login",
            Self::DeepLinkApiKey => "Deep-Link API Key",
        }
    }

    pub fn supports_browser_flow(self) -> bool {
        matches!(self, Self::OAuthMcp21 | Self::OAuthDesktopPkce)
    }
}

/// Execution runtime tier for honest RAM badges in `/connect` and `/plugins`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpRuntimeTier {
    /// In-process Rust built-in (0 MiB subprocess overhead).
    NativeRust,
    /// Shared `reqwest::Client` HTTPS/SSE endpoint (0 MiB subprocess overhead).
    StreamableHttp,
    /// Coalesced lazy stdio subprocess (0 MiB idle -> frozen at 45s -> reaped at 120s).
    LazyStdio,
}

impl McpRuntimeTier {
    pub fn ram_badge(self, live_rss_mib: Option<f32>) -> String {
        match (self, live_rss_mib) {
            (Self::NativeRust, _) => "[0 MiB · Rust]".into(),
            (Self::StreamableHttp, _) => "[0 MiB · HTTP]".into(),
            (Self::LazyStdio, Some(rss)) if rss > 0.1 => format!("[● LIVE {rss:.0} MiB]"),
            (Self::LazyStdio, _) => "[~85 MiB · Lazy]".into(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct McpCatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub namespace: &'static str,
    pub category: McpCatalogCategory,
    pub transport: &'static str,
    pub command_or_url: &'static str,
    pub description: &'static str,
    pub est_tools: usize,
    pub est_tokens: u32,
    pub requires_secret: bool,
    pub secret_env_hint: &'static str,
    pub default_read_only: bool,
}

impl McpCatalogEntry {
    /// Honest runtime tier driving RAM badges and mux routing.
    pub fn runtime_tier(&self) -> McpRuntimeTier {
        if self.transport == "native_rust" || super::native::is_native_rust_mcp(self.id) {
            McpRuntimeTier::NativeRust
        } else if self.transport == "streamable_http" || self.command_or_url.starts_with("http") {
            McpRuntimeTier::StreamableHttp
        } else {
            McpRuntimeTier::LazyStdio
        }
    }

    /// Best 1-click authentication waterfall tier for this connector.
    pub fn auth_kind(&self) -> McpAuthKind {
        if !self.requires_secret {
            return McpAuthKind::NoAuth;
        }
        match self.id {
            "linear" | "notion" | "sentry" | "cloudflare" | "stripe" | "figma" | "confluence"
            | "jira" | "supabase" | "vercel" | "github" | "airtable" | "todoist" | "calendly" => {
                McpAuthKind::OAuthMcp21
            }
            "gmail" | "google-drive" | "google-calendar" | "google-docs" | "google-sheets"
            | "slack" | "discord" => McpAuthKind::OAuthDesktopPkce,
            _ if self.transport == "streamable_http"
                && self.secret_env_hint.to_ascii_uppercase().contains("OAUTH") =>
            {
                McpAuthKind::OAuthMcp21
            }
            _ => McpAuthKind::DeepLinkApiKey,
        }
    }

    /// Direct browser URL for 1-click OAuth discovery or exact token page fallback.
    pub fn oauth_or_token_url(&self) -> &'static str {
        match self.id {
            "github" => {
                "https://github.com/settings/tokens/new?description=quel-dev-studio&scopes=repo,read:org"
            }
            "gmail" | "google-drive" | "google-calendar" | "google-docs" | "google-sheets" => {
                "https://console.cloud.google.com/apis/credentials"
            }
            "linear" => "https://linear.app/settings/api",
            "notion" => "https://www.notion.so/profile/integrations",
            "sentry" => "https://sentry.io/settings/account/api/auth-tokens/",
            "cloudflare" => "https://dash.cloudflare.com/profile/api-tokens",
            "stripe" => "https://dashboard.stripe.com/apikeys",
            "figma" => "https://www.figma.com/developers/api#access-tokens",
            "supabase" => "https://supabase.com/dashboard/account/tokens",
            "vercel" => "https://vercel.com/account/tokens",
            "slack" => "https://api.slack.com/apps",
            "brave-search" => "https://api.search.brave.com/app/keys",
            "perplexity" => "https://www.perplexity.ai/settings/api",
            "tavily" => "https://app.tavily.com/home",
            "firecrawl" => "https://www.firecrawl.dev/app/api-keys",
            "fal-ai" => "https://fal.ai/dashboard/keys",
            "replicate" => "https://replicate.com/account/api-tokens",
            _ if self.command_or_url.starts_with("http") => self.command_or_url,
            _ => "https://registry.modelcontextprotocol.io",
        }
    }

    pub fn ram_badge(&self, live_rss_mib: Option<f32>) -> String {
        self.runtime_tier().ram_badge(live_rss_mib)
    }
}

macro_rules! mcp {
    ($id:expr, $name:expr, $ns:expr, $cat:ident, $tr:expr, $cmd:expr, $desc:expr, $tools:expr, $tok:expr, $sec:expr, $hint:expr, $ro:expr) => {
        McpCatalogEntry {
            id: $id,
            name: $name,
            namespace: $ns,
            category: McpCatalogCategory::$cat,
            transport: $tr,
            command_or_url: $cmd,
            description: $desc,
            est_tools: $tools,
            est_tokens: $tok,
            requires_secret: $sec,
            secret_env_hint: $hint,
            default_read_only: $ro,
        }
    };
}

/// 63 verified MCP Marketplace connectors across 6 domains (routed lazily through `quel-mcp-mux`).
pub const CURATED_MCP_CATALOG: &[McpCatalogEntry] = &[
    // ── 1. Google Workspace & Productivity (11) ─────────────────────────────
    mcp!(
        "gmail",
        "Gmail (Official)",
        "com.google/gmail-mcp",
        GoogleProductivity,
        "streamable_http",
        "https://gmailmcp.googleapis.com/mcp/v1",
        "Search mail, read threads, manage labels & create drafts",
        10,
        1500,
        true,
        "GOOGLE_OAUTH_TOKEN",
        false
    ),
    mcp!(
        "google-drive",
        "Google Drive (Official)",
        "com.google/drive-mcp",
        GoogleProductivity,
        "streamable_http",
        "https://drivemcp.googleapis.com/mcp/v1",
        "Search, read, create, organize & share Drive files",
        11,
        1600,
        true,
        "GOOGLE_OAUTH_TOKEN",
        false
    ),
    mcp!(
        "google-calendar",
        "Google Calendar",
        "com.google/calendar-mcp",
        GoogleProductivity,
        "streamable_http",
        "https://calendarmcp.googleapis.com/mcp/v1",
        "List calendars, check availability & manage events",
        8,
        1200,
        true,
        "GOOGLE_OAUTH_TOKEN",
        false
    ),
    mcp!(
        "google-docs",
        "Google Docs",
        "com.google/docs-mcp",
        GoogleProductivity,
        "streamable_http",
        "https://docsmcp.googleapis.com/mcp/v1",
        "Read, create & update Google Docs documents",
        7,
        1100,
        true,
        "GOOGLE_OAUTH_TOKEN",
        false
    ),
    mcp!(
        "google-sheets",
        "Google Sheets",
        "com.google/sheets-mcp",
        GoogleProductivity,
        "streamable_http",
        "https://sheetsmcp.googleapis.com/mcp/v1",
        "Read, append & update Google Sheets spreadsheets",
        8,
        1200,
        true,
        "GOOGLE_OAUTH_TOKEN",
        false
    ),
    mcp!(
        "notion",
        "Notion Workspace",
        "com.notion/mcp",
        GoogleProductivity,
        "streamable_http",
        "https://mcp.notion.com/mcp",
        "Search, read & create workspace pages and databases",
        10,
        1600,
        true,
        "NOTION_TOKEN",
        false
    ),
    mcp!(
        "obsidian",
        "Obsidian Vault",
        "io.community/mcp-obsidian",
        GoogleProductivity,
        "stdio",
        "uvx mcp-obsidian",
        "Bridge local Obsidian vaults via Local REST API plugin",
        8,
        1100,
        true,
        "OBSIDIAN_API_KEY",
        false
    ),
    mcp!(
        "airtable",
        "Airtable Bases",
        "com.airtable/mcp",
        GoogleProductivity,
        "streamable_http",
        "https://mcp.airtable.com/mcp",
        "Read/write records & inspect Airtable base schemas",
        9,
        1300,
        true,
        "AIRTABLE_API_KEY",
        false
    ),
    mcp!(
        "confluence",
        "Confluence (Atlassian)",
        "com.atlassian/mcp",
        GoogleProductivity,
        "streamable_http",
        "https://mcp.atlassian.com/v2/mcp",
        "CQL search, read, create & comment on Confluence pages",
        9,
        1400,
        true,
        "ATLASSIAN_API_TOKEN",
        true
    ),
    mcp!(
        "todoist",
        "Todoist Tasks",
        "com.doist/todoist-mcp",
        GoogleProductivity,
        "streamable_http",
        "https://ai.todoist.net/mcp",
        "Manage Todoist tasks, projects & due dates",
        7,
        1000,
        true,
        "TODOIST_API_KEY",
        false
    ),
    mcp!(
        "calendly",
        "Calendly Scheduling",
        "com.calendly/mcp",
        GoogleProductivity,
        "streamable_http",
        "https://mcp.calendly.com",
        "Check availability, scheduled events & booking links",
        6,
        950,
        true,
        "CALENDLY_OAUTH_TOKEN",
        true
    ),
    // ── 2. Comms & CRM (10) ─────────────────────────────────────────────────
    mcp!(
        "slack",
        "Slack Workspace",
        "com.slack/mcp",
        CommsCrm,
        "streamable_http",
        "https://mcp.slack.com/mcp",
        "Search messages, read channels & post team updates",
        8,
        1250,
        true,
        "SLACK_BOT_TOKEN",
        false
    ),
    mcp!(
        "discord",
        "Discord Server",
        "io.community/discord-mcp",
        CommsCrm,
        "stdio",
        "npx -y @pasympa/discord-mcp",
        "Read/send Discord messages, channels & webhooks",
        10,
        1400,
        true,
        "DISCORD_TOKEN",
        false
    ),
    mcp!(
        "telegram",
        "Telegram Client",
        "io.community/mcp-telegram",
        CommsCrm,
        "stdio",
        "npx -y @overpod/mcp-telegram",
        "Read personal chats, search messages & manage dialogs",
        8,
        1150,
        true,
        "TELEGRAM_API_HASH",
        false
    ),
    mcp!(
        "whatsapp",
        "WhatsApp Bridge",
        "io.community/whatsapp-mcp",
        CommsCrm,
        "stdio",
        "npx -y @arvoretech/whatsapp-mcp",
        "List WhatsApp chats, read history & send messages",
        7,
        1050,
        false,
        "",
        false
    ),
    mcp!(
        "resend",
        "Resend Email",
        "com.resend/mcp",
        CommsCrm,
        "streamable_http",
        "https://mcp.resend.com/mcp",
        "Send transactional emails & manage audiences/domains",
        7,
        1050,
        true,
        "RESEND_API_KEY",
        false
    ),
    mcp!(
        "twilio",
        "Twilio SMS & Voice",
        "com.twilio/mcp",
        CommsCrm,
        "stdio",
        "npx -y @twilio-alpha/mcp",
        "Send SMS, voice calls & manage Twilio phone numbers",
        9,
        1300,
        true,
        "TWILIO_API_CREDENTIALS",
        false
    ),
    mcp!(
        "hubspot",
        "HubSpot CRM",
        "com.hubspot/mcp",
        CommsCrm,
        "streamable_http",
        "https://mcp.hubspot.com",
        "Permission-aware access to CRM contacts, deals & tickets",
        12,
        1750,
        true,
        "HUBSPOT_ACCESS_TOKEN",
        true
    ),
    mcp!(
        "salesforce",
        "Salesforce DX",
        "com.salesforce/mcp",
        CommsCrm,
        "stdio",
        "npx -y @salesforce/mcp",
        "Query Salesforce org data, metadata & run Apex tests",
        12,
        1800,
        false,
        "",
        true
    ),
    mcp!(
        "intercom",
        "Intercom Support",
        "com.intercom/mcp",
        CommsCrm,
        "streamable_http",
        "https://mcp.intercom.com/mcp",
        "Search conversations, contacts, help articles & tickets",
        9,
        1350,
        true,
        "INTERCOM_OAUTH_TOKEN",
        true
    ),
    mcp!(
        "zendesk",
        "Zendesk Tickets",
        "io.community/zendesk-mcp",
        CommsCrm,
        "stdio",
        "npx -y @markusvankempen/zendesk-mcp-server",
        "Search, read, create & update Zendesk support tickets",
        8,
        1250,
        true,
        "ZENDESK_API_TOKEN",
        true
    ),
    // ── 3. Coding & Dev (12) ────────────────────────────────────────────────
    mcp!(
        "github",
        "GitHub (Official)",
        "io.github.github/github-mcp-server",
        CodingDev,
        "streamable_http",
        "https://api.githubcopilot.com/mcp/",
        "Repos, PRs, issues, code search, Actions & alerts",
        18,
        2400,
        true,
        "GITHUB_PERSONAL_ACCESS_TOKEN",
        false
    ),
    mcp!(
        "gitlab",
        "GitLab (Official)",
        "com.gitlab/mcp",
        CodingDev,
        "streamable_http",
        "https://gitlab.com/api/v4/mcp",
        "Repos, merge requests, issues & CI/CD pipelines",
        14,
        2000,
        true,
        "GITLAB_TOKEN",
        false
    ),
    mcp!(
        "context7",
        "Context7 Live Docs",
        "io.upstash/context7-mcp",
        CodingDev,
        "streamable_http",
        "https://mcp.context7.com/mcp",
        "Real-time version-specific library docs & code examples",
        2,
        1800,
        false,
        "CONTEXT7_API_KEY",
        true
    ),
    mcp!(
        "playwright",
        "Playwright Browser",
        "com.microsoft/playwright-mcp",
        CodingDev,
        "stdio",
        "npx -y @playwright/mcp@latest",
        "Cross-browser automation via ARIA accessibility tree",
        14,
        2200,
        false,
        "",
        false
    ),
    mcp!(
        "chrome-devtools",
        "Chrome DevTools",
        "com.google/chrome-devtools-mcp",
        CodingDev,
        "stdio",
        "npx -y chrome-devtools-mcp@latest",
        "CDP debugging, console/network inspection & perf audits",
        12,
        1800,
        false,
        "",
        true
    ),
    mcp!(
        "sentry",
        "Sentry Telemetry",
        "io.sentry/mcp",
        CodingDev,
        "streamable_http",
        "https://mcp.sentry.dev/mcp",
        "Production crash logs, stack traces & release health",
        8,
        1400,
        true,
        "SENTRY_AUTH_TOKEN",
        true
    ),
    mcp!(
        "linear",
        "Linear Issues",
        "app.linear/mcp",
        CodingDev,
        "streamable_http",
        "https://mcp.linear.app/mcp",
        "Issues, projects, sprint cycles & team workflows",
        11,
        1700,
        true,
        "LINEAR_API_KEY",
        true
    ),
    mcp!(
        "jira",
        "Jira (Atlassian)",
        "com.atlassian/jira-mcp",
        CodingDev,
        "streamable_http",
        "https://mcp.atlassian.com/v2/mcp",
        "Search, create & update Jira issues and sprints",
        11,
        1650,
        true,
        "ATLASSIAN_API_TOKEN",
        true
    ),
    mcp!(
        "filesystem",
        "Filesystem (Native Rust)",
        "io.quel/native-filesystem",
        CodingDev,
        "native_rust",
        "builtin://filesystem",
        "0 MiB Warden-scoped local file read & directory listing",
        2,
        180,
        false,
        "",
        false
    ),
    mcp!(
        "git",
        "Git Repository (Native Rust)",
        "io.quel/native-git",
        CodingDev,
        "native_rust",
        "builtin://git",
        "0 MiB safe local git status, diff & log",
        3,
        220,
        false,
        "",
        true
    ),
    mcp!(
        "sequential-thinking",
        "Sequential Thinking (Rust)",
        "io.quel/native-seq-think",
        CodingDev,
        "native_rust",
        "builtin://sequential-thinking",
        "0 MiB structured step-by-step reasoning & hypothesis branching",
        1,
        140,
        false,
        "",
        true
    ),
    mcp!(
        "memory",
        "Memory Graph (Native Rust)",
        "io.quel/native-memory",
        CodingDev,
        "native_rust",
        "builtin://memory",
        "0 MiB SQLite-backed persistent key-value knowledge notes",
        2,
        160,
        false,
        "",
        false
    ),
    mcp!(
        "repo-spine",
        "RepoSpine AST (Native Rust)",
        "io.quel/native-repo-spine",
        CodingDev,
        "native_rust",
        "builtin://repo-spine",
        "0 MiB cached skeleton-first repository outline",
        1,
        140,
        false,
        "",
        true
    ),
    // ── 4. Cloud & Databases (9) ────────────────────────────────────────────
    mcp!(
        "vercel",
        "Vercel Deployments",
        "com.vercel/mcp",
        CloudDb,
        "streamable_http",
        "https://mcp.vercel.com",
        "Manage Vercel projects, deployments, logs & analytics",
        10,
        1500,
        true,
        "VERCEL_TOKEN",
        true
    ),
    mcp!(
        "cloudflare",
        "Cloudflare Workers",
        "com.cloudflare/mcp",
        CloudDb,
        "streamable_http",
        "https://mcp.cloudflare.com/mcp",
        "Workers, DNS, R2, Zero Trust & Cloudflare API/docs",
        14,
        1900,
        true,
        "CLOUDFLARE_API_TOKEN",
        true
    ),
    mcp!(
        "docker",
        "Docker MCP Gateway",
        "com.docker/mcp-gateway",
        CloudDb,
        "stdio",
        "docker mcp gateway run",
        "Run & route containerized MCP tools via local Docker",
        8,
        1200,
        false,
        "",
        false
    ),
    mcp!(
        "kubernetes",
        "Kubernetes Cluster",
        "io.containers/k8s-mcp",
        CloudDb,
        "stdio",
        "npx -y kubernetes-mcp-server@latest",
        "Inspect & manage K8s pods, deployments, logs & YAML",
        12,
        1700,
        false,
        "KUBECONFIG",
        true
    ),
    mcp!(
        "supabase",
        "Supabase Postgres",
        "com.supabase/mcp",
        CloudDb,
        "streamable_http",
        "https://mcp.supabase.com/mcp",
        "Postgres schemas, SQL queries, Edge Functions & logs",
        12,
        1900,
        true,
        "SUPABASE_ACCESS_TOKEN",
        true
    ),
    mcp!(
        "postgres",
        "PostgreSQL Pro",
        "io.crystaldba/postgres-mcp",
        CloudDb,
        "stdio",
        "uvx postgres-mcp --access-mode=restricted",
        "SQL querying, schema intelligence & index tuning",
        8,
        1300,
        true,
        "DATABASE_URI",
        true
    ),
    mcp!(
        "neon",
        "Neon Serverless DB",
        "tech.neon/mcp",
        CloudDb,
        "streamable_http",
        "https://mcp.neon.tech/mcp",
        "Serverless Postgres branches, databases & SQL queries",
        10,
        1450,
        true,
        "NEON_API_KEY",
        true
    ),
    mcp!(
        "mongodb",
        "MongoDB Cluster",
        "com.mongodb/mcp",
        CloudDb,
        "stdio",
        "npx -y mongodb-mcp-server@latest --readOnly",
        "Query collections, schemas & Atlas/local clusters",
        11,
        1600,
        true,
        "MDB_MCP_CONNECTION_STRING",
        true
    ),
    mcp!(
        "redis",
        "Redis Store",
        "io.redis/mcp-redis",
        CloudDb,
        "stdio",
        "uvx -qq redis-mcp-server",
        "Query Redis keys, hashes, streams, Pub/Sub & vectors",
        10,
        1400,
        true,
        "REDIS_URL",
        true
    ),
    // ── 5. Social, Growth & Commerce (12) ───────────────────────────────────
    mcp!(
        "buffer",
        "Buffer Social (Official)",
        "com.buffer/mcp",
        SocialGrowth,
        "streamable_http",
        "https://mcp.buffer.com/mcp",
        "Schedule, queue & publish posts across social channels",
        8,
        1200,
        true,
        "BUFFER_ACCESS_TOKEN",
        false
    ),
    mcp!(
        "twitter",
        "X / Twitter API",
        "io.community/twitter-mcp",
        SocialGrowth,
        "stdio",
        "npx -y @enescinar/twitter-mcp",
        "Post tweets & search timelines via X API",
        6,
        950,
        true,
        "ACCESS_TOKEN",
        false
    ),
    mcp!(
        "youtube",
        "YouTube Studio/Data",
        "io.community/mcp-youtube",
        SocialGrowth,
        "stdio",
        "npx -y @kirbah/mcp-youtube",
        "Video search, channel analytics & transcript retrieval",
        7,
        1050,
        true,
        "YOUTUBE_API_KEY",
        true
    ),
    mcp!(
        "linkedin",
        "LinkedIn Profiles",
        "io.community/linkedin-mcp",
        SocialGrowth,
        "stdio",
        "uvx mcp-server-linkedin@latest",
        "Read LinkedIn profiles, companies & job listings",
        6,
        950,
        true,
        "LINKEDIN_COOKIE",
        true
    ),
    mcp!(
        "reddit",
        "Reddit Threads",
        "io.community/reddit-mcp",
        SocialGrowth,
        "stdio",
        "uvx mcp-server-reddit",
        "Browse subreddits, read posts/comments & search threads",
        6,
        900,
        false,
        "",
        true
    ),
    mcp!(
        "wordpress",
        "WordPress (Official)",
        "com.wordpress/mcp",
        SocialGrowth,
        "streamable_http",
        "https://public-api.wordpress.com/wpcom/v2/mcp/v1",
        "Manage WordPress posts, pages & site content",
        9,
        1300,
        true,
        "WP_OAUTH_TOKEN",
        false
    ),
    mcp!(
        "ghost",
        "Ghost Publishing",
        "io.community/ghost-mcp",
        SocialGrowth,
        "stdio",
        "npx -y @fanyangmeng/ghost-mcp",
        "Manage Ghost blog posts, members & newsletters",
        8,
        1200,
        true,
        "GHOST_ADMIN_API_KEY",
        false
    ),
    mcp!(
        "mailchimp",
        "Mailchimp Campaigns",
        "com.mailchimp/mcp",
        SocialGrowth,
        "streamable_http",
        "https://mcp.mailchimp.com/mcp",
        "Manage Mailchimp audiences, segments & campaign drafts",
        8,
        1250,
        true,
        "MAILCHIMP_OAUTH_TOKEN",
        false
    ),
    mcp!(
        "beehiiv",
        "Beehiiv Newsletters",
        "com.beehiiv/mcp",
        SocialGrowth,
        "streamable_http",
        "https://mcp.beehiiv.com/mcp",
        "Manage Beehiiv newsletters, posts, subscribers & stats",
        8,
        1200,
        true,
        "BEEHIIV_API_KEY",
        false
    ),
    mcp!(
        "shopify",
        "Shopify Admin",
        "io.community/shopify-mcp",
        SocialGrowth,
        "stdio",
        "npx -y shopify-mcp-server",
        "Manage Shopify products, orders & customers",
        11,
        1650,
        true,
        "SHOPIFY_ACCESS_TOKEN",
        true
    ),
    mcp!(
        "stripe",
        "Stripe Billing",
        "com.stripe/mcp",
        SocialGrowth,
        "streamable_http",
        "https://mcp.stripe.com",
        "Payments, customers, invoices & subscriptions (HITL)",
        12,
        1850,
        true,
        "STRIPE_SECRET_KEY",
        true
    ),
    mcp!(
        "paypal",
        "PayPal Commerce",
        "com.paypal/mcp",
        SocialGrowth,
        "streamable_http",
        "https://mcp.paypal.com/mcp",
        "Orders, payments, invoicing, subscriptions & disputes",
        10,
        1550,
        true,
        "PAYPAL_ACCESS_TOKEN",
        true
    ),
    // ── 6. Search, Web & Creative Media (10) ────────────────────────────────
    mcp!(
        "firecrawl",
        "Firecrawl Scrape",
        "dev.firecrawl/mcp",
        SearchMedia,
        "streamable_http",
        "https://mcp.firecrawl.dev/v2/mcp",
        "Scrape, crawl, map & extract clean web markdown",
        6,
        1300,
        true,
        "FIRECRAWL_API_KEY",
        true
    ),
    mcp!(
        "exa",
        "Exa Neural Search",
        "ai.exa/mcp",
        SearchMedia,
        "streamable_http",
        "https://mcp.exa.ai/mcp",
        "Neural web search & clean page content extraction",
        5,
        1000,
        false,
        "EXA_API_KEY",
        true
    ),
    mcp!(
        "brave-search",
        "Brave Search",
        "com.brave/search-mcp",
        SearchMedia,
        "stdio",
        "npx -y @brave/brave-search-mcp-server --transport stdio",
        "Web, local, news, image & video search via Brave API",
        5,
        950,
        true,
        "BRAVE_API_KEY",
        true
    ),
    mcp!(
        "tavily",
        "Tavily AI Search",
        "com.tavily/mcp",
        SearchMedia,
        "streamable_http",
        "https://mcp.tavily.com/mcp/",
        "AI-optimized web search, extraction & site crawling",
        5,
        1000,
        true,
        "TAVILY_API_KEY",
        true
    ),
    mcp!(
        "fetch",
        "Fetch Web (Native Rust)",
        "io.quel/native-fetch",
        SearchMedia,
        "native_rust",
        "builtin://fetch",
        "0 MiB SSRF-safe public URL fetcher (64 KiB cap)",
        1,
        140,
        false,
        "",
        true
    ),
    mcp!(
        "figma",
        "Figma Design",
        "com.figma/mcp",
        SearchMedia,
        "streamable_http",
        "https://mcp.figma.com/mcp",
        "Design context, frames, components & layout tokens",
        6,
        1100,
        true,
        "FIGMA_ACCESS_TOKEN",
        true
    ),
    mcp!(
        "canva",
        "Canva Brand Kits",
        "com.canva/mcp",
        SearchMedia,
        "streamable_http",
        "https://mcp.canva.com/mcp",
        "Search, view, create & edit Canva designs & brand kits",
        8,
        1250,
        true,
        "CANVA_OAUTH_TOKEN",
        false
    ),
    mcp!(
        "elevenlabs",
        "ElevenLabs Voice",
        "io.elevenlabs/mcp",
        SearchMedia,
        "streamable_http",
        "https://api.elevenlabs.io/v1/mcp",
        "Text-to-speech, voice cloning & sound effects",
        8,
        1200,
        true,
        "ELEVENLABS_API_KEY",
        false
    ),
    mcp!(
        "fal-ai",
        "fal.ai Media Relay",
        "ai.fal/mcp-relay",
        SearchMedia,
        "streamable_http",
        "https://mcp.fal.ai/mcp-relay",
        "Discover models & generate FLUX images, video & audio",
        7,
        1150,
        true,
        "FAL_KEY",
        false
    ),
    mcp!(
        "replicate",
        "Replicate Models",
        "com.replicate/mcp",
        SearchMedia,
        "stdio",
        "npx -y replicate-mcp",
        "Search, compare & run hosted AI image/video models",
        7,
        1150,
        true,
        "REPLICATE_API_TOKEN",
        false
    ),
];

/// Recommended maximum active MCP servers per bot to avoid context bloat.
pub const RECOMMENDED_MAX_ACTIVE_MCPS: usize = 5;

pub fn find_mcp_catalog_entry(id_or_name: &str) -> Option<&'static McpCatalogEntry> {
    CURATED_MCP_CATALOG
        .iter()
        .find(|e| e.id.eq_ignore_ascii_case(id_or_name) || e.name.eq_ignore_ascii_case(id_or_name))
}

pub fn filter_mcp_catalog(
    query: &str,
    category: Option<McpCatalogCategory>,
) -> Vec<&'static McpCatalogEntry> {
    let q = query.trim().to_lowercase();
    CURATED_MCP_CATALOG
        .iter()
        .filter(|e| category.is_none_or(|c| e.category == c))
        .filter(|e| {
            q.is_empty()
                || e.id.contains(&q)
                || e.name.to_lowercase().contains(&q)
                || e.description.to_lowercase().contains(&q)
                || e.category.label().to_lowercase().contains(&q)
        })
        .collect()
}

pub fn catalog_entry_to_plugin(entry: &McpCatalogEntry, enabled: bool) -> McpPlugin {
    let mem = match entry.runtime_tier() {
        McpRuntimeTier::NativeRust | McpRuntimeTier::StreamableHttp => 0.0,
        // Lazy stdio servers stay at 0 MiB until invoked (and return to 0 MiB after idle reap).
        McpRuntimeTier::LazyStdio => 0.0,
    };
    McpPlugin {
        name: entry.name.to_string(),
        transport: format!(
            "{} · {} · {}",
            entry.ram_badge(None),
            entry.auth_kind().label(),
            entry.category.label()
        ),
        enabled,
        tools_count: entry.est_tools,
        memory_mib: mem,
    }
}

pub fn check_mcp_bloat_warning(enabled_count: usize) -> Option<String> {
    if enabled_count > RECOMMENDED_MAX_ACTIVE_MCPS {
        Some(format!(
            "Tip: {enabled_count} MCP servers enabled. Recommended: 3-5 per bot for crisp context quality (quel-mcp-mux still lazy-loads schemas)."
        ))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_sixty_plus_verified_connectors() {
        assert!(CURATED_MCP_CATALOG.len() >= 60);
        assert!(find_mcp_catalog_entry("gmail").is_some());
        assert!(find_mcp_catalog_entry("google-drive").is_some());
        assert!(find_mcp_catalog_entry("buffer").is_some());
        assert!(!filter_mcp_catalog("stripe", None).is_empty());
    }

    #[test]
    fn bloat_warning_triggers_above_five() {
        assert!(check_mcp_bloat_warning(5).is_none());
        assert!(check_mcp_bloat_warning(6).is_some());
    }
}
