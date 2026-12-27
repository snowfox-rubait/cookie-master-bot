# 🍪 Cookie Master Bot

**Get your browser cookies to a headless bot/server without plaintext ever touching the transport** — the extension encrypts cookies with your [age](https://age-encryption.org/) public key inside the browser and downloads an encrypted bundle file; `cookie-jar` on the server imports ciphertext only and decrypts on demand, in memory, for `yt-dlp`, `gallery-dl`, `aria2`, or your own scripts. For people running a downloader bot (e.g. over Telegram) who still refuse to ship plaintext `cookies.txt` files around.

**Status:** personal project in real use by the author's downloader bot; extension version 0.3.0, MIT licensed. **No tagged GitHub release yet** — build `cookie-jar` from source (below); a tag-triggered release workflow exists but has not been exercised for this repo. Extension install (incl. permanent install on Zen/Firefox/Chromium) is documented step-by-step in [MANUAL.md](MANUAL.md).

> **Never share real cookies, age private keys/identities, auth tokens, passwords, or encrypted bundles** — not in issues, PRs, screenshots, or chat. Anyone with your cookies has your sessions. Use dummy data (`example.com`, throwaway keys) for reports and demos.

## The Cookie Master ecosystem

Three repos, one idea: **cookies are encrypted with [age](https://age-encryption.org/) inside the browser, before they leave it** — everything downstream only ever handles ciphertext, and decryption happens on demand, in memory.

| Repo | What it does | Use it when |
|---|---|---|
| [cookie-master](https://github.com/snowfox-rubait/cookie-master) | Desktop version: extension encrypts and sends to a local `cookie-jar` listener (127.0.0.1 only); Rust CLI + TUI decrypts on demand to stdout | You want cookies on your own machine for `yt-dlp`, `gallery-dl`, `curl` |
| [cookie-master-bot](https://github.com/snowfox-rubait/cookie-master-bot) | Bot/headless version: extension downloads an age-encrypted bundle file; `cookie-jar import` stores ciphertext; no listener, no TUI | Cookies must travel over an untrusted channel (e.g. Telegram) to a server/bot |
| [yt-dlp-cookie-master](https://github.com/snowfox-rubait/yt-dlp-cookie-master) | yt-dlp plugin that calls `cookie-jar use` and injects decrypted cookies into yt-dlp in memory | You use yt-dlp and don't want a plaintext `cookies.txt` or process-substitution wrappers |

## Quickstart

```bash
# 1. Build cookie-jar (Rust 1.75+, SQLite bundled)
git clone https://github.com/snowfox-rubait/cookie-master-bot
cd cookie-master-bot/cookie-jar && cargo build --release
# binary at ./target/release/cookie-jar

# 2. On the bot/server host: initialize and get the public key
cookie-jar init
cookie-jar pubkey   # safe to expose; paste into extension Settings (or hard-code in popup.js)

# 3. Load the extension unpacked (see MANUAL.md for Zen/Firefox/Chromium specifics),
#    visit a site, click "Download Encrypted File" -> cookie-master-<site>-<profile>.json

# 4. Send the bundle to the server however you like (it is ciphertext), then:
cookie-jar import cookie-master-example.com-Default.json
cookie-jar list
yt-dlp --cookies <(cookie-jar use --site example.com --profile Default) "https://..."
```

Full setup, selectors, unattended unlocking, and security notes are below.

## Screenshots / demo

_No screenshots yet — captures must use dummy data only, never a real session or bundle. Wanted: extension popup downloading a bundle for a dummy site, and a terminal `import` -> `list` -> `use` flow with a throwaway jar. Contributions welcome; follow the redaction rules in [CONTRIBUTING.md](CONTRIBUTING.md)._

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

Each extension install sends a random install id (`unique_id`) in its bundles, so two browser profiles that both use the profile name `Default` get two jar rows instead of overwriting each other. `cookie-jar list` shows the first 8 characters of the id next to the profile name (`Default [1a2b3c4d]`). When two rows share a site and profile name, `site/profile` and `--site/--profile` stop with an "ambiguous" error instead of picking one: select those rows by numeric ID. Existing bot pins saved as a `site/profile` selector also start failing closed once a second row with that site and profile name appears; re-pin them by numeric ID. Bundles from older extensions carry no id and keep updating the one shared row as before. Reinstalling the extension, or clearing its storage, makes a new id, so its next import is a new row; delete the old row with `cookie-jar delete <id>`. The first run after upgrading copies the database to `jar.db.pre-unique-id.bak` before it adds the new column, and never overwrites an existing backup.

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

For a ready-made, hardened systemd service (dedicated user, identity via `LoadCredential=`, a private runtime directory for `materialize`), see [docs/systemd.md](docs/systemd.md) and [examples/systemd/dlbot.service](examples/systemd/dlbot.service).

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

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for dev setup, tests, and the security rules (never attach real cookies/keys/tokens/bundles). Security reports: [SECURITY.md](SECURITY.md).

## License

MIT
