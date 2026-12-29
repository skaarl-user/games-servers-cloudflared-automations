//! The start of a program with the attributes that the standard library does not support.

use std::{
    ffi::c_void,
    io,
    marker::PhantomData,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr,
};

use windows_sys::Win32::{
    Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0},
    Security::{SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES},
    System::Threading::{
        CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
        DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
        InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
        PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
        PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, STARTF_USESTDHANDLES,
        STARTUPINFOEXW, STARTUPINFOW, UpdateProcThreadAttribute, WaitForSingleObject,
    },
    System::WindowsProgramming::PROCESS_CREATION_CHILD_PROCESS_RESTRICTED,
};

use super::{Desktop, Job, Sid, identity::binary, successful, wide};
use crate::formats;

/// The right to connect to the internet: the capability `internetClient`.
const INTERNET: &str = "S-1-15-3-1";
/// The attribute of a capability that is active (`SE_GROUP_ENABLED`).
const ENABLED: u32 = 4;

/// A program to start.
#[derive(Debug)]
pub(crate) struct Program<'a> {
    /// The full path.
    pub(crate) path: &'a Path,
    pub(crate) arguments: &'a [String],
    /// The current directory.
    pub(crate) directory: &'a Path,
    pub(crate) input: OwnedHandle,
    pub(crate) output: OwnedHandle,
    pub(crate) kind: Kind<'a>,
}

/// The rights of a new program.
#[derive(Debug)]
pub(crate) enum Kind<'a> {
    /// The launcher gets a new isolation. It can start one more program in the same isolation.
    Launcher(Isolated<'a>),
    /// The game server gets the isolation, the environment, and the console of the launcher.
    /// It cannot start a different program.
    GameServer,
    /// The daemon gets the rights and the environment of the user. It has a console without a window.
    Daemon,
}

/// The isolation of a new program.
#[derive(Debug)]
pub(crate) struct Isolated<'a> {
    pub(crate) identity: &'a Sid,
    /// The program can connect to the internet.
    pub(crate) internet: bool,
    pub(crate) job: &'a Job,
    /// The desktop of the program. Its other programs use the same desktop.
    pub(crate) desktop: &'a Desktop,
    /// All environment variables. The program does not get the variables of the user.
    pub(crate) environment: &'a [(&'a str, String)],
}

impl Program<'_> {
    /// Starts the program. It gets only the handles in this value.
    pub(crate) fn start(self) -> io::Result<Process> {
        let path = self.path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        let mut line = wide(formats::command_line(path, self.arguments)?)?;
        let path = wide(path)?;
        let directory = wide(self.directory)?;
        let internet = binary(INTERNET)?;
        let mut capabilities = [SID_AND_ATTRIBUTES {
            Sid: internet.0,
            Attributes: ENABLED,
        }];

        let mut handles = vec![self.input, self.output];
        if let Kind::Launcher(isolation) = &self.kind {
            handles.push(isolation.job.handle_without_rights()?);
        }
        let inherited = inheritable(&handles)?;

        let container;
        let jobs;
        let mut desktop = None;
        let environment;
        // This value uses the other values. Rust drops it first, because it is the last one.
        let mut attributes;
        match &self.kind {
            Kind::Launcher(isolation) => {
                let identity = isolation.identity.to_binary()?;
                container = (
                    SECURITY_CAPABILITIES {
                        AppContainerSid: identity.0,
                        // Windows refuses a list that is empty but has an address (error 87).
                        Capabilities: if isolation.internet {
                            capabilities.as_mut_ptr()
                        } else {
                            ptr::null_mut()
                        },
                        CapabilityCount: isolation.internet.into(),
                        Reserved: 0,
                    },
                    identity,
                );
                jobs = [isolation.job.handle().as_raw_handle()];
                desktop = Some(wide(isolation.desktop.name())?);
                environment = Some(formats::environment(isolation.environment)?);
                attributes = Attributes::new(3)?;
                attributes.set(&Attribute::Container(&container.0))?;
                attributes.set(&Attribute::Jobs(&jobs))?;
            }
            Kind::GameServer => {
                environment = None;
                attributes = Attributes::new(2)?;
                attributes.set(&Attribute::ChildProcesses(
                    &PROCESS_CREATION_CHILD_PROCESS_RESTRICTED,
                ))?;
            }
            Kind::Daemon => {
                environment = None;
                attributes = Attributes::new(1)?;
            }
        }
        attributes.set(&Attribute::Handles(&inherited))?;

        let start = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: u32::try_from(size_of::<STARTUPINFOEXW>()).map_err(io::Error::other)?,
                // Without a name, the program gets the desktop of its parent.
                lpDesktop: desktop.as_mut().map_or(ptr::null_mut(), Vec::as_mut_ptr),
                dwFlags: STARTF_USESTDHANDLES,
                hStdInput: inherited[0],
                hStdOutput: inherited[1],
                hStdError: inherited[1],
                ..Default::default()
            },
            lpAttributeList: attributes.list(),
        };
        let mut flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT;
        if !matches!(self.kind, Kind::GameServer) {
            // The launcher gets its own console without a window, and the game server uses the same console.
            // A game server cannot make its own console, because the console is also a process.
            flags |= CREATE_NO_WINDOW;
        }
        let mut process = PROCESS_INFORMATION::default();
        // SAFETY: the texts end with zero, the environment ends with two zeros, and Windows can change `line`.
        // `start` has the size `cb`, as the flag for the extended structure requires.
        // Its attributes and all values that they use exist until the end of this function.
        successful(unsafe {
            CreateProcessW(
                path.as_ptr(),
                line.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                1,
                flags,
                environment
                    .as_ref()
                    .map_or(ptr::null(), |block| block.as_ptr().cast()),
                directory.as_ptr(),
                (&raw const start).cast(),
                &raw mut process,
            )
        })?;
        // SAFETY: the function above opened this handle, and only this value closes it.
        drop(unsafe { OwnedHandle::from_raw_handle(process.hThread) });
        // SAFETY: the function above opened this handle, and only this value closes it.
        Ok(Process(unsafe {
            OwnedHandle::from_raw_handle(process.hProcess)
        }))
    }
}

/// Permits that a new program gets these handles.
fn inheritable(handles: &[OwnedHandle]) -> io::Result<Vec<HANDLE>> {
    for handle in handles {
        // A program that a different thread starts at this moment can also get these handles.
        // The harm is small: the console then ends later. Rust closes our handles after the start.
        // SAFETY: the handle is open.
        successful(unsafe {
            SetHandleInformation(
                handle.as_raw_handle(),
                HANDLE_FLAG_INHERIT,
                HANDLE_FLAG_INHERIT,
            )
        })?;
    }
    Ok(handles.iter().map(AsRawHandle::as_raw_handle).collect())
}

/// A program that operates.
#[derive(Debug)]
pub(crate) struct Process(OwnedHandle);

impl Process {
    /// Waits for the end of the program. The result is its exit code.
    pub(crate) fn wait(&self) -> io::Result<i32> {
        // SAFETY: the handle is open during the call.
        let result = unsafe { WaitForSingleObject(self.0.as_raw_handle(), INFINITE) };
        if result != WAIT_OBJECT_0 {
            return Err(io::Error::last_os_error());
        }
        let mut code = 0;
        // SAFETY: the handle is open, and `code` is a place for the result.
        successful(unsafe { GetExitCodeProcess(self.0.as_raw_handle(), &raw mut code) })?;
        Ok(code.cast_signed())
    }
}

/// The attributes for the start of a program.
struct Attributes<'a> {
    /// Windows uses this memory for its own structure. `usize` gives the correct alignment.
    memory: Vec<usize>,
    /// The list contains pointers to these values.
    values: PhantomData<&'a ()>,
}

/// One attribute. Each variant has the type that Windows requires.
enum Attribute<'a> {
    /// The only handles that the program gets.
    Handles(&'a [HANDLE]),
    Container(&'a SECURITY_CAPABILITIES),
    /// The jobs of the program from its first instruction.
    Jobs(&'a [HANDLE]),
    ChildProcesses(&'a u32),
}

impl<'a> Attributes<'a> {
    fn new(count: u32) -> io::Result<Self> {
        let mut size = 0;
        // SAFETY: without a list, this function only writes the necessary size. It then always shows a failure.
        unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), count, 0, &raw mut size) };
        if size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut memory = vec![0_usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: the memory has the size that the function asked for, for the same number of attributes.
        successful(unsafe {
            InitializeProcThreadAttributeList(memory.as_mut_ptr().cast(), count, 0, &raw mut size)
        })?;
        Ok(Self {
            memory,
            values: PhantomData,
        })
    }

    /// Adds an attribute. The list keeps the pointer, so the value must exist as long as the list.
    fn set(&mut self, attribute: &Attribute<'a>) -> io::Result<()> {
        let (name, value, size): (_, *const c_void, _) = match attribute {
            Attribute::Handles(handles) => (
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                handles.as_ptr().cast(),
                size_of_val(*handles),
            ),
            Attribute::Container(container) => (
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
                ptr::from_ref(*container).cast(),
                size_of_val(*container),
            ),
            Attribute::Jobs(jobs) => (
                PROC_THREAD_ATTRIBUTE_JOB_LIST,
                jobs.as_ptr().cast(),
                size_of_val(*jobs),
            ),
            Attribute::ChildProcesses(policy) => (
                PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
                ptr::from_ref(*policy).cast(),
                size_of_val(*policy),
            ),
        };
        let name = usize::try_from(name).map_err(io::Error::other)?;
        // SAFETY: the list is ready. `value` has the type of the attribute and the size `size`.
        // The lifetime `'a` makes sure that the value exists as long as the list.
        successful(unsafe {
            UpdateProcThreadAttribute(
                self.list(),
                0,
                name,
                value,
                size,
                ptr::null_mut(),
                ptr::null(),
            )
        })
    }

    fn list(&mut self) -> *mut c_void {
        self.memory.as_mut_ptr().cast()
    }
}

impl Drop for Attributes<'_> {
    fn drop(&mut self) {
        // SAFETY: `new` made this list, and nothing uses it after this call.
        unsafe { DeleteProcThreadAttributeList(self.list()) };
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    /// The arguments for the next function.
    const PROGRAM: [&str; 4] = [
        "--ignored",
        "--exact",
        "--nocapture",
        "system::program::tests::program",
    ];

    /// This is not a test. The next tests start it as a program.
    #[test]
    #[ignore = "a different test starts this program"]
    fn program() {
        let mut line = String::new();
        io::stdin().read_line(&mut line).unwrap();
        let other = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .output();
        println!("line: {line}other program: {}", other.is_ok());
        std::process::exit(7);
    }

    #[test]
    fn a_game_server_gets_its_console_and_cannot_start_a_program() {
        let (input, mut console) = io::pipe().unwrap();
        let (mut output, writer) = io::pipe().unwrap();
        let root = tempfile::tempdir().unwrap();
        let process = Program {
            path: &std::env::current_exe().unwrap(),
            arguments: &PROGRAM.map(str::to_owned),
            directory: root.path(),
            input: input.into(),
            output: writer.into(),
            kind: Kind::GameServer,
        }
        .start()
        .unwrap();
        console.write_all(b"save-all\r\n").unwrap();
        let mut text = String::new();
        // This also shows that no handle of the console stays open in this program.
        output.read_to_string(&mut text).unwrap();
        assert_eq!(process.wait().unwrap(), 7);
        assert!(text.contains("line: save-all"), "{text}");
        assert!(text.contains("other program: false"), "{text}");
    }

    #[test]
    fn the_daemon_can_start_programs() {
        let (input, mut console) = io::pipe().unwrap();
        let (mut output, writer) = io::pipe().unwrap();
        let process = Program {
            path: &std::env::current_exe().unwrap(),
            arguments: &PROGRAM.map(str::to_owned),
            directory: &std::env::current_dir().unwrap(),
            input: input.into(),
            output: writer.into(),
            kind: Kind::Daemon,
        }
        .start()
        .unwrap();
        console.write_all(b"a\n").unwrap();
        let mut text = String::new();
        output.read_to_string(&mut text).unwrap();
        assert_eq!(process.wait().unwrap(), 7);
        assert!(text.contains("other program: true"), "{text}");
    }

    /// The isolation test program examines the isolation. This test finds a failure of the start sooner.
    #[test]
    fn a_program_starts_in_the_isolation() {
        let name = format!("gsm.test.{}", crate::unique::name());
        let identity = Sid::of_container(&name).unwrap();
        let desktop = Desktop::new(&Sid::of_user().unwrap(), &identity).unwrap();
        // Without the variables for these directories, Windows does not start an `AppContainer` (error 203).
        let environment = [
            "APPDATA",
            "LOCALAPPDATA",
            "SystemRoot",
            "TEMP",
            "TMP",
            "USERPROFILE",
        ]
        .map(|name| (name, r"C:\Windows".to_owned()));
        let start = |internet| {
            let (input, _console) = io::pipe()?;
            let (mut output, writer) = io::pipe()?;
            let job = Job::new(gsm_core::config::MemoryMib::try_from(512).unwrap())?;
            let process = Program {
                // All apps can read the programs of Windows.
                path: Path::new(r"C:\Windows\System32\hostname.exe"),
                arguments: &[],
                directory: Path::new(r"C:\Windows"),
                input: input.into(),
                output: writer.into(),
                kind: Kind::Launcher(Isolated {
                    identity: &identity,
                    internet,
                    job: &job,
                    desktop: &desktop,
                    environment: &environment,
                }),
            }
            .start()?;
            let mut text = String::new();
            output.read_to_string(&mut text)?;
            Ok::<_, io::Error>((process.wait()?, text.trim().is_empty()))
        };
        let results = [false, true].map(start);
        crate::system::remove_container(&name).unwrap();
        for result in results {
            assert_eq!(result.unwrap(), (0, false));
        }
    }

    #[test]
    fn a_missing_program_is_an_error() {
        let (input, _console) = io::pipe().unwrap();
        let (_output, writer) = io::pipe().unwrap();
        let root = tempfile::tempdir().unwrap();
        let program = Program {
            path: &root.path().join("missing.exe"),
            arguments: &[],
            directory: root.path(),
            input: input.into(),
            output: writer.into(),
            kind: Kind::GameServer,
        };
        let error = program.start().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
