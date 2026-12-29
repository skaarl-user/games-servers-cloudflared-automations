//! The texts that the Windows functions read: command lines, environments, and rights.
//!
//! These functions are pure. Thus, the tests on Linux also examine them.

use std::io;

/// The entry of a list of rights that lets all apps read a program. `Program Files` has this entry.
const ALL_APPS: &str = ";AC)";
/// The right of all apps to operate on the hidden window station. They cannot use its clipboard (`GW`).
const APPS_ON_STATION: &str = "(A;;GRGX;;;AC)";

/// Makes the command line of a program. The rules are those of the C library from Microsoft.
///
/// # Errors
///
/// Returns an error if a text contains a character that would change the meaning.
pub(crate) fn command_line(program: &str, arguments: &[String]) -> io::Result<String> {
    if program.contains(['"', '\0']) || arguments.iter().any(|text| text.contains('\0')) {
        return Err(incorrect("a character in the command is not permitted"));
    }
    let mut line = format!("\"{program}\"");
    for argument in arguments {
        line.push_str(" \"");
        let mut backslashes = 0;
        for character in argument.chars() {
            if character == '"' {
                // Before a quotation mark, each `\` needs a second one. The mark also needs one.
                line.extend(std::iter::repeat_n('\\', backslashes + 1));
            }
            backslashes = if character == '\\' {
                backslashes + 1
            } else {
                0
            };
            line.push(character);
        }
        line.extend(std::iter::repeat_n('\\', backslashes));
        line.push('"');
    }
    Ok(line)
}

/// Makes the environment of a program: `NAME=value` for each variable, in the order of the names.
///
/// # Errors
///
/// Returns an error if a text contains a character that would change the meaning.
pub(crate) fn environment(variables: &[(&str, String)]) -> io::Result<Vec<u16>> {
    let mut variables: Vec<_> = variables.iter().collect();
    variables.sort_by_key(|(name, _)| name.to_ascii_uppercase());
    let mut block = Vec::new();
    for (name, value) in variables {
        if name.is_empty() || name.contains(['=', '\0']) || value.contains('\0') {
            return Err(incorrect("an environment variable is not permitted"));
        }
        block.extend(format!("{name}={value}\0").encode_utf16());
    }
    block.push(0);
    Ok(block)
}

/// The rights for a directory of private files: only the user and Windows (`SY`).
pub(crate) fn private_directory(user: &str) -> String {
    format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)")
}

/// The rights for the directory of a game server. The game server can change the files, but not the rights.
///
/// A program in an `AppContainer` has the integrity level "low" (`LW`). Without this label, Windows refuses to write.
pub(crate) fn server_directory(user: &str, server: &str) -> String {
    let private = private_directory(user);
    format!("{private}(A;OICI;0x1301bf;;;{server})S:(ML;OICI;NW;;;LW)")
}

/// The rights for a pipe. Only the user can connect, and optionally one game server.
///
/// The owner is the user, also if an administrator starts the daemon. The client examines the owner.
pub(crate) fn pipe(user: &str, server: Option<&str>) -> String {
    let private = format!("O:{user}D:P(A;;GA;;;{user})");
    match server {
        None => private,
        Some(server) => format!("{private}(A;;GRGW;;;{server})S:(ML;;NW;;;LW)"),
    }
}

/// The rights for the hidden window station.
pub(crate) fn window_station(user: &str) -> String {
    with_all_apps(&format!("D:(A;;GA;;;{user})"))
}

/// Adds the right of all apps to the rights of a window station. The text must contain only the list of the entries.
pub(crate) fn with_all_apps(rights: &str) -> String {
    format!("{rights}{APPS_ON_STATION}")
}

/// The rights for the desktop of one game server. Other game servers cannot use it.
///
/// Without the label for a low integrity level, Windows refuses to make a window.
pub(crate) fn desktop(user: &str, server: &str) -> String {
    format!("D:P(A;;GA;;;{user})(A;;GRGWGX;;;{server})S:(ML;;NW;;;LW)")
}

/// Examines if all apps can read an object with these rights.
pub(crate) fn permits_all_apps(rights: &str) -> bool {
    permitted(rights).any(|entry| entry.ends_with(ALL_APPS))
}

/// Examines if the rights contain an entry for this identity.
pub(crate) fn permits(rights: &str, identity: &str) -> bool {
    let identity = format!(";{identity})");
    permitted(rights).any(|entry| entry.ends_with(&identity))
}

/// The entries that give a right, for example `(A;OICI;FA;;;SY)`.
fn permitted(rights: &str) -> impl Iterator<Item = &str> {
    rights
        .split_inclusive(')')
        .filter_map(|text| text.find("(A;").map(|start| &text[start..]))
}

fn incorrect(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "S-1-5-21-1-2-3-1001";
    const SERVER: &str = "S-1-15-2-1-2-3-4-5-6-7";

    fn line(arguments: &[&str]) -> String {
        let arguments: Vec<_> = arguments.iter().map(ToString::to_string).collect();
        command_line(r"C:\a b\java.exe", &arguments).unwrap()
    }

    #[test]
    fn each_argument_stays_one_argument() {
        assert_eq!(line(&[]), r#""C:\a b\java.exe""#);
        assert_eq!(line(&["-jar", ""]), r#""C:\a b\java.exe" "-jar" """#);
        assert_eq!(line(&[r"C:\a b\"]), r#""C:\a b\java.exe" "C:\a b\\""#);
        assert_eq!(line(&[r#"a" & "b"#]), r#""C:\a b\java.exe" "a\" & \"b""#);
        assert_eq!(line(&[r#"a\\"b"#]), r#""C:\a b\java.exe" "a\\\\\"b""#);
        assert_eq!(line(&[r"a\\b"]), r#""C:\a b\java.exe" "a\\b""#);
    }

    #[test]
    fn rejects_a_character_that_changes_the_command() {
        assert!(command_line("a\" b", &[]).is_err());
        assert!(command_line("a\0b", &[]).is_err());
        assert!(command_line("a", &["b\0c".to_owned()]).is_err());
    }

    #[test]
    fn the_environment_is_in_order() {
        let variables = [
            ("b", "2".to_owned()),
            ("A", "1=1".to_owned()),
            ("C", String::new()),
        ];
        let block = environment(&variables).unwrap();
        assert_eq!(String::from_utf16(&block).unwrap(), "A=1=1\0b=2\0C=\0\0");
        for (name, value) in [("a=b", "c"), ("", "c"), ("a\0", "c"), ("a", "b\0c=d")] {
            assert!(environment(&[(name, value.to_owned())]).is_err());
        }
    }

    #[test]
    fn a_game_server_gets_only_its_own_directory_and_pipe() {
        assert!(!permits(&private_directory(USER), SERVER));
        assert!(!permits(&pipe(USER, None), SERVER));
        assert!(permits(&server_directory(USER, SERVER), SERVER));
        assert!(permits(&pipe(USER, Some(SERVER)), SERVER));
        // `P` stops the rights of the folder above.
        for rights in [private_directory(USER), server_directory(USER, SERVER)] {
            assert!(rights.starts_with("D:P(") && permits(&rights, USER));
            assert!(!permits_all_apps(&rights));
        }
    }

    #[test]
    fn a_game_server_gets_only_its_own_desktop() {
        let station = window_station(USER);
        assert!(permits(&station, USER) && permits_all_apps(&station));
        // The right to write contains the right to use the clipboard.
        assert!(!station.contains("GW"), "{station}");
        let desktop = desktop(USER, SERVER);
        assert!(permits(&desktop, USER) && permits(&desktop, SERVER));
        assert!(!permits_all_apps(&desktop), "{desktop}");
    }

    #[test]
    fn finds_the_right_of_all_apps() {
        let program_files = "D:AI(A;ID;FA;;;SY)(A;ID;0x1200a9;;;BU)(A;ID;0x1200a9;;;AC)";
        assert!(permits_all_apps(program_files));
        // An entry that refuses the access, and an entry for a different group.
        assert!(!permits_all_apps("D:(D;;FA;;;AC)(A;;FA;;;BA)"));
        assert!(!permits_all_apps(""));
    }
}
