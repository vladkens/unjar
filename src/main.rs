// Copyright (c) vladkens | MIT License | https://github.com/vladkens/unjar
//! The command line: lists profiles, shows one, and exports its cookies.

use std::fs::OpenOptions;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

use clap::builder::styling::{AnsiColor, Style, Styles};
use clap::{ArgAction, Args, CommandFactory, Parser, Subcommand, ValueEnum};
use comfy_table::presets::NOTHING;
use comfy_table::{Attribute, Cell, Color, ContentArrangement, Table};
use unjar::{Browser, CookieJar, Profile, Result, find_profile, profiles};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
  /// Netscape cookies.txt (curl, wget, yt-dlp)
  Netscape,
  /// JSON array
  Json,
  /// Cookie header value (k=v; k2=v2) of one domain, expired cookies included
  Header,
}

#[derive(Debug, Parser)]
#[command(name = "unjar", version, styles = STYLES, override_help = help())]
#[command(args_conflicts_with_subcommands = true, disable_help_flag = true)]
struct Cli {
  #[command(subcommand)]
  command: Option<Command>,

  #[command(flatten)]
  export: Export,

  #[arg(short, long, global = true, hide = true, action = ArgAction::Help)]
  help: Option<bool>,
}

#[derive(Debug, Subcommand)]
enum Command {
  /// List the browser profiles on this machine
  #[command(alias = "ls")]
  List,
  /// Show the profile unjar reads, with its browser's version
  Info(Info),
}

#[derive(Debug, Args)]
struct Select {
  /// Browser to read, else your default one (on Linux Chrome)
  #[arg(short, long, value_name = "name")]
  browser: Option<Browser>,

  /// Profile by its ID, name or path (a copy's path needs -b)
  #[arg(short, long, value_name = "name")]
  profile: Option<String>,
}

#[derive(Debug, Args)]
struct Info {
  #[command(flatten)]
  select: Select,

  /// Print as JSON
  #[arg(long)]
  json: bool,
}

#[derive(Debug, Args)]
struct Export {
  /// Domains to export (e.g. x.com t.co), or `all` to dump every cookie
  #[arg(value_name = "DOMAIN")]
  domains: Vec<String>,

  #[command(flatten)]
  select: Select,

  /// Output format
  #[arg(short, long, value_enum, default_value = "netscape")]
  format: Format,

  /// Write to a file instead of stdout
  #[arg(short, long)]
  output: Option<PathBuf>,
}

/// As in the help below: bold headings, cyan for what is typed.
const STYLES: Styles = Styles::styled()
  .header(Style::new().bold())
  .usage(Style::new().bold())
  .literal(AnsiColor::Cyan.on_default())
  .placeholder(AnsiColor::Cyan.on_default());

/// `unjar help`, within 80 columns; clap takes the colors out where the output is no terminal.
fn help() -> String {
  let bold = |x: &str| format!("\x1b[1m{x}\x1b[0m");
  let row =
    |(name, what): &(&str, &str), width| format!("  \x1b[36m{name:<width$}\x1b[0m  {what}\n");

  let commands = [
    ("list", "List the browser profiles on this machine"),
    ("info", "Show the profile unjar reads, with its browser's version"),
  ];
  let options = [
    ("-b, --browser <name>", "Browser to read, else your default one (on Linux Chrome)"),
    ("-p, --profile <name>", "Profile by its ID, name or path (a copy's path needs -b)"),
    ("-f, --format <kind>", "netscape (cookies.txt, the default), json or header"),
    ("-o, --output <file>", "Write to a file instead of the terminal"),
  ];

  format!(
    "{} {}: your browser's cookies for curl, yt-dlp and scripts\n\n{} unjar <domain>... [options], \
     or unjar all for every cookie\n\n{}\n{}\n{}\n{}\nDocs: {}",
    bold("unjar"),
    env!("CARGO_PKG_VERSION"),
    bold("Usage:"),
    bold("Commands:"),
    commands.iter().map(|x| row(x, 4)).collect::<String>(),
    bold("Options:"),
    options.iter().map(|x| row(x, 20)).collect::<String>(),
    env!("CARGO_PKG_REPOSITORY"),
  )
}

fn main() -> Result<()> {
  if std::env::args_os().len() == 1 {
    Cli::command().print_help()?;
    return Ok(());
  }

  let cli = Cli::parse();

  match cli.command {
    Some(Command::List) => {
      print_profiles();
      Ok(())
    }
    Some(Command::Info(args)) => info(&args),
    None => export(cli.export),
  }
}

fn print_profiles() {
  let mut table = Table::new();
  table.load_style(NOTHING);
  table.set_content_arrangement(ContentArrangement::Dynamic);
  table.set_header(
    ["Browser", "Profile", "Default", "Version", "Path"]
      .map(|heading| Cell::new(heading).add_attribute(Attribute::Bold)),
  );

  for profile in profiles() {
    table.add_row([
      Cell::new(profile.browser()).fg(Color::Cyan),
      Cell::new(profile.id()).fg(Color::Magenta),
      Cell::new(if profile.is_default() { "yes" } else { "" }).fg(Color::Green),
      Cell::new(profile.version().unwrap_or_default()),
      Cell::new(profile.path().display()),
    ]);
  }

  println!("{table}");
}

fn info(args: &Info) -> Result<()> {
  let profile = args.select.profile()?;
  let version = profile.version();

  if args.json {
    let out = serde_json::json!({
      "browser": profile.browser().to_string(),
      "profile": profile.id(),
      "name": profile.name(),
      "default": profile.is_default(),
      "version": version,
      "path": profile.path().display().to_string(),
      "cookies": profile.cookie_db().display().to_string(),
    });
    println!("{out:#}");
    return Ok(());
  }

  println!("browser  {}", profile.browser());
  println!("profile  {}", profile.id());
  println!("name     {}", profile.name());
  println!("version  {}", version.as_deref().unwrap_or("unknown"));
  println!("path     {}", profile.path().display());
  println!("cookies  {}", profile.cookie_db().display());
  Ok(())
}

fn export(args: Export) -> Result<()> {
  if args.domains.is_empty() {
    return Err("missing domain; pass one or more domains, or `all`".into());
  }

  if let Some(command) =
    args.domains.iter().find(|domain| ["list", "ls", "info"].contains(&domain.as_str()))
  {
    return Err(
      format!("`{command}` is a command and cannot be combined with export arguments").into(),
    );
  }

  let all = matches!(args.domains.as_slice(), [domain] if domain == "all");
  if !all && args.domains.iter().any(|domain| domain == "all") {
    return Err("`all` cannot be combined with domains".into());
  }

  if args.format == Format::Header && (all || args.domains.len() != 1) {
    return Err("header format requires exactly one domain".into());
  }

  let jar = args.select.profile()?.cookies()?;

  let jar = if all {
    jar
  } else {
    let domains: Vec<_> = args.domains.iter().map(String::as_str).collect();
    jar.domains(&domains)
  };

  let out = format_jar(&jar, args.format);

  match args.output {
    Some(path) => {
      let mut options = OpenOptions::new();
      options.write(true).create(true).truncate(true);
      #[cfg(unix)]
      options.mode(0o600);

      let mut file = options.open(&path)?;
      #[cfg(unix)]
      file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
      file.write_all(out.as_bytes())?;
      eprintln!("wrote {} cookie(s) to {}", jar.len(), path.display());
    }
    None => println!("{out}"),
  }

  Ok(())
}

impl Select {
  /// The profile `--browser` and `--profile` pick, the default browser's default one without them.
  fn profile(&self) -> Result<Profile> {
    match (self.browser, &self.profile) {
      (Some(browser), Some(selector)) => browser.find_profile(selector),
      (None, Some(selector)) => find_profile(selector),
      (browser, None) => {
        browser.or_else(Browser::system_default).unwrap_or(Browser::Chrome).default_profile()
      }
    }
  }
}

fn format_jar(jar: &CookieJar, format: Format) -> String {
  match format {
    Format::Netscape => jar.to_netscape(),
    Format::Json => jar.to_json(),
    Format::Header => jar.to_header(),
  }
}

#[cfg(test)]
mod tests {
  use clap::Parser;

  use super::*;

  #[test]
  fn list_is_a_subcommand() {
    for name in ["list", "ls"] {
      let cli = Cli::try_parse_from(["unjar", name]).unwrap();
      assert!(matches!(cli.command, Some(Command::List)), "{name}");
    }
  }

  #[test]
  fn help_fits_80_columns() {
    for args in
      [&["-h"][..], &["--help"], &["help"], &["list", "-h"], &["info", "-h"], &["help", "info"]]
    {
      let error = Cli::try_parse_from(["unjar"].iter().chain(args)).unwrap_err();
      assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp, "{args:?}");

      for line in error.render().to_string().lines() {
        assert!(line.chars().count() <= 80, "{args:?}: wider than 80 columns: {line}");
      }
    }
  }

  #[test]
  fn help_names_every_option() {
    let help = help();
    for arg in Cli::command().get_arguments().filter(|x| !x.is_positional() && !x.is_hide_set()) {
      let long = format!("--{} ", arg.get_long().unwrap());
      assert!(help.contains(&long), "{long}");
    }
  }

  #[test]
  fn info_is_a_subcommand_with_selection() {
    let cli =
      Cli::try_parse_from(["unjar", "info", "-b", "firefox", "-p", "Work", "--json"]).unwrap();
    let Some(Command::Info(args)) = cli.command else { panic!("expected info") };
    assert_eq!(args.select.browser, Some(Browser::Firefox));
    assert_eq!(args.select.profile.as_deref(), Some("Work"));
    assert!(args.json);
  }

  #[test]
  fn export_arguments_conflict_with_commands() {
    for (args, command) in [
      (vec!["unjar", "x.com", "list"], "list"),
      (vec!["unjar", "-f", "json", "list"], "list"),
      (vec!["unjar", "-b", "chrome", "list"], "list"),
      (vec!["unjar", "-b", "chrome", "info"], "info"),
    ] {
      let cli = Cli::try_parse_from(args).unwrap();
      let error = export(cli.export).unwrap_err().to_string();
      assert!(error.contains(&format!("`{command}` is a command")), "{error}");
    }
    assert!(Cli::try_parse_from(["unjar", "list", "x.com"]).is_err());
    assert!(Cli::try_parse_from(["unjar", "info", "x.com"]).is_err());
  }

  #[test]
  fn browser_and_profile_flags_are_independent() {
    let cli = Cli::try_parse_from([
      "unjar",
      "example.com",
      "--browser",
      "chrome",
      "--profile",
      "Profile 1",
    ])
    .unwrap();
    assert_eq!(cli.export.domains, ["example.com"]);
    assert_eq!(cli.export.select.browser, Some(Browser::Chrome));
    assert_eq!(cli.export.select.profile.as_deref(), Some("Profile 1"));
  }

  #[test]
  fn browser_is_optional() {
    let cli = Cli::try_parse_from(["unjar", "example.com", "-p", "Work"]).unwrap();
    assert_eq!(cli.export.select.browser, None);
    assert_eq!(cli.export.select.profile.as_deref(), Some("Work"));
  }

  #[test]
  fn multiple_domains_are_positional_arguments() {
    let cli = Cli::try_parse_from(["unjar", "x.com", "t.co", "-p", "Work"]).unwrap();
    assert_eq!(cli.export.domains, ["x.com", "t.co"]);
  }

  #[test]
  fn options_can_surround_domains() {
    for args in [
      ["unjar", "-f", "json", "x.com", "t.co"],
      ["unjar", "x.com", "-f", "json", "t.co"],
      ["unjar", "x.com", "t.co", "-f", "json"],
    ] {
      let cli = Cli::try_parse_from(args).unwrap();
      assert_eq!(cli.export.domains, ["x.com", "t.co"]);
      assert_eq!(cli.export.format, Format::Json);
    }
  }

  #[test]
  fn all_is_an_explicit_exclusive_target() {
    let cli = Cli::try_parse_from(["unjar", "all", "-b", "firefox"]).unwrap();
    assert_eq!(cli.export.domains, ["all"]);

    let cli = Cli::try_parse_from(["unjar", "x.com", "all"]).unwrap();
    assert!(export(cli.export).unwrap_err().to_string().contains("cannot be combined"));
  }

  #[test]
  fn a_target_is_required_for_export() {
    let cli = Cli::try_parse_from(["unjar", "-b", "chrome"]).unwrap();
    assert!(export(cli.export).unwrap_err().to_string().contains("missing domain"));
  }

  #[test]
  fn header_format_requires_one_domain() {
    for args in
      [vec!["unjar", "-f", "header", "all"], vec!["unjar", "-f", "header", "x.com", "t.co"]]
    {
      let cli = Cli::try_parse_from(args).unwrap();
      assert!(export(cli.export).unwrap_err().to_string().contains("exactly one domain"));
    }
  }
}
