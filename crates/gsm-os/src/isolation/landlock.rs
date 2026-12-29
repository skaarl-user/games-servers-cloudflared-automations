//! The second layer of the isolation on Linux. The launcher applies it to itself and to the game server.
//!
//! `bubblewrap` hides the files of the user. Landlock refuses the access to them also if they are visible.
//! It also limits the TCP ports, and it refuses connections and signals to programs outside the isolation.

use std::path::Path;

use gsm_core::game::Outgoing;
use landlock::{
    ABI, Access, AccessFs, AccessNet, BitFlags, CompatLevel, Compatible, NetPort, PathBeneath,
    PathFd, PathFdError, Ruleset, RulesetAttr, RulesetCreated, RulesetCreatedAttr, RulesetError,
    RulesetStatus, Scope, make_bitflags,
};

use super::plan::Plan;

/// The oldest version that has all necessary functions. It is in Linux 6.12.
const NECESSARY: ABI = ABI::V6;
/// This version also limits UDP and Unix sockets. The launcher uses these functions if the kernel has them.
const BEST: ABI = ABI::V10;

const HTTPS: u16 = 443;
const DNS: u16 = 53;
/// The kernel selects a free port.
const ANY_FREE_PORT: u16 = 0;

/// The directories of the operating system that `bubblewrap` shows.
const READABLE: [&str; 8] = [
    "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/proc",
];
/// These devices contain no data of the user.
const DEVICES: [&str; 5] = [
    "/dev/full",
    "/dev/null",
    "/dev/random",
    "/dev/urandom",
    "/dev/zero",
];
/// The kernel starts this program to load the libraries of each other program.
const LOADERS: [&str; 2] = ["/lib64/ld-linux-x86-64.so.2", "/lib/ld-linux-aarch64.so.1"];

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("Landlock refused the rules: {0}")]
    Rules(#[from] RulesetError),
    #[error("Landlock cannot open a path: {0}")]
    Path(#[from] PathFdError),
    #[error("this kernel does not apply all Landlock rules")]
    NotComplete,
}

/// Applies the rules to this thread and to all programs that it starts later.
///
/// Call this function before the program starts a second thread. It is not possible to remove the rules.
pub(crate) fn apply(plan: &Plan) -> Result<(), Error> {
    let read = make_bitflags!(AccessFs::{ReadFile | ReadDir});
    // No links, devices, pipes, and sockets. The daemon reads this directory later.
    let write = make_bitflags!(AccessFs::{
        WriteFile | Truncate | MakeReg | MakeDir | RemoveFile | RemoveDir | Refer
    });
    let run = AccessFs::Execute;

    let mut rules = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(NECESSARY))?
        .handle_access(AccessNet::from_all(NECESSARY))?
        .scope(Scope::from_all(NECESSARY))?
        .set_compatibility(CompatLevel::BestEffort)
        .handle_access(AccessFs::from_all(BEST))?
        .handle_access(AccessNet::from_all(BEST))?
        .create()?;

    for path in READABLE
        .map(Path::new)
        .into_iter()
        .filter(|path| path.exists())
    {
        allow(&mut rules, path, read)?;
    }
    for path in &plan.readable {
        allow(&mut rules, path, read)?;
    }
    for path in DEVICES {
        allow(&mut rules, path, AccessFs::ReadFile | AccessFs::WriteFile)?;
    }
    for path in [plan.directory.as_path(), Path::new("/tmp")] {
        allow(&mut rules, path, read | write)?;
    }
    // The game server cannot start a different program directly, for example a shell.
    for path in LOADERS
        .map(Path::new)
        .into_iter()
        .filter(|path| path.exists())
    {
        allow(&mut rules, path, AccessFs::ReadFile | run)?;
    }
    allow(&mut rules, &plan.program, AccessFs::ReadFile | run)?;
    allow(&mut rules, &plan.relay, AccessFs::ResolveUnix)?;

    // The launcher connects to the port of the game server.
    let mut ports = vec![(plan.port, AccessNet::BindTcp | AccessNet::ConnectTcp)];
    if plan.outgoing == Outgoing::Https {
        ports.push((HTTPS, AccessNet::ConnectTcp.into()));
        ports.push((DNS, AccessNet::ConnectSendUdp.into()));
        ports.push((ANY_FREE_PORT, AccessNet::BindUdp.into()));
    }
    for (port, access) in ports {
        rules = rules.add_rule(NetPort::new(port, access))?;
    }

    let status = rules.restrict_self()?;
    let complete = status.ruleset != RulesetStatus::NotEnforced && status.no_new_privs;
    complete.then_some(()).ok_or(Error::NotComplete)
}

fn allow(
    rules: &mut RulesetCreated,
    path: impl AsRef<Path>,
    access: impl Into<BitFlags<AccessFs>>,
) -> Result<(), Error> {
    rules.add_rule(PathBeneath::new(PathFd::new(path)?, access))?;
    Ok(())
}
