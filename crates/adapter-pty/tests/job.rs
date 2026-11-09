#![cfg(windows)]
use std::process::Command;
use std::time::{Duration, Instant};

use orchestator_pty::job::Job;

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    cond()
}

#[test]
fn terminate_kills_the_whole_process_tree() {
    let job = Job::new().unwrap();
    // El primer ping da ~1 s para asignar el Job antes de que nazcan los nietos.
    let mut child = Command::new("cmd")
        .args([
            "/C",
            "ping -n 2 127.0.0.1 >NUL & start /B ping -n 30 127.0.0.1 >NUL & ping -n 30 127.0.0.1 >NUL",
        ])
        .spawn()
        .unwrap();
    job.assign_pid(child.id()).unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || job.active_processes().unwrap()
            >= 3),
        "procesos activos: {}",
        job.active_processes().unwrap()
    );
    job.terminate().unwrap();
    assert!(
        wait_until(Duration::from_secs(10), || job.active_processes().unwrap()
            == 0),
        "quedan {} procesos",
        job.active_processes().unwrap()
    );
    let _ = child.wait();
}
