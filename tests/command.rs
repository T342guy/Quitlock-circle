//! The program itself, as it is run on a server.

mod rig;

use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use quitlock_circle::settings::VERSION;
use rig::{PASSWORD, names_in, web::Browser};
use tempfile::TempDir;

struct Program<'d> {
    data: &'d Path,
    port: u16,
}

impl Program<'_> {
    fn base(&self) -> String {
        format!("http://localhost:{}", self.port)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_quitlock-circle"));
        command
            .args(args)
            .env("CIRCLE_ADDRESS", self.base())
            .env("CIRCLE_PORT", self.port.to_string())
            .env("CIRCLE_DATA", self.data)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// Starts the server and waits until it is well.
    fn serve(&self) -> Running {
        let running = Running(Some(self.command(&[]).spawn().unwrap()));
        let start = Instant::now();
        while !self.run(&["health"]).status.success() {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "it did not start"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        running
    }
}

struct Running(Option<Child>);

impl Running {
    /// Asks it to stop, as Docker and systemd do, and gives what it printed.
    #[cfg(unix)]
    fn stop(mut self) -> Output {
        let child = self.0.take().unwrap();
        let pid = rustix::process::Pid::from_child(&child);
        rustix::process::kill_process(pid, rustix::process::Signal::TERM).unwrap();
        child.wait_with_output().unwrap()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn said(output: &Output) -> String {
    let both = [&output.stdout[..], &output.stderr[..]].concat();
    String::from_utf8(both).unwrap()
}

#[test]
#[cfg(unix)]
fn a_server_starts_makes_an_admin_and_comes_back_from_a_backup() {
    let folder = TempDir::new().unwrap();
    let program = Program {
        data: folder.path(),
        port: free_port(),
    };
    assert!(
        !program.run(&["health"]).status.success(),
        "nothing runs yet"
    );
    let server = program.serve();

    // Beside the running server.
    let link = said(&program.run(&["admin-link"]));
    let path = link
        .trim()
        .rsplit(&program.base())
        .next()
        .unwrap()
        .to_string();
    let mut browser = Browser::at(&program.base());
    let fields = [("nickname", "Dana"), ("new", PASSWORD), ("again", PASSWORD)];
    assert_eq!(browser.post(&path, &fields).path, "/account/key");
    let backup = folder.path().join("copy.db");
    let made = program.run(&["backup", backup.to_str().unwrap()]);
    assert!(said(&made).contains("Backed up to"), "{}", said(&made));

    let restore = || {
        let mut child = program
            .command(&["restore"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let bytes = std::fs::read(&backup).unwrap();
        child.stdin.take().unwrap().write_all(&bytes).unwrap();
        child.wait_with_output().unwrap()
    };
    let refused = restore();
    assert_eq!(refused.status.code(), Some(2));
    assert!(
        said(&refused).contains("still running"),
        "{}",
        said(&refused)
    );

    let stopped = server.stop();
    assert!(stopped.status.success());
    let log = said(&stopped);
    assert!(log.contains("ready") && log.contains("stopped"), "{log}");
    assert!(!log.contains(path.trim_start_matches("/invite/")), "{log}");

    let restored = restore();
    assert!(said(&restored).contains("Restored."), "{}", said(&restored));
    assert_eq!(names_in(folder.path()), ["Dana"]);
    let link = said(&program.run(&["admin-link", "dana"]));
    assert!(link.contains("/invite/"), "{link}");
}

#[test]
fn what_cannot_be_done_is_said_in_plain_words() {
    let folder = TempDir::new().unwrap();
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let program = Program {
        data: folder.path(),
        port: taken.local_addr().unwrap().port(),
    };
    let refused = |args: &[&str], why: &str| {
        let output = program.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(said(&output).contains(why), "{args:?}: {}", said(&output));
    };
    refused(&[], "another program uses that port");
    refused(
        &["admin-link", "Nobody"],
        "No leader goes by the name Nobody",
    );
    refused(&["dance"], "There is no command “dance”");
    let mut command = program.command(&[]);
    let output = command.env("CIRCLE_ADDRESS", "http://example.com").output();
    assert!(said(&output.unwrap()).contains("CIRCLE_ADDRESS is not an address"));
    assert_eq!(said(&program.run(&["--version"])).trim(), VERSION);
}
