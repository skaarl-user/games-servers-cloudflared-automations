//! The version in a Windows program.
//!
//! The Terraria server contains it on Windows and on Linux, because the two servers are .NET programs.
//! The format is in the Microsoft documentation "PE Format" and "`VS_FIXEDFILEINFO` structure".

use gsm_core::game::Version;

/// The start of the structure `VS_FIXEDFILEINFO`.
const SIGNATURE: [u8; 4] = 0xfeef_04bd_u32.to_le_bytes();
const SECTION_BYTES: usize = 40;

/// Finds the file version of a program. It does not contain zeros at its end: `1.4.5`, and not `1.4.5.0`.
pub(crate) fn program_version(program: &[u8]) -> Option<Version> {
    let header = program.get(number(program, 0x3c)?..)?;
    if !header.starts_with(b"PE\0\0") {
        return None;
    }
    let sections = short_number(header, 6)?;
    let optional_header_bytes = short_number(header, 20)?;
    let resources = header
        .get(24 + optional_header_bytes..)?
        .as_chunks::<SECTION_BYTES>()
        .0
        .iter()
        .take(sections)
        .find(|section| section.starts_with(b".rsrc\0"))?;
    let (bytes, start) = (number(resources, 16)?, number(resources, 20)?);
    // Terraria contains other programs as data. Thus, examine only the resources of the program itself.
    let resources = program.get(start..)?.get(..bytes)?;
    let information = resources
        .windows(SIGNATURE.len())
        .position(|bytes| bytes == SIGNATURE)?;
    // Each half of a number is a part of the version. The higher half is the first one.
    let mut version = [10, 8, 14, 12]
        .map(|offset| short_number(resources, information + offset))
        .into_iter()
        .collect::<Option<Vec<_>>>()?;
    while version.len() > 1 && version.last() == Some(&0) {
        version.pop();
    }
    let version: Vec<_> = version.iter().map(ToString::to_string).collect();
    version.join(".").parse().ok()
}

fn number(data: &[u8], offset: usize) -> Option<usize> {
    let bytes = data.get(offset..)?.first_chunk()?;
    usize::try_from(u32::from_le_bytes(*bytes)).ok()
}

fn short_number(data: &[u8], offset: usize) -> Option<usize> {
    let bytes = data.get(offset..)?.first_chunk()?;
    Some(u16::from_le_bytes(*bytes).into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The smallest data that has the version of a program.
    pub(crate) fn program(version: [u16; 4]) -> Vec<u8> {
        let mut program = vec![0; 0x3c];
        program.extend(0x40_u32.to_le_bytes());
        program.extend(b"PE\0\0\0\0");
        program.extend(2_u16.to_le_bytes());
        program.extend([0; 12]);
        program.extend(4_u16.to_le_bytes());
        program.extend([0; 2 + 4]);
        for (name, bytes, start) in [(b".text\0\0\0", 60, 172), (b".rsrc\0\0\0", 20_u32, 232)] {
            let end = program.len() + SECTION_BYTES;
            program.extend(name);
            program.extend([0; 8]);
            program.extend(bytes.to_le_bytes());
            program.extend(u32::to_le_bytes(start));
            program.resize(end, 0);
        }
        assert_eq!(program.len(), 172);
        // A different program in the data.
        program.extend(SIGNATURE);
        program.extend([9; 56]);
        let [a, b, c, d] = version;
        program.extend([0; 4]);
        program.extend(SIGNATURE);
        program.extend([0; 4]);
        for part in [b, a, d, c] {
            program.extend(part.to_le_bytes());
        }
        program
    }

    #[test]
    fn finds_the_version() {
        for (parts, version) in [
            ([1, 4, 6, 2], "1.4.6.2"),
            ([1, 4, 5, 0], "1.4.5"),
            ([1, 0, 0, 0], "1"),
            ([1, 0, 0, 7], "1.0.0.7"),
            ([0, 0, 0, 0], "0"),
        ] {
            let found = program_version(&program(parts));
            assert_eq!(found, Some(version.parse().unwrap()));
        }
    }

    #[test]
    fn data_without_a_version_gives_nothing() {
        let program = program([1, 4, 6, 2]);
        for length in 0..program.len() {
            assert_eq!(program_version(&program[..length]), None, "{length}");
        }
        // Locations: the start of the header, its signature, and its size. Then the name, the size, and the start of the resources.
        for offset in [0x3f, 0x40, 0x54, 0x84, 0x97, 0x9b] {
            let mut changed = program.clone();
            changed[offset] = 0xff;
            assert_eq!(program_version(&changed), None, "{offset}");
        }
    }
}
