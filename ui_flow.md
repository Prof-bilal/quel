# Quel UI Flow & Architecture

> Source: [Excalidraw UI Direction](https://excalidraw.com/#json=QF1rO-S15r4SLueLoFP5Q,LPOMgMsNnuT6ZDQ-qpg1oQ)

This document captures the UI direction, screen wireframes, and navigation architecture for **Quel**.

---

## 1. Application Shell & Layout

The application is structured around three top-level shell regions:

- **Global Sidebar Navigation** (and slide-out/floating **Panel**)
- **Top Navigation Bar**
- **Dynamic Main Content Workspace** (`Workspace View`)

```mermaid
flowchart TD
    Shell["Application Shell & Layout"]
    Shell --> Sidebar["Global Sidebar Navigation"]
    Shell --> TopBar["Top Navigation Bar"]
    Shell --> Main["Dynamic Main Content Workspace"]

    TopBar --> Search["Global Search & Command Bar"]
    TopBar --> Profile["User Profile Dropdown"]
    TopBar --> ConnectBtn["Connect Provider Button"]
    ConnectBtn --> ConnectModal["Connect Provider Modal"]
    ConnectModal --> ProviderTab["Select Provider Tab"]
    ProviderTab -->|Standard Cloud| Cloud["Cloud Providers View"]
    ProviderTab -->|Self-Hosted / Gateway| Other["Other Providers View"]

    Main --> Workspace["Workspace View"]
    Sidebar --> NavChat["Chat / Studio"] --> Workspace
    Sidebar --> NavKB["Knowledge Base / RAG"] --> Workspace
    Sidebar --> NavWF["Workflow Builder"] --> Workspace
    Sidebar --> NavSocial["Social Hub"] --> Workspace
    Sidebar --> NavSettings["Settings"] --> Workspace
    Sidebar --> NavAbout["About"] --> Workspace

    Workspace -->|Chat Selected| ChatScreen["Chat & Studio Screen"]
    Workspace -->|Knowledge Selected| KBScreen["Knowledge Base Screen"]
    Workspace -->|Workflows Selected| WFScreen["Workflow & Agent Screen"]
    Workspace -->|Social Selected| SocialScreen["Social Hub Screen"]
    Workspace -->|Settings Selected| SettingsScreen["Settings Screen"]
    Workspace -->|About Selected| AboutScreen["About Screen"]
```

---

## 2. Navigation Panel & Sidebar

The wireframe **Panel** (`agent bar`, `Plugin`, `Skills`, `Providers and quota`, `Social Hub`, `Settings`, `About`) and the **Global Sidebar Navigation** map to the core destinations in Quel:

| Navigation Item | Target View / Screen |
|---|---|
| **Agent Bar / Chat & Studio** | Agent Bar + Chat / Studio Workspace |
| **Knowledge Base / RAG** | Document Ingestion & Vector Store Management |
| **Workflow Builder** | Visual Node-Based Canvas & Run/Debug Console |
| **Plugins** | Plugin Directory & Connection Detail |
| **Skills** | Skills Directory, Detail & New Skill Creation |
| **Providers and Quota** | Provider & Usage List, Model Selection & Connect Provider |
| **Social Hub** | Community Workflows & Prompts |
| **Settings** | Appearance, Hyperparameters, Vault, DB, Proxy |
| **About** | Version, Updates, Licenses & Community Links |

---

## 3. Screen Wireframes & Interaction Flows

### 3.1 Agent Bar & Agent Workspace (`Quel`)
- **Left Pane — Agent Bar**:
  - Lists configured agents (e.g., `Researcher`, `CTO`, `CMO`) with their name and short description (`desc`).
  - Bottom action: **`New Agent`** button.
- **Right Pane — Contextual Agent View** (switches based on action):
  1. **Create New Agent** (triggered by `New Agent`):
     - Fields: `Name`, `Inst` (Instructions / System Prompt), `Model`.
  2. **Agent Chat & Reasoning** (triggered by selecting an agent, e.g., `CTO`):
     - Header: `provider : model`
     - `thinking` section (reasoning/thought trace)
     - `output` section (response output)
     - `CTO : detail`
     - Chat input bar with `@<Agent>` mention support (e.g., `@CTO`).
  3. **Agent Terminal** (triggered from agent row):
     - Dedicated `Agent terminal` pane on the right for command/execution output.

### 3.2 Plugins
- **Right Pane — Plugins List**:
  - Header: `Plugins`
  - List of plugin cards, each showing `logo`, `Name`, and a `connect` button.
- **Left Pane — Plugin Detail** (triggered by clicking `connect`):
  - Displays `Logo`, `Name`, `description`, `abilities / powers`, and a **`connect to Quel`** action button.

### 3.3 Skills
- **Right Pane — Skills List**:
  - Header: `Skills`
  - List of skills, each showing `Name`, `desc`, and a `connect` button.
  - Bottom action: **`New skills`** button.
- **Left Pane — Skill Detail / Creation**:
  - Selecting `connect` opens the skill detail (`name`, `Detail`, `etc`).
  - Selecting `New skills` opens the **`New Skill`** form (`name`, `desc`).

### 3.4 Providers, Quota & Model Selection
- **Right Pane — Provider and Usage**:
  - Columns: `Provider` | `Usage` (e.g., `ChatGpt`).
  - Bottom action: **`Connect Provider`** button.
- **Left Pane — Models** (triggered by selecting a connected provider, e.g., `ChatGpt`):
  - Header: `Models`
  - Radio-button list of available models (e.g., `Gpt 6.3 Sol` with radio selector; consistent across providers — *"Same for all"*).
- **Connect Provider Flow** (triggered by `Connect Provider`):
  - Opens **Connect** panel with provider options (e.g., `claude` -> `Login`) and **`Local Models`** (`Local Modals` in wireframe).
  - **Cloud OAuth / Login Modal** (e.g., `Claude`): shows `Logo`, `Claude`, `desc`, login code / auth instructions (`Login code or what need here show`), and `login` button.
  - **Local Models Form**: shows local configuration fields (`name`, `id`, etc.).

---

## 4. Detailed Workspace Screens & Modals

### 4.1 Top Navigation Bar & Connect Provider Modal
- **Top Navigation Bar**:
  - `Global Search & Command Bar`
  - `User Profile Dropdown`
  - `Connect Provider Button` -> opens **Connect Provider Modal** -> **Select Provider Tab**:
    - **Standard Cloud** -> **Cloud Providers View**:
      - `OpenAI Config (API Key, Org ID)`
      - `Anthropic Config (API Key)`
      - `Google Gemini Config (API Key)`
      - `Mistral AI Config (API Key)`
    - **Self-Hosted / Gateway** -> **Other Providers View**:
      - `Ollama Configuration`
        - `Base URL: http://localhost:11434`
        - `Model Puller & Local Tag Fetcher`
      - `Llama.cpp Server`
        - `Server URL & Port`
        - `Context Size & Temperature Defaults`
      - `OmniRoute Multi-Proxy`
        - `OmniRoute API Key`
        - `Failover & Load Balancing Strategy`
      - `Generic OpenAI-Compatible Endpoint`

### 4.2 Chat & Studio Screen
- `Active Model Selector`
- `Conversation History & Message List`
- `Input Area, Attachments, System Prompt`

### 4.3 Knowledge Base Screen (RAG)
- `Document Ingestion & Chunking`
- `Vector Store Index Management`

### 4.4 Workflow & Agent Screen
- `Visual Node-Based Canvas`
- `Run & Debug Console`

### 4.5 Social Hub Screen
- `Trending Workflows & Prompts`
- `Card: Author, Stars, Model Tag`
- `One-Click Import to Local Workspace`
- `Publish My Workflow / Prompt`

### 4.6 Settings Screen
- **Settings Sections**:
  - `Appearance, Theme, System Locale`
  - `Default Hyperparameters (Top-P, Temp)`
  - `Encrypted API Key & Secrets Vault`
  - `Database Export, Import & Clean Cache`
  - `HTTP / SOCKS5 Proxy Configuration`

### 4.7 About Screen
- `Version 1.0.0 Production`
- `Check for Updates System`
- `Open Source Licenses & Attribution`
- `GitHub Repository, Discord, Docs`
