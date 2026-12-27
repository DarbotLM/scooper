use clap::{crate_description, crate_name, crate_version, CommandFactory, Parser, Subcommand};
use clap_verbosity_flag::Verbosity;
use scoop_rs::Session;
use tracing_subscriber::{
    filter::LevelFilter, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter,
};

mod alias;
mod autofetch;
mod bucket;
mod bun_native;
mod cache;
mod cat;
mod checkup;
mod checkver;
mod cleanup;
mod completions;
mod config;
mod create;
mod depends;
mod download;
mod export;
mod graph;
mod hold;
mod home;
mod import;
mod info;
mod install;
mod list;
mod prefix;
mod reset;
mod rustup;
mod search;
mod shim;
mod status;
mod unhold;
mod uninstall;
mod update;
mod upgrade;
mod virustotal;
mod which;

use crate::Result;

#[derive(Parser)]
#[command(
    name = crate_name!(),
    version = crate_version!(),
    about = crate_description!(),
    long_about = format!("{}

If you find any bugs or have a feature request, please open an issue on
GitHub: https://github.com/DarbotLM/scooper/issues", crate_description!()),
    subcommand_required = true,
    arg_required_else_help = true,
    max_term_width = 100,
    after_help = format!(
        "Type '{} help <command>' to get help for a specific command.",
        crate_name!()
    )
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,

    /// The verbosity level
    #[command(flatten)]
    verbose: Verbosity,
}

#[derive(Subcommand)]
pub enum Command {
    Alias(alias::Args),
    Autofetch(autofetch::Args),
    Bucket(bucket::Args),
    /// Run Bun, or use --native for Scooper's embedded JavaScript runtime
    #[command(disable_help_flag = true)]
    Bun {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<std::ffi::OsString>,
    },
    Cache(cache::Args),
    Cat(cat::Args),
    Checkup(checkup::Args),
    Checkver(checkver::Args),
    Cleanup(cleanup::Args),
    Completions(completions::Args),
    Config(config::Args),
    Create(create::Args),
    Depends(depends::Args),
    Download(download::Args),
    Export(export::Args),
    Graph(graph::Args),
    Hold(hold::Args),
    Home(home::Args),
    Import(import::Args),
    Info(info::Args),
    #[clap(alias = "i")]
    Install(install::Args),
    List(list::Args),
    Prefix(prefix::Args),
    Reset(reset::Args),
    Rustup(rustup::Args),
    #[clap(alias = "s")]
    Search(search::Args),
    Shim(shim::Args),
    Unhold(unhold::Args),
    #[clap(alias = "rm", alias = "remove")]
    Uninstall(uninstall::Args),
    #[clap(alias = "u")]
    Update(update::Args),
    Upgrade(upgrade::Args),
    Virustotal(virustotal::Args),
    Which(which::Args),
    Status(status::Args),
}

/// CLI entry point
pub fn start() -> Result<()> {
    // Dynamic shell completion (COMPLETE=<shell>): answer the shell hook
    // and exit. Must run before anything touches stdout (including the
    // logger) or parses args — stdout is the candidate protocol here.
    clap_complete::CompleteEnv::with_factory(Cli::command).complete();

    // User aliases (`scooper alias add ll "list -u"`) expand before parsing;
    // builtins always win over aliases.
    let argv = alias::expand_argv(std::env::args_os().collect());
    // Preserve literal "--" and script arguments before clap consumes them.
    if argv.get(1).and_then(|s| s.to_str()) == Some("bun") {
        return run_bun(&argv[2..]);
    }
    let args = Cli::try_parse_from(argv).unwrap_or_else(|e| e.exit());

    let session = Session::default();
    // The `debug` config raises the log floor, mirroring upstream's
    // "additional and detailed output" setting.
    let mut level = args.verbose.tracing_level_filter();
    if session.config().debug() {
        level = level.max(LevelFilter::DEBUG);
    }
    setup_logger(level)?;

    let user_agent = format!(
        "Scoop/1.0 (+https://scoop.sh/) scooper/{}",
        crate_version!()
    );
    let _ = session.set_user_agent(&user_agent);

    match args.command {
        Command::Alias(args) => alias::execute(args, &session),
        Command::Autofetch(args) => autofetch::execute(args, &session),
        Command::Bucket(args) => bucket::execute(args, &session),
        Command::Bun { args } => run_bun(&args),
        Command::Cache(args) => cache::execute(args, &session),
        Command::Cat(args) => cat::execute(args, &session),
        Command::Checkup(args) => checkup::execute(args, &session),
        Command::Checkver(args) => checkver::execute(args, &session),
        Command::Cleanup(args) => cleanup::execute(args, &session),
        Command::Completions(args) => completions::execute(args),
        Command::Config(args) => config::execute(args, &session),
        Command::Create(args) => create::execute(args, &session),
        Command::Depends(args) => depends::execute(args, &session),
        Command::Download(args) => download::execute(args, &session),
        Command::Export(args) => export::execute(args, &session),
        Command::Graph(args) => graph::execute(args),
        Command::Hold(args) => hold::execute(args, &session),
        Command::Home(args) => home::execute(args, &session),
        Command::Import(args) => import::execute(args, &session),
        Command::Info(args) => info::execute(args, &session),
        Command::Install(args) => install::execute(args, &session),
        Command::List(args) => list::execute(args, &session),
        Command::Prefix(args) => prefix::execute(args, &session),
        Command::Reset(args) => reset::execute(args, &session),
        Command::Rustup(args) => rustup::execute(args, &session),
        Command::Search(args) => search::execute(args, &session),
        Command::Shim(args) => shim::execute(args, &session),
        Command::Unhold(args) => unhold::execute(args, &session),
        Command::Uninstall(args) => uninstall::execute(args, &session),
        Command::Update(args) => update::execute(args, &session),
        Command::Upgrade(args) => upgrade::execute(args, &session),
        Command::Virustotal(args) => virustotal::execute(args, &session),
        Command::Which(args) => which::execute(args, &session),
        Command::Status(args) => status::execute(args, &session),
    }
}

fn run_bun(args: &[std::ffi::OsString]) -> Result<()> {
    use anyhow::Context;
    if args.first().is_some_and(|arg| arg == "--native") {
        return bun_native::run(&args[1..]);
    }
    let scooper = std::env::current_exe()?;
    let runtime = scooper.with_file_name("runtime").join("bun.exe");
    let bun = if runtime.is_file() {
        runtime
    } else {
        "bun".into()
    };
    let status = std::process::Command::new(bun)
        .args(args)
        .status()
        .context("Could not start Bun. Install the native Bun runtime and add it to PATH")?;
    std::process::exit(status.code().unwrap_or(1));
}

fn setup_logger(level_filter: LevelFilter) -> Result<()> {
    // filter for low-level/depedency logs
    let low_level_filter = match level_filter {
        LevelFilter::OFF => LevelFilter::OFF,
        LevelFilter::ERROR => LevelFilter::ERROR,
        LevelFilter::WARN => LevelFilter::WARN,
        LevelFilter::INFO => LevelFilter::WARN,
        LevelFilter::DEBUG => LevelFilter::INFO,
        LevelFilter::TRACE => LevelFilter::TRACE,
    };

    let mut layer_env_filter = EnvFilter::builder()
        .with_default_directive(level_filter.into())
        .from_env()?;

    // The custom `SCOOPER_LOG_LEVEL` environment variable was introduced to set the
    // log level for scooper since the first version.
    if let Ok(level) = std::env::var("SCOOPER_LOG_LEVEL") {
        layer_env_filter = layer_env_filter.add_directive(format!("scoop_rs={level}").parse()?);
    }

    layer_env_filter = layer_env_filter
        // add low-level filter for git2
        .add_directive(format!("git2={}", low_level_filter).parse()?);

    let layer_fmt = tracing_subscriber::fmt::layer().without_time();

    tracing_subscriber::registry()
        .with(layer_env_filter)
        .with(layer_fmt)
        .init();

    Ok(())
}
