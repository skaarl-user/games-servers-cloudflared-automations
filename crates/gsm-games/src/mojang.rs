//! The version list of Mojang.
//!
//! HTTPS protects the list. The list contains the checksum of each version file,
//! and the version file contains the checksum of the server file.

use gsm_core::game::Version;
use gsm_net::{Checksum, Download, HttpClient};
use serde::{Deserialize, de::DeserializeOwned};

use crate::Error;

const VERSION_LIST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
/// On 2026-12-29, the list had 283 kB.
const MAX_LIST_BYTES: u64 = 8 * 1024 * 1024;
/// On 2026-12-29, the largest file of a version had 52 kB.
const MAX_VERSION_BYTES: u64 = 1024 * 1024;
/// Mojang names Java 16 for Minecraft 1.17 and 1.17.1, but Java 16 gets no security updates.
/// These two versions also operate with Java 17.
const JAVA_WITHOUT_UPDATES: u16 = 16;
const JAVA_WITH_UPDATES: u16 = 17;
/// The files of 1.6.1, 1.6.2, and 1.6.4 contain no version of Java. The versions before and after them use Java 8.
const JAVA_OF_OLD_VERSIONS: u16 = 8;
const FIRST_WITH_JAVA: [u32; 2] = [1, 7];

/// A version that the software can install.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Offer {
    pub(crate) version: Version,
    url: String,
    checksum: Checksum,
}

/// The server of one version.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Server {
    pub(crate) download: Download,
    /// The major version of Java.
    pub(crate) java: u16,
}

#[derive(Deserialize)]
struct VersionList {
    versions: Vec<ListEntry>,
}

#[derive(Deserialize)]
struct ListEntry {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    url: String,
    sha1: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionFile {
    downloads: Downloads,
    java_version: Option<JavaVersion>,
}

#[derive(Deserialize)]
struct Downloads {
    server: ServerFile,
}

#[derive(Deserialize)]
struct ServerFile {
    url: String,
    sha1: String,
    size: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JavaVersion {
    major_version: u16,
}

/// Gets the versions that are not older than `oldest`. The newest version is the first.
pub(crate) async fn offers(client: &HttpClient, oldest: &Version) -> Result<Vec<Offer>, Error> {
    read_list(&client.fetch(VERSION_LIST, MAX_LIST_BYTES).await?, oldest)
}

/// Selects a version. Without a version, the result is the newest one.
pub(crate) fn select(offers: Vec<Offer>, version: Option<&Version>) -> Result<Offer, Error> {
    let mut offers = offers.into_iter();
    match version {
        Some(version) => offers
            .find(|offer| offer.version == *version)
            .ok_or_else(|| Error::VersionNotAvailable(version.clone())),
        None => offers.next().ok_or_else(no_version),
    }
}

/// Gets the address and the checksum of the server file.
pub(crate) async fn server(client: &HttpClient, offer: &Offer) -> Result<Server, Error> {
    let data = client.fetch(&offer.url, MAX_VERSION_BYTES).await?;
    read_version(&data, offer)
}

fn read_list(data: &[u8], oldest: &Version) -> Result<Vec<Offer>, Error> {
    let list: VersionList = json(data)?;
    let mut offers = list
        .versions
        .into_iter()
        .filter(|entry| entry.kind == "release")
        .filter_map(|entry| Some((entry.id.parse::<Version>().ok()?, entry)))
        .filter(|(version, _)| version >= oldest)
        .map(|(version, entry)| {
            Ok(Offer {
                version,
                url: entry.url,
                checksum: sha1(&entry.sha1)?,
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    offers.sort_by(|a, b| b.version.cmp(&a.version));
    if offers.is_empty() {
        return Err(no_version());
    }
    Ok(offers)
}

fn read_version(data: &[u8], offer: &Offer) -> Result<Server, Error> {
    offer
        .checksum
        .verify(data)
        .map_err(|error| Error::MojangData(error.to_string()))?;
    let version: VersionFile = json(data)?;
    let java = match version.java_version {
        Some(java) if java.major_version == JAVA_WITHOUT_UPDATES => JAVA_WITH_UPDATES,
        Some(java) => java.major_version,
        None if offer.version < Version::from(FIRST_WITH_JAVA) => JAVA_OF_OLD_VERSIONS,
        None => {
            let message = "the file of the version does not contain the version of Java";
            return Err(Error::MojangData(message.to_owned()));
        }
    };
    let ServerFile {
        url,
        sha1: hash,
        size,
    } = version.downloads.server;
    Ok(Server {
        download: Download {
            url,
            checksum: sha1(&hash)?,
            max_bytes: size,
        },
        java,
    })
}

fn no_version() -> Error {
    Error::MojangData("the version list has no usable version".to_owned())
}

fn json<T: DeserializeOwned>(data: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(data).map_err(|error| Error::MojangData(error.to_string()))
}

fn sha1(hex: &str) -> Result<Checksum, Error> {
    Checksum::sha1(hex).map_err(|error| Error::MojangData(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "20079a472e74225dc17f924ae69eb7710b372f58";

    fn entry(id: &str, kind: &str) -> String {
        format!(
            r#"{{"id":"{id}","type":"{kind}","url":"https://example.com/{id}.json",
                "time":"2026-12-28T16:18:20+00:00","sha1":"{HASH}","complianceLevel":1}}"#
        )
    }

    fn list(entries: &[String]) -> Vec<u8> {
        let entries = entries.join(",");
        format!(r#"{{"latest":{{"release":"26.4.1"}},"versions":[{entries}]}}"#).into_bytes()
    }

    fn read(entries: &[String]) -> Result<Vec<Offer>, Error> {
        read_list(&list(entries), &"1.2.5".parse().unwrap())
    }

    #[test]
    fn offers_only_releases_with_a_server_file() {
        let offers = read(&[
            entry("26.5-snapshot-1", "snapshot"),
            entry("26.4.1", "release"),
            entry("1.21.9", "release"),
            entry("1.21.11", "release"),
            entry("26.6", "snapshot"),
            entry("1.2.5", "release"),
            entry("1.2.4", "release"),
            entry("1.7.10", "release"),
            entry("b1.8", "old_beta"),
            entry("30.0 Special", "release"),
        ])
        .unwrap();
        let versions: Vec<_> = offers
            .iter()
            .map(|offer| offer.version.to_string())
            .collect();
        assert_eq!(versions, ["26.4.1", "1.21.11", "1.21.9", "1.7.10", "1.2.5"]);
        assert_eq!(offers[0].url, "https://example.com/26.4.1.json");
        assert_eq!(offers[0].checksum, Checksum::sha1(HASH).unwrap());
    }

    #[test]
    fn selects_the_newest_version_or_the_version_of_the_user() {
        let version = |text: &str| text.parse::<Version>().unwrap();
        let select = |selected: Option<&Version>| {
            let offers = read(&[entry("1.21.11", "release"), entry("26.4.1", "release")]);
            select(offers.unwrap(), selected).map(|offer| offer.version)
        };
        assert_eq!(select(None).unwrap(), version("26.4.1"));
        let older = version("1.21.11");
        assert_eq!(select(Some(&older)).unwrap(), older);
        let error = select(Some(&version("1.2.4"))).unwrap_err();
        assert_eq!(
            error.to_string(),
            "the version 1.2.4 of this game is not available"
        );
    }

    #[test]
    fn an_incorrect_list_is_an_error() {
        for data in [
            list(&[]),
            list(&[entry("1.2.4", "release")]),
            list(&[entry("26.4.1", "release").replace(HASH, "1234")]),
            list(&[entry("26.4.1", "release").replace("sha1", "md5")]),
            b"<html></html>".to_vec(),
        ] {
            let result = read_list(&data, &"1.2.5".parse().unwrap());
            assert!(matches!(result, Err(Error::MojangData(_))), "{result:?}");
        }
    }

    const VERSION: &str = r#"{"id":"26.4.1","downloads":{
        "client":{"sha1":"a","size":1,"url":"https://example.com/client.jar"},
        "server":{"sha1":"20079a472e74225dc17f924ae69eb7710b372f58","size":64187408,
            "url":"https://example.com/server.jar"}},
        "javaVersion":{"component":"java-runtime-epsilon","majorVersion":25}}"#;

    /// The offer of the version with this file.
    fn offer(version: &str, data: &str) -> Offer {
        // The checksum of a text is not known. Thus, the error of a wrong checksum supplies it.
        let error = Checksum::sha1(HASH).unwrap().verify(data.as_bytes());
        let error = error.unwrap_err().to_string();
        Offer {
            version: version.parse().unwrap(),
            url: String::new(),
            checksum: Checksum::sha1(error.rsplit(' ').next().unwrap()).unwrap(),
        }
    }

    fn read_file(version: &str, data: &str) -> Result<Server, Error> {
        read_version(data.as_bytes(), &offer(version, data))
    }

    #[test]
    fn reads_the_server_of_a_version() {
        let server = read_file("26.4.1", VERSION).unwrap();
        let expected = Server {
            download: Download {
                url: "https://example.com/server.jar".to_owned(),
                checksum: Checksum::sha1(HASH).unwrap(),
                max_bytes: 64_187_408,
            },
            java: 25,
        };
        assert_eq!(server, expected);
        for (java, expected) in [(8, 8), (16, 17), (17, 17), (21, 21)] {
            let changed = VERSION.replace(":25", &format!(":{java}"));
            assert_eq!(read_file("1.7.2", &changed).unwrap().java, expected);
        }
        let without_java = VERSION.replace("javaVersion", "java");
        assert_eq!(read_file("1.6.4", &without_java).unwrap().java, 8);
        assert!(read_file("1.7.2", &without_java).is_err());
    }

    #[test]
    fn an_incorrect_version_file_is_an_error() {
        let changed = VERSION.replace("server.jar", "other.jar");
        assert!(read_version(changed.as_bytes(), &offer("26.4.1", VERSION)).is_err());
        for (from, to) in [
            ("\"server\"", "\"windows_server\""),
            ("majorVersion", "major"),
            (HASH, "a"),
            ("64187408", "-1"),
        ] {
            let changed = VERSION.replace(from, to);
            let result = read_file("26.4.1", &changed);
            assert!(matches!(result, Err(Error::MojangData(_))), "{to}");
        }
    }
}
