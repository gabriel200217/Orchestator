use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use orchestator_core::domain::{Commit, PendingSnapshot};
use orchestator_core::ports::{GIT_UNAVAILABLE, VcsProvider};
use orchestator_core::{CoreError, CoreResult};

use crate::parse::{parse_log, pending_snapshot};

/// Hash del árbol vacío de git: base del diff en un repo sin commits.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const LOG_FORMAT: &str = "--format=%x1e%H%x1f%an%x1f%ae%x1f%aI";
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct GitCli {
    program: OsString,
    timeout: Duration,
}

struct Output {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: String,
}

impl Default for GitCli {
    fn default() -> Self {
        Self::new()
    }
}

impl GitCli {
    pub fn new() -> Self {
        Self::with_program("git", Duration::from_secs(10))
    }

    pub fn with_program(program: impl Into<OsString>, timeout: Duration) -> Self {
        Self {
            program: program.into(),
            timeout,
        }
    }

    fn run(&self, dir: &Path, args: &[&str]) -> CoreResult<Output> {
        let mut cmd = Command::new(&self.program);
        cmd.args(args)
            .current_dir(dir)
            .env("LC_ALL", "C")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                CoreError::Vcs(GIT_UNAVAILABLE.into())
            } else {
                CoreError::Vcs(e.to_string())
            }
        })?;
        // Leer en hilos para que un pipe lleno no bloquee al hijo.
        let mut out = child.stdout.take().expect("stdout con pipe");
        let mut err = child.stderr.take().expect("stderr con pipe");
        let out_t = thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.read_to_end(&mut buf);
            buf
        });
        let err_t = thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.read_to_end(&mut buf);
            buf
        });
        let deadline = Instant::now() + self.timeout;
        let status = loop {
            if let Some(status) = child
                .try_wait()
                .map_err(|e| CoreError::Vcs(e.to_string()))?
            {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CoreError::Vcs("tiempo agotado".into()));
            }
            thread::sleep(Duration::from_millis(10));
        };
        Ok(Output {
            status,
            stdout: out_t.join().unwrap_or_default(),
            stderr: String::from_utf8_lossy(&err_t.join().unwrap_or_default()).into_owned(),
        })
    }

    fn run_ok(&self, dir: &Path, args: &[&str]) -> CoreResult<Vec<u8>> {
        let out = self.run(dir, args)?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(CoreError::Vcs(format!(
                "git {}: {}",
                args[0],
                out.stderr.trim()
            )))
        }
    }

    fn has_head(&self, dir: &Path) -> CoreResult<bool> {
        Ok(self
            .run(dir, &["rev-parse", "--verify", "-q", "HEAD"])?
            .status
            .success())
    }
}

impl VcsProvider for GitCli {
    fn is_repo(&self, path: &Path) -> CoreResult<bool> {
        if !path.is_dir() {
            return Ok(false);
        }
        let out = self.run(path, &["rev-parse", "--is-inside-work-tree"])?;
        Ok(out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "true")
    }

    fn commits(
        &self,
        path: &Path,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> CoreResult<Vec<Commit>> {
        if !self.has_head(path)? {
            return Ok(vec![]);
        }
        // `--since` filtra por fecha de commit (>= fecha de autor tras un rebase):
        // prefiltro amplio; el rango exacto se aplica con la fecha de autor.
        let since = format!("--since={}", from.to_rfc3339());
        let raw = self.run_ok(
            path,
            &[
                "log",
                "--branches",
                "--no-merges",
                "-z",
                "--numstat",
                LOG_FORMAT,
                &since,
                "--",
                ".",
            ],
        )?;
        Ok(parse_log(&raw)?
            .into_iter()
            .filter(|c| c.ts >= from && c.ts < to)
            .collect())
    }

    fn pending(&self, path: &Path) -> CoreResult<PendingSnapshot> {
        let base = if self.has_head(path)? {
            "HEAD"
        } else {
            EMPTY_TREE
        };
        let raw = self.run_ok(path, &["diff", base, "--numstat", "-z", "--", "."])?;
        Ok(pending_snapshot(&raw))
    }
}
