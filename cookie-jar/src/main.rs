use anyhow::Result;
use clap::Parser;
use cookie_jar::cli::{Cli, Commands};

fn main() -> Result<()> {
    let cli = Cli::parse();

    match &cli.command {
        Commands::Init { identity_file } => cookie_jar::cli::handle_init(identity_file.as_deref())?,
        Commands::List => cookie_jar::cli::handle_list()?,
        Commands::Import { path } => cookie_jar::cli::handle_import(path)?,
        Commands::Use { selector, site, profile } => {
            cookie_jar::cli::handle_use(selector.as_deref(), site.as_deref(), profile.as_deref())?
        }
        Commands::Materialize { selector, site, profile, out } => {
            cookie_jar::cli::handle_materialize(selector.as_deref(), site.as_deref(), profile.as_deref(), out)?
        }
        Commands::Export { selector, site, profile, all, out } => {
            cookie_jar::cli::handle_export(selector.as_deref(), site.as_deref(), profile.as_deref(), *all, out.clone())?
        }
        Commands::Pubkey => cookie_jar::cli::handle_pubkey()?,
        Commands::Delete { selector, site, profile } => {
            cookie_jar::cli::handle_delete(selector.as_deref(), site.as_deref(), profile.as_deref())?
        }
        Commands::Rename { selector, name } => {
            cookie_jar::cli::handle_rename(selector, name)?
        }
    }

    Ok(())
}
