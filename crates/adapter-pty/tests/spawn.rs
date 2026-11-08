use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orchestator_core::ports::{CommandSpec, OutputSink, PtySize, PtySpawner};
use orchestator_pty::PortablePtySpawner;

#[derive(Default)]
struct Collect {
    out: Mutex<Vec<u8>>,
    exit: Mutex<Option<Option<i32>>>,
}

impl Collect {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out.lock().unwrap()).into_owned()
    }
    fn exited(&self) -> Option<Option<i32>> {
        *self.exit.lock().unwrap()
    }
}

impl OutputSink for Collect {
    fn on_output(&self, data: &[u8]) {
        self.out.lock().unwrap().extend_from_slice(data);
    }
    fn on_exit(&self, code: Option<i32>) {
        *self.exit.lock().unwrap() = Some(code);
    }
}

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    cond()
}

fn shell(args: &[&str]) -> CommandSpec {
    let program = if cfg!(windows) {
        std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into())
    } else {
        "/bin/sh".into()
    };
    CommandSpec {
        program,
        args: args.iter().map(|s| s.to_string()).collect(),
        cwd: std::env::temp_dir(),
        env: vec![],
    }
}

const SIZE: PtySize = PtySize { cols: 80, rows: 24 };
const NL: &str = if cfg!(windows) { "\r\n" } else { "\n" };

#[test]
fn one_shot_command_outputs_and_exits_zero() {
    let sink = Arc::new(Collect::default());
    let args: &[&str] = if cfg!(windows) {
        &["/C", "echo hello-pty"]
    } else {
        &["-c", "echo hello-pty"]
    };
    let _handle = PortablePtySpawner
        .spawn(&shell(args), SIZE, sink.clone())
        .unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || sink.exited().is_some()),
        "no exit"
    );
    assert_eq!(sink.exited(), Some(Some(0)));
    assert!(
        wait_until(Duration::from_secs(5), || sink.text().contains("hello-pty")),
        "output: {}",
        sink.text()
    );
}

#[test]
fn interactive_write_resize_and_exit() {
    let sink = Arc::new(Collect::default());
    let handle = PortablePtySpawner
        .spawn(&shell(&[]), SIZE, sink.clone())
        .unwrap();
    handle
        .resize(PtySize {
            cols: 120,
            rows: 40,
        })
        .unwrap();
    let cmd = if cfg!(windows) {
        "set /a 40+2"
    } else {
        "echo $((40+2))"
    };
    handle.write(format!("{cmd}{NL}").as_bytes()).unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || sink.text().contains("42")),
        "output: {}",
        sink.text()
    );
    handle.write(format!("exit{NL}").as_bytes()).unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || sink.exited().is_some()),
        "no exit"
    );
}

#[test]
fn kill_terminates_process() {
    let sink = Arc::new(Collect::default());
    let handle = PortablePtySpawner
        .spawn(&shell(&[]), SIZE, sink.clone())
        .unwrap();
    handle.kill().unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || sink.exited().is_some()),
        "no exit after kill"
    );
}
