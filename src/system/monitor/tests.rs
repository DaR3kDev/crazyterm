use std::process::{Child, Command as OsCommand, Stdio};

use super::*;

#[cfg(windows)]
use crate::system::model::ProcessInfo;

/// Un proceso inofensivo que dura lo suficiente para la prueba.
fn sleeper() -> Child {
    let mut command = if cfg!(windows) {
        let mut command = OsCommand::new("ping");
        command.args(["-n", "30", "127.0.0.1"]);
        command
    } else {
        let mut command = OsCommand::new("sleep");
        command.arg("30");
        command
    };
    command.stdout(Stdio::null()).spawn().unwrap()
}

#[test]
fn sample_includes_this_process() {
    let mut sampler = Sampler::new().unwrap();
    let snapshot = sampler.sample();
    let me = snapshot
        .processes
        .iter()
        .find(|process| process.pid == std::process::id())
        .unwrap();
    assert!(me.memory > 0);
    assert!(me.name.starts_with("crazyterm"));
    assert_eq!(me.io_rate(), 0.0);
    assert!(snapshot.memory_total >= snapshot.memory_used);
    assert!(!snapshot.cores.is_empty());
}

#[test]
fn kill_checks_identity_and_reports_outcome() {
    let mut child = sleeper();
    let pid = child.id();
    let mut sampler = Sampler::new().unwrap();
    let start_time = sampler
        .sample()
        .processes
        .iter()
        .find(|process| process.pid == pid)
        .unwrap()
        .start_time;

    // Otro proceso con el mismo PID no debe tocarse.
    let target = |start_time| Target { pid, start_time };
    assert_eq!(sampler.kill(target(start_time + 1)), KillOutcome::Gone);
    assert!(child.try_wait().unwrap().is_none());

    assert_eq!(sampler.kill(target(start_time)), KillOutcome::Killed);
    child.wait().unwrap();
}

#[cfg(windows)]
#[test]
fn kills_a_whole_group() {
    let mut parent = OsCommand::new("cmd")
        .args(["/c", "ping -n 30 127.0.0.1"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut sampler = Sampler::new().unwrap();
    let pid = parent.id();
    // `cmd` tarda un instante en abrir `ping`.
    let group: Vec<Target> = (0..50)
        .find_map(|_| {
            thread::sleep(Duration::from_millis(100));
            let processes = sampler.sample().processes;
            let target = |process: &ProcessInfo| Target {
                pid: process.pid,
                start_time: process.start_time,
            };
            let root = processes.iter().find(|process| process.pid == pid)?;
            let child = processes
                .iter()
                .find(|process| process.parent == Some(pid) && process.name == "PING.EXE")?;
            Some(vec![target(root), target(child)])
        })
        .unwrap();

    for target in &group {
        assert_ne!(sampler.kill(*target), KillOutcome::Failed);
    }
    parent.wait().unwrap();
    thread::sleep(Duration::from_millis(200));
    let alive = sampler.sample().processes;
    assert!(
        !group
            .iter()
            .any(|target| alive.iter().any(|process| process.pid == target.pid))
    );
}
