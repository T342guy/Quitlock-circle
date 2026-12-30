//! `quitlock-circle`: run the server, make an admin's link, or back its data
//! up.

use std::io::ErrorKind;
use std::process::ExitCode;
use std::sync::Arc;

use quitlock_circle::group::Group;
use quitlock_circle::problem::{Problem, Result};
use quitlock_circle::settings::{Settings, VERSION, data_in, from_process};
use quitlock_circle::store::{Database, access::ADMIN_LINK};
use quitlock_circle::{backup, health, logs, web};
use quitlock_core::circle::Role;
use tokio::net::TcpListener;
use tracing::{info, warn};

const USAGE: &str = "QuitLock Circle: a group's own server for QuitLock.

  quitlock-circle                      run the server
  quitlock-circle admin-link           print a link that makes a new admin
  quitlock-circle admin-link <name>    print a link that sets a new password for a leader
  quitlock-circle backup [file]        write a copy of all data to a new file
  quitlock-circle restore < file       put a backup in the place of the data; stop the server first
  quitlock-circle health               ask the running server whether it is well
  quitlock-circle version

Settings come from environment variables that start with CIRCLE_: see
https://github.com/T342guy/Quitlock-circle/blob/main/docs/hosting.md.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let why = match run(&args) {
        Ok(()) => return ExitCode::SUCCESS,
        Err(Problem::Plain(why) | Problem::Failed(why)) => why,
        Err(Problem::NotFound) => "There is no such thing here.".into(),
    };
    eprintln!("{why}");
    ExitCode::from(2)
}

fn run(args: &[&str]) -> Result<()> {
    let env = &from_process;
    match args {
        [] | ["serve"] => return serve(Settings::from(env)?),
        ["admin-link"] => println!("{}", admin_link(Settings::from(env)?, None)?),
        ["admin-link", name] => println!("{}", admin_link(Settings::from(env)?, Some(name))?),
        ["backup"] => backed_up(None)?,
        ["backup", file] => backed_up(Some(file))?,
        ["restore"] => {
            let kept = backup::restore(&data_in(env), &mut std::io::stdin().lock())?;
            print!("Restored. Start the server, and everyone signs in again.");
            match kept {
                Some(kept) => println!(" What was there is in {}.", kept.display()),
                None => println!(),
            }
        }
        ["health"] => {
            if !health::is_well(env)? {
                return Err(Problem::plain(
                    "The server does not answer, or it cannot read its data.",
                ));
            }
            println!("ok");
        }
        ["version" | "--version" | "-V"] => println!("{VERSION}"),
        ["help" | "--help" | "-h"] => println!("{USAGE}"),
        _ => {
            return Err(Problem::Plain(format!(
                "There is no command “{}”.\n\n{USAGE}",
                args.join(" ")
            )));
        }
    }
    Ok(())
}

fn backed_up(to: Option<&str>) -> Result<()> {
    let file = backup::backup(&data_in(&from_process), to.map(Into::into))?;
    println!("Backed up to {}", file.display());
    Ok(())
}

/// Works beside a running server: both use the same file.
fn admin_link(settings: Settings, name: Option<&str>) -> Result<String> {
    let db = Database::open(&settings.data)?;
    let group = Group::new(settings, db);
    let leader = match name {
        None => None,
        Some(name) => {
            let found = group.accounts.named(name)?.filter(|it| it.role.leads());
            let missing = || Problem::Plain(format!("No leader goes by the name {name}."));
            Some(found.ok_or_else(missing)?)
        }
    };
    let role = leader.as_ref().map_or(Role::Admin, |leader| leader.role);
    let whose = leader.as_ref().map(|leader| leader.id.as_str());
    let token = group.access.invite(role, whose, ADMIN_LINK)?;
    let address = &group.settings.address.url;
    Ok(format!(
        "Open this within an hour. It works once:\n{address}/invite/{token}"
    ))
}

fn serve(settings: Settings) -> Result<()> {
    logs::install(&settings, &from_process)?;
    let runtime = tokio::runtime::Runtime::new()
        .map_err(|why| Problem::Plain(format!("The server cannot start: {why}.")))?;
    let served = runtime.block_on(listen(settings));
    // What still runs after its last words is cut off.
    runtime.shutdown_background();
    logs::finish();
    served
}

async fn listen(settings: Settings) -> Result<()> {
    let db = Database::open(&settings.data)?;
    let group = Arc::new(Group::new(settings, db));
    let settings = &group.settings;
    let place = (settings.bind.as_str(), settings.port);
    let listener = TcpListener::bind(place).await.map_err(|why| {
        let why = match why.kind() {
            ErrorKind::AddrInUse => "another program uses that port".into(),
            _ => why.to_string(),
        };
        Problem::Plain(format!(
            "The server cannot listen on {} port {}: {why}.",
            settings.bind, settings.port
        ))
    })?;
    info!(
        version = VERSION,
        port = settings.port,
        secure = settings.is_secure(),
        behind_proxy = settings.behind_proxy,
        "ready"
    );
    if !settings.is_secure() {
        warn!("running without https: only for trying it out on this computer");
    }
    if !group.accounts.has_admin()? {
        warn!("there is no admin yet: run `quitlock-circle admin-link`");
    }
    web::serve(listener, web::router(group.clone()), told_to_stop()).await;
    info!("stopped");
    Ok(())
}

/// Done on Ctrl+C, and when systemd, Docker or Podman stops the server.
async fn told_to_stop() {
    let interrupted = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminated = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminated = std::future::pending::<()>();
    tokio::select! {
        () = interrupted => {}
        () = terminated => {}
    }
}
