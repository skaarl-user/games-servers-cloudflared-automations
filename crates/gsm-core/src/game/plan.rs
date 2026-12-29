use std::{collections::BTreeMap, error::Error, fmt};

use super::{
    ConsoleEncoding, GameDefinition, Outgoing, Placeholder, Platform, Program, RelativePath,
    Runtime, ServerFile, Version, properties::is_plain_value,
};
use crate::{config::MemoryMib, text::Secret};

/// The values of one game server that its definition does not know.
#[derive(Debug, Clone)]
pub struct StartInput<'a> {
    /// The operating system of this computer.
    pub platform: Platform,
    /// The version of the installed server files. Do not read it from the directory of the server.
    pub version: &'a Version,
    /// The memory setting of the server.
    pub memory: MemoryMib,
    /// The port in the isolation for each port of the definition.
    pub ports: &'a BTreeMap<String, u16>,
    /// The password of the server.
    pub password: Option<&'a Secret>,
    /// The user accepted the agreement of the game.
    pub agreement_accepted: bool,
}

/// All data that the daemon needs to start one game server in the isolation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct StartPlan {
    /// The software that the program needs.
    pub runtime: Runtime,
    /// The program.
    pub program: Program,
    /// The final arguments.
    pub args: Vec<String>,
    /// The encoding of the console commands.
    pub console_encoding: ConsoleEncoding,
    /// The full contents of each file that the daemon must write first.
    ///
    /// The contents can include the password of the server.
    pub files: BTreeMap<RelativePath, Secret>,
    /// The outgoing connections that the isolation must permit.
    pub outgoing: Outgoing,
}

/// The cause why a game server cannot start with the given values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// The definition does not support this operating system.
    PlatformNotSupported(Platform),
    /// The user did not accept the agreement at this address.
    AgreementNotAccepted(String),
    /// The caller gave no number for this port.
    PortMissing(String),
    /// The game needs a password, but the server has none.
    PasswordMissing,
    /// The game could read this value incorrectly. The error does not contain the value.
    ValueNotPermitted {
        /// The file that would contain the value.
        file: RelativePath,
        /// The name of the value.
        name: String,
    },
}

impl fmt::Display for StartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlatformNotSupported(platform) => {
                let platform = match platform {
                    Platform::Windows => "Windows",
                    Platform::Linux => "Linux",
                };
                write!(
                    formatter,
                    "the software cannot start this game on {platform}"
                )
            }
            Self::AgreementNotAccepted(url) => write!(
                formatter,
                "you did not accept the agreement of this game. Read it at {url}, and accept it first"
            ),
            Self::PortMissing(id) => write!(formatter, "the port `{id}` has no number"),
            Self::PasswordMissing => {
                formatter.write_str("the server has no password. Set a password first")
            }
            Self::ValueNotPermitted { file, name } => write!(
                formatter,
                "the value of `{name}` in the file `{file}` is not permitted. \
                 Use letters, digits, and symbols of the English keyboard, without `\\`"
            ),
        }
    }
}

impl Error for StartError {}

impl GameDefinition {
    /// Makes the arguments and the files for one start.
    ///
    /// # Errors
    ///
    /// Returns an error if a value is missing or not safe, or if the user did not accept the agreement.
    /// The daemon must not start the server then.
    pub fn plan_start(&self, input: &StartInput<'_>) -> Result<StartPlan, StartError> {
        let start = self
            .start
            .get(&input.platform)
            .ok_or(StartError::PlatformNotSupported(input.platform))?;
        if let Some(agreement) = &self.agreement
            && !input.agreement_accepted
        {
            return Err(StartError::AgreementNotAccepted(agreement.url.clone()));
        }
        let rules = || self.rules(input.version);
        // Java ignores its own options after the name of the program. Thus, the arguments of the rules are first.
        let args = rules()
            .flat_map(|rule| &rule.args)
            .chain(&start.args)
            .map(|template| template.render(|placeholder| input.value(placeholder)))
            .collect::<Result<_, _>>()?;
        let mut files = self.files.clone();
        for (path, file) in rules().flat_map(|rule| rule.files.clone()) {
            match (files.get_mut(&path), file) {
                (
                    Some(ServerFile::Properties { values: old }),
                    ServerFile::Properties { values: new },
                ) => old.extend(new),
                (_, file) => {
                    files.insert(path, file);
                }
            }
        }
        let files = files
            .into_iter()
            .map(|(path, file)| {
                let contents = input.contents(&path, &file)?;
                Ok((path, contents))
            })
            .collect::<Result<_, _>>()?;
        let outgoing = rules().filter_map(|rule| rule.outgoing).last();
        Ok(StartPlan {
            runtime: start.runtime,
            program: start.program.clone(),
            args,
            console_encoding: start.console_encoding,
            files,
            outgoing: outgoing.unwrap_or(self.outgoing),
        })
    }
}

impl StartInput<'_> {
    fn value(&self, placeholder: &Placeholder) -> Result<String, StartError> {
        match placeholder {
            Placeholder::MemoryMib => Ok(self.memory.get().to_string()),
            // An empty password would open the server for each player.
            Placeholder::Password => self
                .password
                .map(Secret::expose)
                .filter(|password| !password.is_empty())
                .map(str::to_owned)
                .ok_or(StartError::PasswordMissing),
            Placeholder::Port(id) => self
                .ports
                .get(id)
                .map(ToString::to_string)
                .ok_or_else(|| StartError::PortMissing(id.clone())),
        }
    }

    fn contents(&self, path: &RelativePath, file: &ServerFile) -> Result<Secret, StartError> {
        let values = match file {
            ServerFile::Properties { values } => values,
            ServerFile::Text { text } => return Ok(Secret::new(text.clone())),
        };
        let lines = values
            .iter()
            .map(|(name, template)| {
                let value = template.render(|placeholder| self.value(placeholder))?;
                if is_plain_value(&value) {
                    Ok(format!("{name}={value}\n"))
                } else {
                    Err(StartError::ValueNotPermitted {
                        file: path.clone(),
                        name: name.to_string(),
                    })
                }
            })
            .collect::<Result<String, _>>()?;
        Ok(Secret::new(lines))
    }
}
