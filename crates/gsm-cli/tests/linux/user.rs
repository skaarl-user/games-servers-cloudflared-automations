//! A user with an own home directory, an own daemon, and an artificial Steam library.

use std::{
    env, fs,
    io::Read,
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

use tempfile::TempDir;

/// The program of the Terraria server on Linux.
pub const PROGRAM: &str = "TerrariaServer.bin.x86_64";
const GSM: &str = env!("CARGO_BIN_EXE_gsm");

pub struct User {
    home: TempDir,
    pub port: u16,
}

impl User {
    /// Makes a user with a server that has the name `pals`.
    pub fn with_server() -> Self {
        let user = Self::new();
        user.install_game([1, 4, 6, 2]);
        user.gsm("create pals terraria");
        user.gsm(&format!("config set servers.pals.port {}", user.port));
        assert!(user.gsm("install pals").contains("has the version 1.4.6.2"));
        user
    }

    pub fn new() -> Self {
        for program in ["gsmd", "gsm-launcher"] {
            assert!(
                Path::new(GSM).with_file_name(program).exists(),
                "the test needs `{program}`. Use `cargo build --workspace` first"
            );
        }
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("run")).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        Self { home, port }
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.home.path().join(relative)
    }

    /// The directory of the server `pals`.
    pub fn server(&self, relative: &str) -> PathBuf {
        self.path(".local/share/gsm/servers/pals").join(relative)
    }

    /// Does the work of Steam: installs or updates the game.
    pub fn install_game(&self, version: [u16; 4]) {
        let library = self.path(".local/share/Steam");
        let steamapps = library.join("steamapps");
        let game = steamapps.join("common/Terraria");
        fs::create_dir_all(&game).unwrap();
        fs::copy(env::current_exe().unwrap(), game.join(PROGRAM)).unwrap();
        fs::write(game.join("TerrariaServer.exe"), windows_program(version)).unwrap();
        let folders = format!(
            "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} }}",
            library.display()
        );
        fs::write(steamapps.join("libraryfolders.vdf"), folders).unwrap();
        let build: u16 = version.iter().sum();
        let state = format!(
            "\"AppState\" {{ \"appid\" \"105600\" \"StateFlags\" \"4\" \"installdir\" \"Terraria\" \"buildid\" \"{build}\" }}"
        );
        fs::write(steamapps.join("appmanifest_105600.acf"), state).unwrap();
    }

    /// Does a command that must operate correctly. The result is the output.
    pub fn gsm(&self, arguments: &str) -> String {
        let (is_correct, text) = self.run(arguments);
        assert!(is_correct, "gsm {arguments}\n{text}{}", self.daemon_log());
        text
    }

    /// Does a command that must fail. The result is the output with the error.
    pub fn refused(&self, arguments: &str) -> String {
        let (is_correct, text) = self.run(arguments);
        assert!(!is_correct, "gsm {arguments}\n{text}");
        text
    }

    fn run(&self, arguments: &str) -> (bool, String) {
        let output = Command::new(GSM)
            .args(arguments.split(' '))
            .env_clear()
            .env("HOME", self.home.path())
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        (output.status.success(), String::from_utf8(text).unwrap())
    }

    /// Tells if a command operates correctly.
    pub fn is_correct(&self, arguments: &str) -> bool {
        self.run(arguments).0
    }

    /// Waits until the condition is true.
    pub fn repeat_until(&self, condition: impl Fn() -> bool) {
        let begin = Instant::now();
        while !condition() {
            assert!(
                begin.elapsed() < Duration::from_secs(30),
                "{}",
                self.daemon_log()
            );
            sleep(Duration::from_millis(100));
        }
    }

    /// Connects as a player. The artificial server answers with the maximum number of players.
    pub fn play(&self) -> String {
        let mut connection = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let limit = Some(Duration::from_secs(10));
        connection.set_read_timeout(limit).unwrap();
        let mut answer = [0; 16];
        let bytes = connection.read(&mut answer).unwrap();
        str::from_utf8(&answer[..bytes]).unwrap().to_owned()
    }

    /// The process of the daemon. A client starts it, so the test does not know its number.
    pub fn daemon(&self) -> Option<u32> {
        let home = format!("HOME={}\0", self.home.path().display());
        let is_daemon = |process: &Path| {
            let is_gsmd = fs::read_link(process.join("exe")).is_ok_and(|exe| exe.ends_with("gsmd"));
            let environment = fs::read(process.join("environ")).unwrap_or_default();
            is_gsmd && String::from_utf8_lossy(&environment).contains(&home)
        };
        fs::read_dir("/proc")
            .unwrap()
            .map(|process| process.unwrap().path())
            .find(|process| is_daemon(process))
            .and_then(|process| process.file_name()?.to_str()?.parse().ok())
    }

    pub fn send_signal(&self, signal: &str) {
        let daemon = self.daemon().unwrap().to_string();
        let status = Command::new("kill").args([signal, &daemon]).status();
        assert!(status.unwrap().success());
    }

    fn daemon_log(&self) -> String {
        fs::read_to_string(self.path(".local/state/gsm/daemon.log")).unwrap_or_default()
    }
}

impl Drop for User {
    /// Stops the daemon and its servers also after a failure.
    fn drop(&mut self) {
        let _ = self.run("daemon stop");
    }
}

/// The smallest data of a Windows program that has a version. The software reads the version of Terraria from it.
fn windows_program([a, b, c, d]: [u16; 4]) -> Vec<u8> {
    const START: u32 = 0x40 + 24 + 40;
    let mut program = vec![0; 0x3c];
    program.extend(0x40_u32.to_le_bytes());
    // One section, and no optional header.
    program.extend(b"PE\0\0\0\0\x01\0");
    program.extend([0; 16]);
    program.extend(b".rsrc\0\0\0\0\0\0\0\0\0\0\0");
    program.extend(16_u32.to_le_bytes());
    program.extend(START.to_le_bytes());
    program.extend([0; 16]);
    program.extend(0xfeef_04bd_u32.to_le_bytes());
    program.extend([0; 4]);
    for part in [b, a, d, c] {
        program.extend(part.to_le_bytes());
    }
    program
}
