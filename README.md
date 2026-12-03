# 🍪 Cookie Master Bot

Cookie Master Bot is a bot-oriented copy of Cookie Master. It keeps the browser cookie capture and age encryption, but changes transport and runtime shape:

- The browser extension downloads an encrypted bundle file instead of POSTing to a local listener.
- `cookie-jar` imports that bundle and stores only ciphertext in SQLite.
- There is no TUI and no HTTP listener.
- At runtime, `cookie-jar` decrypts on demand for tools such as yt-dlp, gallery-dl, aria2, or custom scripts.

The original `cookie-master` repository remains the local-first desktop version. This repository is for the downloader-bot use case: encrypted cookie bundles can travel over an untrusted channel such as Telegram because the cookies are encrypted before transport.

---

## How it works

```text
Browser extension
  → captures cookies for the current site
  → encrypts the Netscape cookie text with the cookie-jar age public key
  → downloads cookie-master-<site>-<profile>.json

cookie-jar import <bundle.json>
  → validates bundle version, recipient, site, profile, freshness, and age ciphertext shape
  → stores only encrypted_cookies in SQLite

cookie-jar use <selector>
  → decrypts in memory and streams Netscape cookies to stdout

cookie-jar materialize <selector> --out /run/dlbot/cookies/site.txt
  → decrypts to a short-lived 0600 file for tools that require a path
```

The bundle is JSON with an age-encrypted cookie payload:

```json
{
  "version": 1,
  "kind": "cookie-master-bot-bundle",
  "site": "example.com",
  "profile": "Default",
  "created_at": 1764787200,
  "recipient": "age1...",
  "encrypted_cookies": "<base64 age ciphertext>"
}
```

Importing the same `(site, profile)` pair updates the stored ciphertext in place.

---

## Components

| Component | Description |
|---|---|
| `cookie-jar/` | Rust CLI for init/import/list/use/materialize/export/delete/rename/pubkey |
| `cookie-grabber/` | Chrome / Chromium extension (Manifest V3) |
| `cookie-grabber-firefox/` | Firefox extension (Manifest V2, gecko ID included) |

---

## Build

```bash
git clone https://github.com/snowfox-rubait/cookie-master-bot
cd cookie-master-bot/cookie-jar
cargo build --release
# binary at: ./target/release/cookie-jar
```

Requires Rust 1.75+. SQLite is bundled.

---

## Setup

```bash
# 1. Initialize the jar. This sets a master password and generates an age keypair.
cookie-jar init

# Optional bot identity file: write the raw age identity to a 0600 file for a service.
cookie-jar init --identity-file /etc/dlbot/cookie-jar/identity.txt

# 2. Print the public key.
cookie-jar pubkey
```

Put the public key in the extension in one of two ways:

1. Paste it into the extension Settings tab, or
2. Hard-code it in `popup.js` by setting `HARDCODED_JAR_PUBLIC_KEY`.

The public key is safe to expose. The private identity must stay on the cookie-jar host.

Load the extension:

- Chrome/Chromium: open `chrome://extensions/`, enable Developer mode, choose **Load unpacked**, select `cookie-grabber/`.
- Firefox: open `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on**, select a file in `cookie-grabber-firefox/`.

Then visit a site, open the extension, and click **Download Encrypted File**. Import the downloaded bundle on the bot host:

```bash
cookie-jar import cookie-master-example.com-Default.json
cookie-jar list
```

---

## Usage

Selectors may be a numeric ID, `site/profile`, or a unique profile name. Use `--site` and `--profile` when a profile name is ambiguous.

```bash
cookie-jar list
cookie-jar import <bundle.json>
cookie-jar use <selector>
cookie-jar use --site example.com --profile Default
cookie-jar materialize <selector> --out /run/dlbot/cookies/example.txt
cookie-jar export <selector> --out ~/cookies/
cookie-jar export --all --out ~/cookies/
cookie-jar delete <selector>
cookie-jar rename <selector> <new-name>
cookie-jar pubkey
```

### Runtime examples

Stream cookies to a tool that accepts stdin or process substitution:

```bash
yt-dlp --cookies <(cookie-jar use --site karigoripathsala.com --profile Default) "https://..."
cookie-jar use 1 | yt-dlp --cookies - "https://..."
```

For tools that require a file path, materialize a short-lived file and delete it after the job:

```bash
cookie-jar materialize --site example.com --profile Default --out /run/dlbot/cookies/example.txt
# run the tool with that path
rm -f /run/dlbot/cookies/example.txt
```

`materialize` and `export` write files with `0600` permissions on Unix. Prefer `use` when the tool can consume a pipe.

---

## Unlocking for unattended bot jobs

`cookie-jar` resolves the age identity in this order:

1. `COOKIE_JAR_IDENTITY_FILE`: path to a file containing the raw age identity.
2. `COOKIE_JAR_IDENTITY`: raw age identity in the process environment.
3. `COOKIE_JAR_PASSWORD`: master password for the encrypted private key in `config.json`.
4. Interactive password prompt on stderr.

For a bot service, prefer `COOKIE_JAR_IDENTITY_FILE` pointing at a `0600` secret file owned by the cookie-jar service user, or a systemd credential. Keep raw identities and passwords out of git, shell history, logs, and child-process environments.

Set `COOKIE_JAR_HOME` to choose the config/database directory explicitly, for example:

```bash
COOKIE_JAR_HOME=/var/lib/cookie-jar cookie-jar list
```

Without `COOKIE_JAR_HOME`, the OS project config directory is used:

| OS | Path |
|---|---|
| Linux | `~/.config/CookieJar/` |
| macOS | `~/Library/Application Support/com.rubait.CookieJar/` |
| Windows | `%APPDATA%\rubait\CookieJar\config\` |

Files: `config.json` (public key + password-wrapped private key) and `jar.db` (SQLite ciphertext store).

---

## Security notes

- Cookies are encrypted in the browser with the cookie-jar age public key before the bundle file is created. Telegram or any other file transport only sees ciphertext plus bundle metadata.
- The extension public key can be hard-coded; it only lets someone encrypt cookies to this jar. Sender trust for the bot use case comes from owner-only bot intake.
- `cookie-jar import` checks the bundle recipient, site/profile shape, bundle freshness, base64 payload, and age ciphertext header before storing it.
- Decryption validates that decrypted cookie domains match the stored profile site.
- `cookie-jar use` streams decrypted cookies to stdout. `materialize` is the explicit path-based option for tools that need a file; the caller should use a private runtime directory and delete the file after the job.
- The private key is password-wrapped in `config.json` by default. If you use `--identity-file`, `COOKIE_JAR_IDENTITY_FILE`, or `COOKIE_JAR_IDENTITY`, treat that value as a full cookie-jar secret.

---

## License

MIT
