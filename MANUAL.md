# Cookie Master Bot — Extension Install Manual

Last verified: 2026-12-12 · Extension version in repo: 0.3.0 · Repo: `snowfox-rubait/cookie-master-bot`

This extension captures cookies for the site in your active tab, encrypts them in the
browser with the cookie-jar **age public key**, and downloads a bundle file:

```text
cookie-master-<site>-<profile>.json
```

You send that `.json` file to `@downloader96bot` in your private chat. The bot imports
it into `cookie-jar` on the server. Plaintext cookies never go through Telegram — only
the encrypted bundle does.

> The age **public** key is safe to expose and is hard-coded in the Firefox build.
> The private identity must never be put in the extension, in git, or in chat.

---

## 1. Which folder for which browser

Do not mix these up. This is the most common install failure.

| Browser | Folder to load | Manifest |
|---|---|---|
| **Zen Browser** | `cookie-grabber-firefox/` | MV2, gecko ID `cookie-master-bot@rubait.snowfox` |
| Firefox, LibreWolf, Waterfox, other Gecko forks | `cookie-grabber-firefox/` | MV2 |
| Chrome, Chromium, Brave, Edge, other Chromium browsers | `cookie-grabber/` | MV3 |
| Safari | Not supported | Needs a Safari conversion + Apple signing; not in this repo |
| Mobile browsers | Not covered here | Firefox Android only takes signed add-ons; use desktop to export |

Each folder contains exactly:

```text
manifest.json
popup.html
popup.js
age.js
```

If a file picker asks for a file, pick `manifest.json` inside the folder.
If a picker asks for a folder, pick the folder that directly contains `manifest.json`.

---

## 2. Get the code

```bash
git clone https://github.com/snowfox-rubait/cookie-master-bot
cd cookie-master-bot
```

Keep the clone somewhere permanent if you use Chromium “Load unpacked” (section 6):
that browser loads the extension **from that folder every start**. Moving or deleting
the folder breaks the extension.

Update later with:

```bash
git pull
```

Then reload / reinstall using the update steps for your browser in section 9.

### Public key note — Firefox vs Chrome build

- **Firefox/Zen build:** `HARDCODED_JAR_PUBLIC_KEY` in
  `cookie-grabber-firefox/popup.js` is already set to the downloader-bot jar key.
  You do not need to paste anything.
- **Chrome/Chromium build:** `HARDCODED_JAR_PUBLIC_KEY` in `cookie-grabber/popup.js`
  is currently **empty**. On first use, open the extension → **Settings**, paste the
  output of `cookie-jar pubkey`, set profile `Default`, and Save. Or hard-code it in
  `popup.js` before loading/packing, the same way the Firefox build does.

---

## 3. First use, in any browser

1. Log in to the target site in a normal tab (for example `https://www.youtube.com`).
   Do not open the extension on a new-tab page, `about:` page, `chrome://` page, or
   the browser start page — those have no site cookies.
2. Click the Cookie Master Bot toolbar icon. Pin it first if your browser hides it
   in an extensions menu.
3. The Cookies tab should list cookies and a count, for example
   `N cookies for www.youtube.com`.
4. Check Settings: public key starts with `age1`, profile is `Default`
   (or another profile name you intend to use consistently).
5. Click **Download Encrypted File**.
6. Send the downloaded `cookie-master-<site>-<profile>.json` to `@downloader96bot`
   in your **private** chat with the bot.
7. The bot should reply that it imported the cookies. Verify with `/cookie list`.

### Using the imported cookie in the bot

Importing alone does **not** wire a site by default. There is no YouTube
profile/rule on the server; only Karigori is wired that way.

For YouTube, pin it once per scope:

```text
/ytdlp <youtube-url> cookie=www.youtube.com/Default
```

That first explicit use pins the selector for `ytdlp:youtube.com`, so later plain
yt-dlp YouTube links reuse it. The bot reports which cookie it used on every job.

Separate scopes need their own first explicit use:

- `youtu.be` links — different host from `youtube.com`
- `/script sub.py <youtube-url> cookie=www.youtube.com/Default` — script scope is
  separate from the yt-dlp scope

Check pins with `/cookie pins`. Clear them with `/cookie unpin <host|all>`.

Re-export and re-import when cookies expire or downloads start failing again
(for example HTTP 429 / sign-in errors return). Importing again from the same
extension install updates that install's jar entry in place.

If two browser profiles both export with the profile name `Default`, the jar
keeps one row per extension install (`/cookie list` shows them as
`Default [1a2b3c4d]` and `Default [9f8e7d6c]`). A `site/profile` selector such
as `www.youtube.com/Default` then matches two rows and is refused as
ambiguous. Pin by the numeric ID that `/cookie list` shows instead
(`cookie-jar` accepts a numeric ID wherever it accepts a selector).

---

## 4. Zen Browser

Zen is a Firefox fork. Use the **Firefox** folder, never the Chrome folder.

### 4.1 Temporary install (quick test, disappears on restart)

1. Open `about:debugging#/runtime/this-firefox` in Zen.
2. Click **Load Temporary Add-on…**
3. Select `cookie-grabber-firefox/manifest.json`.
4. Pin the toolbar icon if needed, then follow section 3.

Temporary add-ons are removed when Zen restarts, and their settings may need to be
re-entered. That is normal Firefox behaviour, not a bug in this extension.

### 4.2 Permanent install, option A — unsigned, Zen only (fastest on your PC)

Many Zen builds accept unsigned extensions if signature enforcement is off.
This is the usual permanent route for personal Zen use.

**Security tradeoff, read first:** `xpinstall.signatures.required = false` disables
signature checking for **all** extensions in that profile, not just this one.
Only do this if you understand that and only install extensions you trust.
Option B (signed) avoids weakening the profile.

Steps:

1. Build an unsigned `.xpi`. The zip must contain `manifest.json` at the **root**
   of the archive, not inside a subfolder:

   ```bash
   cd cookie-master-bot/cookie-grabber-firefox
   zip -r ../cookie-master-bot-firefox.xpi manifest.json popup.html popup.js age.js
   cd ..
   unzip -l cookie-master-bot-firefox.xpi   # manifest.json must be at top level
   ```

2. In Zen, open `about:config`, accept the risk warning.
3. Search for `xpinstall.signatures.required` and set it to **`false`**.
4. Restart Zen.
5. Open `about:addons` → gear icon → **Install Add-on From File…**
6. Select `cookie-master-bot-firefox.xpi` and confirm.
7. Restart Zen again and confirm the extension is still there and still loads cookies.

If Zen rejects the file (“appears to be corrupt”, not signed, or it disappears after
restart), your Zen build is ignoring that preference. Do not keep retrying the same
file — use Option B.

To undo: remove the extension in `about:addons`, then set
`xpinstall.signatures.required` back to `true` in `about:config`.

### 4.3 Permanent install, option B — AMO unlisted signing (recommended, no weakening)

Mozilla signs **unlisted** add-ons automatically: no public listing, no review queue,
usually a couple of minutes. The signed `.xpi` then installs permanently in Zen and
in release Firefox, with signature checks left on.

One-time setup:

1. Create / sign in to an account on addons.mozilla.org.
2. Generate API credentials under **Manage API Keys**
   (`https://addons.mozilla.org/en-US/developers/addon/api/key/`).
   Treat the API secret like a password: never commit it, never paste it in chat.

Sign each release:

```bash
cd cookie-master-bot
# Bump "version" in cookie-grabber-firefox/manifest.json first.
# AMO consumes a version number permanently, even for unlisted uploads.
export WEB_EXT_API_KEY='user:123456:78'      # your AMO JWT issuer
export WEB_EXT_API_SECRET='your-secret'      # your AMO JWT secret

npx web-ext lint --source-dir cookie-grabber-firefox
npx web-ext sign \
  --source-dir cookie-grabber-firefox \
  --artifacts-dir web-ext-artifacts \
  --channel unlisted \
  --api-key "$WEB_EXT_API_KEY" \
  --api-secret "$WEB_EXT_API_SECRET"
ls web-ext-artifacts/*.xpi
```

Install the signed file:

1. Zen → `about:addons` → gear icon → **Install Add-on From File…**
2. Select the signed `.xpi` from `web-ext-artifacts/`.
3. Restart Zen and verify it survives and loads cookies.

Notes:

- The gecko ID is already pinned in the manifest
  (`cookie-master-bot@rubait.snowfox`). Keep it stable; changing it creates a
  different add-on as far as the browser is concerned.
- Unlisted add-ons do **not** auto-update unless you also host an `update_url`
  manifest. For personal use, re-sign and reinstall over the old version after
  code changes. Settings normally carry over because the ID is the same.

---

## 5. Firefox and other Gecko browsers

### Release / Beta Firefox

- Temporary: `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on…**
  → `cookie-grabber-firefox/manifest.json`. Gone on restart.
- Permanent: **signed `.xpi` only** (section 4.3). Release and Beta Firefox will not
  install unsigned extensions permanently, and there is no preference override.

### Developer Edition / Nightly / ESR / unbranded builds

These builds allow disabling signature enforcement:

1. `about:config` → `xpinstall.signatures.required` → `false`
2. Build the unsigned `.xpi` as in section 4.2.
3. `about:addons` → gear → **Install Add-on From File…** → select the `.xpi`.

Same security tradeoff as Zen Option A.

### LibreWolf / Waterfox / other forks

Treat them like Zen: try temporary first, then unsigned-permanent with
`xpinstall.signatures.required = false` if the fork honours it, otherwise use the
AMO-signed `.xpi`. Fork policies differ per release, so verify by restarting.

---

## 6. Chrome, Chromium, Brave, Edge (Chromium)

Use `cookie-grabber/` (MV3). Remember the Chrome build needs the public key pasted
in Settings on first use (section 2).

### 6.1 Load unpacked — the normal permanent-enough route

1. Put the clone in a permanent location you will not move or delete.
2. Open `chrome://extensions` (Edge: `edge://extensions`, Brave: `brave://extensions`).
3. Turn on **Developer mode**.
4. Click **Load unpacked** and select the `cookie-grabber/` folder itself.
5. Pin the extension icon, then follow section 3.

What “permanent” means here:

- It survives browser restarts as long as the folder stays in place **and**
  Developer mode stays on. In current Chrome, turning Developer mode off disables
  unpacked extensions.
- Chrome may warn on startup that a developer-mode / off-store extension is running.
  That warning is expected for this install method.
- To update: `git pull`, then `chrome://extensions` → reload icon on the extension
  card (or **Update** with Developer mode on).

### 6.2 Packing a `.crx` — usually not worth it

`chrome://extensions` → **Pack extension** creates a `.crx` plus a `.pem` private key.

- Keep the `.pem` secret and backed up if you ever pack: it is the extension's
  identity for future packed updates. Never commit it.
- On Windows/macOS Chrome, off-store `.crx` installs are normally disabled /
  greyed out (“not listed in the Chrome Web Store”) with no toggle to re-enable.
  Linux Chromium, Brave, and managed/enterprise policy installs are the exceptions,
  not the rule.
- For personal use on your own machine, Load unpacked (6.1) is the established
  route. Packing only helps if you are distributing through enterprise policy.

### 6.3 Chrome Web Store (private / unlisted)

Publishing to the Chrome Web Store gives a normal permanent install with
auto-updates, at the cost of a developer account, review, and store policy
compliance for a very powerful `cookies` + `<all_urls>` extension. Not recommended
for a personal downloader-bot tool unless you actually need to distribute it to
other people. Load unpacked is the right tradeoff here.

---

## 7. Which method should you use?

| Situation | Use |
|---|---|
| Zen on your PC, want it to survive restarts, accept the tradeoff | Section 4.2 unsigned + `xpinstall.signatures.required=false` |
| Zen or Firefox, want it permanent without weakening signature checks | Section 4.3 AMO unlisted signing |
| Release Firefox | Temporary for a test, AMO-signed for permanent |
| Chrome / Brave / Edge on your PC | Section 6.1 Load unpacked, Developer mode left on |
| Just exporting cookies once | Temporary load in Zen/Firefox is enough; no permanent install needed |

---

## 8. Troubleshooting

| Symptom | Likely cause | Fix |
|---|---|---|
| Stuck on “Loading cookies…” | Old build from before the Firefox callback fix | `git pull` / reinstall from current `main`; the fix is commit `be3a808` |
| “No cookies found” / 0 cookies | Not logged in, or extension opened on a start/`about:`/`chrome://` page | Log in, open the real site tab, then open the extension |
| Extension gone after restart | Temporary add-on (Firefox/Zen), or Chromium Developer mode turned off / folder moved | Use a permanent method above; in Chromium keep Developer mode on and the folder in place |
| Install From File rejects the `.xpi` | Zip structure wrong, or signature required | Check `unzip -l`: `manifest.json` at archive root. If structure is right, your build requires signing — use AMO unlisted |
| Wrong-folder errors / manifest errors | Loaded Chrome folder in Zen/Firefox, or Firefox folder in Chrome | Zen/Firefox = `cookie-grabber-firefox/`; Chromium = `cookie-grabber/` |
| Settings / public key lost | Temporary install, profile reset, or storage cleared | Re-paste the pubkey in Settings; permanent installs keep settings by stable ID |
| Bundle downloads but bot import fails | Wrong recipient pubkey, stale bundle, or wrong file sent | Re-export from the current build, send the fresh `cookie-master-*.json` promptly to the bot private chat |
| Bot downloads still unauthenticated | Cookie imported but not pinned/wired for that scope | First use with `cookie=www.youtube.com/Default`; check `/cookie list` and `/cookie pins` |
| Cookies worked, then stopped | Cookies expired/rotated, or you logged out in the browser | Log in again in the browser, re-export, re-import; same site/profile updates in place |

Debugging a popup that still misbehaves: `about:debugging#/runtime/this-firefox` →
**Inspect** next to the extension → Console, then reopen the popup and read the error.

---

## 9. Updating and uninstalling

**Update**

- Zen/Firefox temporary: `git pull`, then Reload in `about:debugging`, or load the
  temporary add-on again.
- Zen/Firefox permanent unsigned: rebuild the `.xpi` (section 4.2), install from
  file over the old version.
- Zen/Firefox AMO-signed: bump `version` in the manifest, re-sign (section 4.3),
  install the new signed `.xpi` over the old version.
- Chromium unpacked: `git pull`, then reload the extension card in
  `chrome://extensions`.

**Uninstall**

- Zen/Firefox: `about:addons` → extension → Remove. If you set
  `xpinstall.signatures.required=false` only for this, set it back to `true`.
- Chromium: `chrome://extensions` → Remove. You can then turn Developer mode off
  if nothing else needs it.

---

## 10. Security notes

- This extension requests `cookies` and `<all_urls>`. That is effectively
  “read cookies for any site”. Only load builds from your own repo / your own
  signing, never a random `.xpi`/`.crx`/zip from someone else.
- The bundle file is encrypted, but its metadata (site, profile, timestamp,
  recipient) is visible. Still send it only to your own bot private chat.
- Secrets that must never be committed or shared: cookie-jar private identity,
  AMO API secret, Chrome packing `.pem`, and any plaintext cookie export.
- Disabling signature enforcement (Zen/Firefox forks, Developer/Nightly/ESR)
  affects every extension in that profile. The AMO-signed route avoids that.

---

## Sources checked for browser install rules

- Mozilla extension signing: release/beta Firefox requires signed extensions;
  Developer/Nightly/ESR can disable enforcement with
  `xpinstall.signatures.required`. https://wiki.mozilla.org/Addons/Extension_Signing
- AMO unlisted signing returns a signed `.xpi` without a public listing;
  install via `about:addons` → Install Add-on From File.
- Zen permanent unsigned installs in the wild use
  `xpinstall.signatures.required=false` + Install Add-on From File, with AMO
  signing as the fallback when a Zen build ignores the preference.
- Chromium Load unpacked is the supported personal/developer route; off-store
  `.crx` installs are disabled on Windows/macOS Chrome, and unpacked extensions
  need Developer mode left on in current Chrome.
