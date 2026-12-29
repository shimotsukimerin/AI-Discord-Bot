# AI-Discord-Bot

A Discord AI bot written in Rust powered by the Google Gemini API.

## Requirements

- [Rust](https://rustup.rs/) (install via `rustup`, then restart your terminal)
- A **Discord Bot Token** from the [Discord Developer Portal](https://discord.com/developers/applications)
  - Under **Bot → Privileged Gateway Intents**, enable:
    - **Server Members Intent**
    - **Message Content Intent**
- A **Google Gemini API Key** from [Google AI Studio](https://aistudio.google.com/apikey)

## Setup

1. Clone this repository and enter the folder:
   ```bash
   git clone [<your-repo-url>](https://github.com/shimotsukimerin/AI-Discord-Bot)
   cd AI-Discord-Bot
   ```
2. Copy the example configuration file:
   ```bash
   # Windows (PowerShell)
   Copy-Item config.example.toml config.toml

   # macOS / Linux
   cp config.example.toml config.toml
   ```
3. Open `config.toml` and fill in your credentials:
   ```toml
   [discord]
   token = "YOUR_DISCORD_BOT_TOKEN"

   [gemini]
   api_key = "YOUR_GEMINI_API_KEY"
   ```
   *(Optional: you can also provide `DISCORD_TOKEN` and `GEMINI_API_KEY` as environment variables.)*

## How to Run

### Quick start (development)
```bash
cargo run
```
> The first run will download and compile dependencies (takes ~1–2 minutes). Subsequent runs start in a few seconds.

### Build a standalone executable (recommended for daily use)
```bash
cargo build --release
```
The compiled binary will be created at:
- **Windows:** `target\release\ai-discord-bot.exe`
- **macOS / Linux:** `target/release/ai-discord-bot`

Run the binary directly from the project folder (keep `config.toml` and the `prompts/` folder next to it).
