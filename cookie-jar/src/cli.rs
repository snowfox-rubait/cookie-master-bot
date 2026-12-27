use age::secrecy::ExposeSecret;
use age::{x25519, Encryptor};
use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose, Engine as _};
use rpassword::read_password;
use serde::Deserialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::{config, db};

pub use clap::{Parser, Subcommand};

const BUNDLE_KIND: &str = "cookie-master-bot-bundle";
const BUNDLE_VERSION: u32 = 1;
const MAX_BUNDLE_AGE_SECS: i64 = 30 * 24 * 60 * 60;
const MAX_BUNDLE_FUTURE_SECS: i64 = 5 * 60;

#[derive(Parser, Debug)]
#[command(author, version, about = "Cookie Jar — encrypted cookie storage for bot/runtime use")]
#[command(propagate_version = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Initialize the cookie jar: set master password, generate keys.
    Init {
        /// Also write the raw age identity to this file (0600 on Unix) for a bot service.
        #[arg(long)]
        identity_file: Option<PathBuf>,
    },

    /// List all stored cookie profiles.
    List,

    /// Import an encrypted cookie bundle downloaded by the browser extension.
    Import {
        /// Path to the encrypted bundle JSON file.
        path: PathBuf,
    },

    /// Decrypt and stream a cookie profile to stdout.
    ///
    /// Selector may be a numeric ID, `site/profile`, or a unique profile name.
    /// Use --site and --profile when the selector would be ambiguous.
    Use {
        selector: Option<String>,
        #[arg(long)]
        site: Option<String>,
        #[arg(long)]
        profile: Option<String>,
    },

    /// Decrypt a cookie profile to a short-lived 0600 file for tools that need a path.
    Materialize {
        selector: Option<String>,
        #[arg(long)]
        site: Option<String>,
        #[arg(long)]
        profile: Option<String>,
        /// Output file path. The caller owns deleting it after the job.
        #[arg(long)]
        out: PathBuf,
    },

    /// Export decrypted cookie profile(s) to Netscape .txt files on disk.
    Export {
        selector: Option<String>,
        #[arg(long)]
        site: Option<String>,
        #[arg(long)]
        profile: Option<String>,
        /// Export all profiles.
        #[arg(long)]
        all: bool,
        /// Output directory (defaults to current directory).
        #[arg(long)]
        out: Option<String>,
    },

    /// Print the public key to hard-code or paste into the browser extension.
    #[command(name = "pubkey")]
    Pubkey,

    /// Delete a stored cookie profile.
    Delete {
        selector: Option<String>,
        #[arg(long)]
        site: Option<String>,
        #[arg(long)]
        profile: Option<String>,
    },

    /// Rename a cookie profile.
    Rename {
        /// Numeric ID, `site/profile`, or unique profile name.
        selector: String,
        /// The new profile name.
        name: String,
    },
}

#[derive(Deserialize, Debug)]
struct CookieBundle {
    version: u32,
    kind: String,
    site: String,
    profile: String,
    created_at: i64,
    recipient: String,
    encrypted_cookies: String,
    /// The exporting extension install's identity (#13). Optional within
    /// bundle version 1: bundles from older extensions have none and import
    /// through the legacy (site, profile) path.
    #[serde(default)]
    unique_id: Option<String>,
}

// ─── init ────────────────────────────────────────────────────────────────────

pub fn handle_init(identity_file: Option<&Path>) -> Result<()> {
    if config::load_config().is_ok() {
        eprintln!("⚠️  Cookie Jar is already initialized.");
        eprintln!("    Re-initializing will NOT migrate existing cookies.");
        eprint!("    Continue? [y/N] ");
        std::io::stdout().flush()?;
        let mut input = String::new();
        std::io::stdin().read_line(&mut input)?;
        if !input.trim().eq_ignore_ascii_case("y") {
            println!("Cancelled.");
            return Ok(());
        }
    }

    eprint!("New master password: ");
    std::io::stdout().flush()?;
    let password = read_password().context("Failed to read password")?;

    eprint!("Confirm master password: ");
    std::io::stdout().flush()?;
    let password_confirm = read_password().context("Failed to read password confirmation")?;

    if password != password_confirm {
        bail!("Passwords do not match. Initialization cancelled.");
    }
    if password.is_empty() {
        bail!("Master password cannot be empty.");
    }

    let identity = x25519::Identity::generate();
    let public_key = identity.to_public().to_string();
    let private_key_str = identity.to_string();

    let encryptor = Encryptor::with_user_passphrase(password.into());
    let mut encrypted_private_key: Vec<u8> = vec![];
    let mut writer = encryptor.wrap_output(&mut encrypted_private_key)?;
    writer.write_all(private_key_str.expose_secret().as_bytes())?;
    writer.finish()?;

    config::save_config(public_key.clone(), encrypted_private_key)?;
    db::init_db()?;

    if let Some(path) = identity_file {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, format!("{}\n", private_key_str.expose_secret()))?;
        config::set_private_permissions(path)?;
        println!("Wrote bot identity file: {}", path.display());
    }

    println!("\n✅  Cookie Jar initialized!");
    println!("\nYour public key:\n  {}", public_key);
    println!("\nHard-code that public key in the extension, or paste it into extension Settings.");
    Ok(())
}

// ─── pubkey ──────────────────────────────────────────────────────────────────

pub fn handle_pubkey() -> Result<()> {
    let config = config::load_config()?;
    println!("{}", config.public_key);
    Ok(())
}

// ─── list ────────────────────────────────────────────────────────────────────

pub fn handle_list() -> Result<()> {
    let profiles = db::list_profiles()?;
    if profiles.is_empty() {
        println!("The cookie jar is empty. Import an encrypted bundle from the extension.");
        return Ok(());
    }
    println!(
        "\n{:<5}  {:<30}  {:<31}  {}",
        "ID", "Site", "Profile", "Saved At"
    );
    println!("{}", "─".repeat(86));
    for p in profiles {
        println!(
            "{:<5}  {:<30}  {:<31}  {}",
            p.id,
            p.site,
            p.display_profile(),
            p.created_at
        );
    }
    println!();
    Ok(())
}

// ─── import ──────────────────────────────────────────────────────────────────

fn now_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn validate_bundle(bundle: &CookieBundle, config: &config::Config) -> Result<()> {
    if bundle.version != BUNDLE_VERSION {
        bail!("Unsupported bundle version {}.", bundle.version);
    }
    if bundle.kind != BUNDLE_KIND {
        bail!("Unsupported bundle kind '{}'.", bundle.kind);
    }
    if bundle.recipient != config.public_key {
        bail!("Bundle recipient does not match this cookie jar public key.");
    }
    if bundle.site.trim().is_empty()
        || bundle.site.contains("://")
        || bundle.site.contains('/')
        || bundle.site.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        bail!("Bundle site is not a valid hostname.");
    }
    if bundle.profile.trim().is_empty() || bundle.profile.chars().any(|c| c.is_control()) {
        bail!("Bundle profile is empty or invalid.");
    }
    if let Some(uid) = bundle.unique_id.as_deref() {
        if !db::is_valid_unique_id(uid) {
            bail!("Bundle unique_id is not a lowercase UUID.");
        }
    }
    let now = now_unix_secs();
    if bundle.created_at > now + MAX_BUNDLE_FUTURE_SECS {
        bail!("Bundle created_at is in the future.");
    }
    if bundle.created_at < now - MAX_BUNDLE_AGE_SECS {
        bail!("Bundle is older than 30 days; export a fresh one.");
    }
    let encrypted = general_purpose::STANDARD
        .decode(&bundle.encrypted_cookies)
        .context("Bundle encrypted_cookies is not valid base64")?;
    age::Decryptor::new(&encrypted[..]).context("Bundle encrypted_cookies is not a valid age ciphertext")?;
    Ok(())
}

pub fn handle_import(path: &Path) -> Result<()> {
    let config = config::load_config().context("Cookie Jar not initialized. Run `cookie-jar init` first.")?;
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read bundle '{}'", path.display()))?;
    let bundle: CookieBundle = serde_json::from_str(&raw)
        .with_context(|| format!("Bundle '{}' is not valid cookie-master-bot JSON", path.display()))?;
    validate_bundle(&bundle, &config)?;
    let action = db::save_profile(
        &bundle.site,
        &bundle.profile,
        bundle.unique_id.as_deref(),
        &bundle.encrypted_cookies,
    )?;
    let verb = if action == db::SaveAction::Updated { "Updated" } else { "Imported" };
    println!("✅  {}: {} / {}", verb, bundle.site, bundle.profile);
    Ok(())
}

// ─── profile resolution + decryption ─────────────────────────────────────────

fn resolve_profile(
    selector: Option<&str>,
    site: Option<&str>,
    profile: Option<&str>,
) -> Result<db::CookieProfile> {
    if let (Some(site), Some(profile)) = (site, profile) {
        return db::get_profile_by_site_profile(site, profile);
    }
    if site.is_some() || profile.is_some() {
        bail!("Pass both --site and --profile, or pass a selector.");
    }
    let selector = selector.context("Provide a profile selector or --site/--profile.")?;
    if let Ok(id) = selector.parse::<i64>() {
        return db::get_profile(id).with_context(|| format!("No profile with ID {}. Run `list`.", id));
    }
    if let Some((site, profile)) = selector.split_once('/') {
        return db::get_profile_by_site_profile(site, profile);
    }
    let matches = db::list_profiles_by_profile(selector)?;
    match matches.len() {
        1 => Ok(matches.into_iter().next().unwrap()),
        0 => bail!("No profile named '{}'. Run `list`.", selector),
        _ => bail!("Profile name '{}' is ambiguous; pass --site and --profile.", selector),
    }
}

fn load_identity() -> Result<x25519::Identity> {
    if let Ok(path) = std::env::var("COOKIE_JAR_IDENTITY_FILE") {
        if !path.trim().is_empty() {
            let raw = std::fs::read_to_string(&path)
                .with_context(|| format!("Failed to read COOKIE_JAR_IDENTITY_FILE '{}'", path))?;
            return raw
                .trim()
                .parse()
                .map_err(|_| anyhow::anyhow!("COOKIE_JAR_IDENTITY_FILE does not contain a valid age identity"));
        }
    }
    if let Ok(raw) = std::env::var("COOKIE_JAR_IDENTITY") {
        if !raw.trim().is_empty() {
            return raw
                .trim()
                .parse()
                .map_err(|_| anyhow::anyhow!("COOKIE_JAR_IDENTITY is not a valid age identity"));
        }
    }

    let config = config::load_config().context("Cookie Jar not initialized. Run `cookie-jar init` first.")?;
    let password = match std::env::var("COOKIE_JAR_PASSWORD") {
        Ok(p) if !p.is_empty() => p,
        _ => {
            eprint!("🔑  Master password: ");
            std::io::stderr().flush()?;
            read_password().context("Failed to read password")?
        }
    };

    let enc_privkey_bytes = config.encrypted_private_key_bytes()?;
    let privkey_decryptor = age::Decryptor::new(&enc_privkey_bytes[..])
        .context("Failed to parse encrypted private key")?;
    let scrypt_identity = age::scrypt::Identity::new(password.into());
    let mut privkey_bytes: Vec<u8> = vec![];
    let mut privkey_reader = privkey_decryptor
        .decrypt(std::iter::once(&scrypt_identity as &dyn age::Identity))
        .context("Wrong master password or corrupt key")?;
    privkey_reader
        .read_to_end(&mut privkey_bytes)
        .context("Failed to read decrypted private key")?;
    let private_key_str = String::from_utf8(privkey_bytes).context("Private key is not valid UTF-8")?;
    private_key_str
        .trim()
        .parse()
        .map_err(|_| anyhow::anyhow!("Failed to parse private key — config may be corrupt"))
}

fn host_matches(cookie_domain: &str, site: &str) -> bool {
    let cookie_domain = cookie_domain.trim_start_matches('.').to_ascii_lowercase();
    let site = site.trim_start_matches('.').to_ascii_lowercase();
    cookie_domain == site
        || site.ends_with(&format!(".{}", cookie_domain))
        || cookie_domain.ends_with(&format!(".{}", site))
}

fn validate_cookie_domains(decrypted: &[u8], site: &str) -> Result<()> {
    let text = std::str::from_utf8(decrypted).context("Decrypted cookies are not valid UTF-8")?;
    let mut seen = 0usize;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 7 {
            bail!("Decrypted cookie file contains a malformed Netscape line.");
        }
        if !host_matches(fields[0], site) {
            bail!("Decrypted cookie domain '{}' does not match profile site '{}'.", fields[0], site);
        }
        seen += 1;
    }
    if seen == 0 {
        bail!("Decrypted cookie file contains no cookies.");
    }
    Ok(())
}

fn decrypt_profile(profile: &db::CookieProfile) -> Result<Vec<u8>> {
    let identity = load_identity()?;
    let cookie_decryptor = age::Decryptor::new(&profile.encrypted_cookies[..])
        .context("Failed to parse encrypted cookie blob")?;
    let mut cookie_reader = cookie_decryptor
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .context("Failed to decrypt cookies — wrong key?")?;
    let mut decrypted: Vec<u8> = vec![];
    cookie_reader
        .read_to_end(&mut decrypted)
        .context("Failed to read decrypted cookie data")?;
    validate_cookie_domains(&decrypted, &profile.site)?;
    Ok(decrypted)
}

fn write_private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, bytes).with_context(|| format!("Failed to write '{}'", path.display()))?;
    config::set_private_permissions(path)?;
    Ok(())
}

// ─── use / materialize / export ──────────────────────────────────────────────

pub fn handle_use(selector: Option<&str>, site: Option<&str>, profile: Option<&str>) -> Result<()> {
    let profile = resolve_profile(selector, site, profile)?;
    let decrypted = decrypt_profile(&profile)?;
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    handle.write_all(&decrypted)?;
    handle.flush()?;
    Ok(())
}

pub fn handle_materialize(
    selector: Option<&str>,
    site: Option<&str>,
    profile: Option<&str>,
    out: &Path,
) -> Result<()> {
    let profile = resolve_profile(selector, site, profile)?;
    let decrypted = decrypt_profile(&profile)?;
    write_private_file(out, &decrypted)?;
    println!("{}", out.display());
    Ok(())
}

pub fn handle_export(
    selector: Option<&str>,
    site: Option<&str>,
    profile: Option<&str>,
    all: bool,
    out_dir: Option<String>,
) -> Result<()> {
    let out_path = PathBuf::from(out_dir.unwrap_or_else(|| ".".to_string()));
    if !out_path.exists() {
        bail!("Output directory '{}' does not exist.", out_path.display());
    }

    let profiles_to_export: Vec<db::CookieProfile> = if all {
        db::list_profiles()?
    } else {
        vec![resolve_profile(selector, site, profile)?]
    };

    if profiles_to_export.is_empty() {
        println!("No profiles to export.");
        return Ok(());
    }

    for profile in &profiles_to_export {
        let decrypted = decrypt_profile(profile)
            .with_context(|| format!("Failed to decrypt profile ID {}", profile.id))?;
        let safe = |s: &str| {
            s.chars()
                .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .collect::<String>()
        };
        let filename = format!("{}_{}.txt", safe(&profile.site), safe(&profile.profile));
        let file_path = out_path.join(&filename);
        write_private_file(&file_path, &decrypted)?;
        println!(
            "✅  Exported profile {} ({}/{}) → {}",
            profile.id,
            profile.site,
            profile.profile,
            file_path.display()
        );
    }

    Ok(())
}

// ─── delete / rename ─────────────────────────────────────────────────────────

pub fn handle_delete(selector: Option<&str>, site: Option<&str>, profile: Option<&str>) -> Result<()> {
    let profile = resolve_profile(selector, site, profile)?;
    eprint!(
        "Delete '{}' / '{}' (ID: {})? [y/N] ",
        profile.site, profile.profile, profile.id
    );
    std::io::stdout().flush()?;
    let mut input = String::new();
    std::io::stdin().read_line(&mut input)?;
    if input.trim().eq_ignore_ascii_case("y") {
        db::delete_profile(profile.id)?;
        println!("✅  Deleted profile ID {}", profile.id);
    } else {
        println!("Cancelled.");
    }
    Ok(())
}

pub fn handle_rename(selector: &str, new_name: &str) -> Result<()> {
    let profile = resolve_profile(Some(selector), None, None)?;
    let found = db::rename_profile(profile.id, new_name)?;
    if found {
        println!("✅  Renamed profile ID {} to '{}'", profile.id, new_name);
    } else {
        bail!("No profile found with ID {}", profile.id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> config::Config {
        config::Config {
            public_key: "age1test".to_string(),
            encrypted_private_key_b64: String::new(),
        }
    }

    #[test]
    fn bundle_recipient_must_match() {
        let bundle = CookieBundle {
            version: BUNDLE_VERSION,
            kind: BUNDLE_KIND.to_string(),
            site: "example.com".to_string(),
            profile: "Default".to_string(),
            created_at: now_unix_secs(),
            recipient: "age1other".to_string(),
            encrypted_cookies: general_purpose::STANDARD.encode(b"not-age"),
            unique_id: None,
        };
        assert!(validate_bundle(&bundle, &test_config()).is_err());
    }

    #[test]
    fn cookie_domains_must_match_site() {
        let cookies = b"# Netscape HTTP Cookie File\nexample.com\tFALSE\t/\tTRUE\t0\tsession\tabc\n";
        assert!(validate_cookie_domains(cookies, "www.example.com").is_ok());
        assert!(validate_cookie_domains(cookies, "other.test").is_err());
    }

    // ─── validate_cookie_domains coverage (#10) ─────────────────────────────
    // Synthetic Netscape lines only. These pin the current matching semantics;
    // they do not tighten or loosen host_matches.

    fn cookie_line(domain: &str) -> String {
        format!("{domain}\tFALSE\t/\tTRUE\t0\tsession\tnot-a-real-cookie\n")
    }

    fn cookie_file(domains: &[&str]) -> Vec<u8> {
        let mut text = String::from("# Netscape HTTP Cookie File\n");
        for domain in domains {
            text.push_str(&cookie_line(domain));
        }
        text.into_bytes()
    }

    fn domain_error(decrypted: &[u8], site: &str) -> String {
        format!(
            "{:#}",
            validate_cookie_domains(decrypted, site).unwrap_err()
        )
    }

    #[test]
    fn cookie_domains_accept_matching_hosts() {
        for (domain, site) in [
            ("example.com", "example.com"),
            (".example.com", "example.com"),
            ("example.com", ".example.com"),
            ("EXAMPLE.COM", "example.com"),
            ("example.com", "Example.Com"),
            ("www.example.com", "example.com"),
            ("example.com", "www.example.com"),
            (".example.com", "a.b.example.com"),
        ] {
            assert!(
                validate_cookie_domains(&cookie_file(&[domain]), site).is_ok(),
                "{domain} should match {site}"
            );
        }
    }

    #[test]
    fn cookie_domains_skip_comments_and_blank_lines() {
        let text = format!(
            "# Netscape HTTP Cookie File\n\n   \n# a comment\n{}\n{}",
            cookie_line("example.com").trim_end(),
            cookie_line(".example.com")
        );
        assert!(validate_cookie_domains(text.as_bytes(), "example.com").is_ok());
    }

    #[test]
    fn cookie_domains_reject_lookalike_hosts() {
        for domain in [
            "evil-example.com",
            "example.com.evil.test",
            "notexample.com",
        ] {
            let err = domain_error(&cookie_file(&[domain]), "example.com");
            assert!(
                err.contains("does not match profile site"),
                "{domain}: {err}"
            );
            assert!(err.contains(domain), "{domain}: {err}");
        }
    }

    #[test]
    fn cookie_domains_reject_one_bad_line_among_good() {
        let cookies = cookie_file(&[
            "example.com",
            "www.example.com",
            "other.test",
            ".example.com",
        ]);
        let err = domain_error(&cookies, "example.com");
        assert!(
            err.contains("'other.test' does not match profile site 'example.com'"),
            "{err}"
        );
    }

    #[test]
    fn cookie_domains_reject_malformed_lines() {
        let short = "example.com\tFALSE\t/\tTRUE\t0\tsession\n";
        for text in [
            short.to_string(),
            format!("{}{short}", cookie_line("example.com")),
        ] {
            let err = domain_error(text.as_bytes(), "example.com");
            assert!(err.contains("malformed Netscape line"), "{err}");
        }
        let spaces = "example.com FALSE / TRUE 0 session not-a-real-cookie\n";
        assert!(domain_error(spaces.as_bytes(), "example.com").contains("malformed Netscape line"));
    }

    #[test]
    fn cookie_domains_reject_files_without_cookies() {
        for text in ["", "\n\n", "# Netscape HTTP Cookie File\n# only comments\n"] {
            let err = domain_error(text.as_bytes(), "example.com");
            assert!(err.contains("contains no cookies"), "{text:?}: {err}");
        }
    }

    #[test]
    fn cookie_domains_reject_non_utf8() {
        let mut bytes = cookie_file(&["example.com"]);
        bytes.extend_from_slice(&[0xff, 0xfe, b'\n']);
        let err = domain_error(&bytes, "example.com");
        assert!(err.contains("not valid UTF-8"), "{err}");
    }

    // Current behaviour flagged for the owner in #10: characterized, not endorsed.
    // Each test pins what the code does today so a change is a visible decision.

    // Characterized, not endorsed: `#HttpOnly_` cookie lines start with `#`, so
    // they are skipped as comments and their domain is never checked.
    #[test]
    fn cookie_domains_current_httponly_lines_are_skipped_as_comments() {
        let text = format!(
            "#HttpOnly_evil.test\tFALSE\t/\tTRUE\t0\tsid\tnot-a-real-cookie\n{}",
            cookie_line("example.com")
        );
        assert!(validate_cookie_domains(text.as_bytes(), "example.com").is_ok());
    }

    // Characterized, not endorsed: the parent-domain rule also accepts a bare
    // public suffix, so a cookie for `com` matches site `example.com`.
    #[test]
    fn cookie_domains_current_bare_suffix_matches_as_parent() {
        assert!(validate_cookie_domains(&cookie_file(&["com"]), "example.com").is_ok());
        assert!(validate_cookie_domains(&cookie_file(&[".com"]), "example.com").is_ok());
    }

    // Characterized, not endorsed: `line.trim()` strips the trailing tab, so a
    // cookie with an empty value has 6 fields and is rejected as malformed.
    #[test]
    fn cookie_domains_current_empty_value_counts_as_malformed() {
        let text = "example.com\tFALSE\t/\tTRUE\t0\tsession\t\n";
        assert!(domain_error(text.as_bytes(), "example.com").contains("malformed Netscape line"));
    }

    // ─── validate_bundle coverage (#1) ───────────────────────────────────────
    // Fixtures are synthetic: example.com, fake cookie text and an age key
    // generated inside the test, never a real cookie, key or bundle.

    const FAKE_COOKIES: &[u8] = b"# Netscape HTTP Cookie File\nexample.com\tFALSE\t/\tTRUE\t0\tsession\tnot-a-real-cookie\n";

    /// A config for a throwaway recipient and a bundle that passes validation for it.
    fn valid_bundle() -> (config::Config, CookieBundle) {
        let identity = x25519::Identity::generate();
        let recipient = identity.to_public();
        let encryptor =
            Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient)).unwrap();
        let mut ciphertext = vec![];
        let mut writer = encryptor.wrap_output(&mut ciphertext).unwrap();
        writer.write_all(FAKE_COOKIES).unwrap();
        writer.finish().unwrap();

        let config = config::Config {
            public_key: recipient.to_string(),
            encrypted_private_key_b64: String::new(),
        };
        let bundle = CookieBundle {
            version: BUNDLE_VERSION,
            kind: BUNDLE_KIND.to_string(),
            site: "example.com".to_string(),
            profile: "Default".to_string(),
            created_at: now_unix_secs(),
            recipient: recipient.to_string(),
            encrypted_cookies: general_purpose::STANDARD.encode(&ciphertext),
            unique_id: Some("aaaaaaaa-1111-4111-8111-111111111111".to_string()),
        };
        (config, bundle)
    }

    /// Asserts that `change` makes an otherwise valid bundle fail with an error containing `expected`.
    fn assert_rejected(change: impl FnOnce(&mut CookieBundle), expected: &str) {
        let (config, mut bundle) = valid_bundle();
        change(&mut bundle);
        let err = validate_bundle(&bundle, &config).expect_err("bundle should be rejected");
        let message = format!("{err:#}");
        assert!(
            message.contains(expected),
            "error {message:?} does not mention {expected:?}"
        );
    }

    #[test]
    fn valid_bundle_is_accepted() {
        let (config, bundle) = valid_bundle();
        validate_bundle(&bundle, &config).unwrap();
    }

    #[test]
    fn bundle_with_wrong_version_is_rejected() {
        assert_rejected(
            |b| b.version = BUNDLE_VERSION + 1,
            "Unsupported bundle version 2",
        );
        assert_rejected(|b| b.version = 0, "Unsupported bundle version 0");
    }

    #[test]
    fn bundle_with_wrong_kind_is_rejected() {
        assert_rejected(
            |b| b.kind = "cookie-master-bundle".to_string(),
            "Unsupported bundle kind",
        );
        assert_rejected(|b| b.kind = String::new(), "Unsupported bundle kind");
    }

    #[test]
    fn bundle_for_another_recipient_is_rejected() {
        let other = x25519::Identity::generate().to_public().to_string();
        assert_rejected(move |b| b.recipient = other, "recipient does not match");
    }

    #[test]
    fn bundle_site_must_be_a_bare_hostname() {
        for site in [
            "",
            "   ",
            "https://example.com",
            "example.com/login",
            "example .com",
            "example.com\n",
            "\texample.com",
            "exa\u{7}mple.com",
        ] {
            let site = site.to_string();
            assert_rejected(move |b| b.site = site, "not a valid hostname");
        }
    }

    #[test]
    fn bundle_site_accepts_plain_hostnames() {
        for site in ["www.example.com", "localhost"] {
            let (config, mut bundle) = valid_bundle();
            bundle.site = site.to_string();
            validate_bundle(&bundle, &config).unwrap_or_else(|e| panic!("{site}: {e:#}"));
        }
    }

    #[test]
    fn bundle_profile_must_be_non_empty_without_control_characters() {
        for profile in ["", "  ", "Work\nProfile", "\u{0}"] {
            let profile = profile.to_string();
            assert_rejected(move |b| b.profile = profile, "profile is empty or invalid");
        }
        let (config, mut bundle) = valid_bundle();
        bundle.profile = "Profile 2".to_string();
        validate_bundle(&bundle, &config).unwrap();
    }

    #[test]
    fn bundle_from_the_future_is_rejected_past_the_allowed_skew() {
        assert_rejected(
            |b| b.created_at = now_unix_secs() + MAX_BUNDLE_FUTURE_SECS + 60,
            "created_at is in the future",
        );
        // A small clock skew inside the window is accepted.
        let (config, mut bundle) = valid_bundle();
        bundle.created_at = now_unix_secs() + MAX_BUNDLE_FUTURE_SECS - 60;
        validate_bundle(&bundle, &config).unwrap();
    }

    #[test]
    fn stale_bundle_is_rejected() {
        assert_rejected(
            |b| b.created_at = now_unix_secs() - MAX_BUNDLE_AGE_SECS - 60,
            "older than 30 days",
        );
        let (config, mut bundle) = valid_bundle();
        bundle.created_at = now_unix_secs() - MAX_BUNDLE_AGE_SECS + 60;
        validate_bundle(&bundle, &config).unwrap();
    }

    #[test]
    fn bundle_payload_must_be_base64() {
        assert_rejected(
            |b| b.encrypted_cookies = "not base64 !!".to_string(),
            "encrypted_cookies is not valid base64",
        );
    }

    #[test]
    fn bundle_payload_must_be_an_age_ciphertext() {
        for payload in [&b"not-age"[..], &b""[..], FAKE_COOKIES] {
            let encoded = general_purpose::STANDARD.encode(payload);
            assert_rejected(
                move |b| b.encrypted_cookies = encoded,
                "encrypted_cookies is not a valid age ciphertext",
            );
        }
    }

    // ── per-install identity in bundles (#13) ───────────────────────────────

    #[test]
    fn bundle_without_unique_id_still_parses_and_validates() {
        let (config, bundle) = valid_bundle();
        let mut json: serde_json::Value = serde_json::json!({
            "version": bundle.version,
            "kind": bundle.kind,
            "site": bundle.site,
            "profile": bundle.profile,
            "created_at": bundle.created_at,
            "recipient": bundle.recipient,
            "encrypted_cookies": bundle.encrypted_cookies,
        });
        let old: CookieBundle = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(old.unique_id, None);
        validate_bundle(&old, &config).unwrap();

        json["unique_id"] = serde_json::json!("aaaaaaaa-1111-4111-8111-111111111111");
        let new: CookieBundle = serde_json::from_value(json).unwrap();
        assert_eq!(
            new.unique_id.as_deref(),
            Some("aaaaaaaa-1111-4111-8111-111111111111")
        );
    }

    /// The `CookieBundle` shape on `main` before #13: an older jar reading a
    /// new bundle must ignore `unique_id` and import it the legacy way.
    #[derive(Deserialize, Debug)]
    #[allow(dead_code)]
    struct Pre13Bundle {
        version: u32,
        kind: String,
        site: String,
        profile: String,
        created_at: i64,
        recipient: String,
        encrypted_cookies: String,
    }

    #[test]
    fn an_older_jar_ignores_unique_id_in_a_new_bundle() {
        let json = r#"{"version":1,"kind":"cookie-master-bot-bundle","site":"example.com",
            "profile":"Default","created_at":0,"recipient":"age1test",
            "encrypted_cookies":"ZmFrZQ==","unique_id":"aaaaaaaa-1111-4111-8111-111111111111"}"#;
        let old: Pre13Bundle = serde_json::from_str(json).unwrap();
        assert_eq!(
            (old.site.as_str(), old.profile.as_str()),
            ("example.com", "Default")
        );
    }

    #[test]
    fn bundle_with_a_malformed_unique_id_is_rejected() {
        for bad in [
            "",
            "not-a-uuid",
            "AAAAAAAA-1111-4111-8111-111111111111",
            "aaaaaaaa-1111-4111-8111-11111111111g",
            "aaaaaaaa-1111-4111-8111-1111111111111",
        ] {
            let bad = bad.to_string();
            assert_rejected(
                move |b| b.unique_id = Some(bad),
                "unique_id is not a lowercase UUID",
            );
        }
    }
}
