use clap::{Parser, Subcommand};
use github_core::{
    run_scan, AppConfig, Database, InstallationAuth, RepositoryRow, ScanOptions,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Parser)]
#[command(name = "rust-gh-hiring")]
#[command(about = "Discover Rust repos with hiring / contribution signals")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run GraphQL discovery and REST enrichment, persist to PostgreSQL
    Scan,
    /// Print ranked repositories from the database
    List {
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    dotenvy::dotenv().ok();
    let cli = Cli::parse();
    let config = AppConfig::from_env()?;

    match cli.command {
        Commands::Scan => {
            let auth = InstallationAuth::from_app_config(&config)?;
            let db = Database::connect(&config.database_url).await?;
            let options = ScanOptions {
                search_query: config.repo_search_query.clone(),
                enrich_limit: config.enrich_limit,
                ..ScanOptions::default()
            };
            let summary = run_scan(&auth, &db, &options).await?;
            tracing::info!(
                discovered = summary.discovered,
                baseline = summary.upserted_baseline,
                enriched = summary.enriched,
                "scan complete"
            );
            println!(
                "discovered {} repos, enriched {}",
                summary.discovered, summary.enriched
            );
        }
        Commands::List { limit } => {
            let db = Database::connect(&config.database_url).await?;
            let rows = db.list_ranked(limit as i64).await?;
            print_table(&rows);
        }
    }

    Ok(())
}

fn print_table(rows: &[RepositoryRow]) {
    if rows.is_empty() {
        println!("No repositories in database. Run `cargo run -p cli -- scan` first.");
        return;
    }
    for r in rows {
        println!(
            "{:6.1}  {:<40}  ★{}  issues:{}  merged(90d):{}",
            r.score,
            r.full_name,
            r.stargazers,
            r.issues_help_wanted,
            r.recent_merged_prs
        );
        if let Some(ex) = &r.readme_excerpt {
            let one_line: String = ex.chars().filter(|c| *c != '\n').take(120).collect();
            println!("        {}", one_line);
        }
        println!();
    }
}
