//! The installers that the publishers supply, with their published checksums.
//!
//! The software verifies the checksum before Windows starts an installer. There is no bypass.

use gsm_net::{Checksum, Download, HttpClient};
use serde::{Deserialize, de::DeserializeOwned};

use crate::{Error, packages::Source};

/// The size limit of the data about a release.
const MAX_DATA_BYTES: u64 = 1024 * 1024;
/// The size limit of an installer. The largest one is Tailscale with 172 MB.
const MAX_INSTALLER_BYTES: u64 = 500_000_000;

const CLOUDFLARE_RELEASE: &str =
    "https://api.github.com/repos/cloudflare/cloudflared/releases/latest";
/// The file of Cloudflare for Windows with 64 bits.
const CLOUDFLARE_FILE: &str = "cloudflared-windows-amd64.msi";
const TAILSCALE_FILES: &str = "https://pkgs.tailscale.com/stable/";

/// An installer that a publisher supplies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installer {
    pub(crate) version: String,
    pub(crate) file_name: String,
    pub(crate) download: Download,
}

/// Asks the publisher for the data of its newest installer.
pub(crate) async fn newest(
    http: &HttpClient,
    source: &Source,
    publisher: &'static str,
) -> Result<Installer, Error> {
    let data = async |url: &str| http.fetch(url, MAX_DATA_BYTES).await;
    let answer = |problem| Error::Answer { publisher, problem };
    match source {
        Source::Adoptium { version } => adoptium(*version, &data(&adoptium_url(*version)).await?),
        Source::Cloudflare => cloudflare(&data(CLOUDFLARE_RELEASE).await?),
        Source::Tailscale => {
            let list = data(&format!("{TAILSCALE_FILES}?mode=json")).await?;
            let (version, file) = tailscale_file(&list).map_err(answer)?;
            let checksum = data(&format!("{TAILSCALE_FILES}{file}.sha256")).await?;
            tailscale(&version, &file, &checksum)
        }
        Source::Xna => xna(),
    }
    .map_err(answer)
}

fn adoptium_url(version: u16) -> String {
    format!(
        "https://api.adoptium.net/v3/assets/latest/{version}/hotspot\
         ?architecture=x64&image_type=jre&os=windows&vendor=eclipse"
    )
}

fn adoptium(version: u16, data: &[u8]) -> Result<Installer, String> {
    #[derive(Deserialize)]
    struct Release {
        binary: Binary,
        version: Version,
    }
    #[derive(Deserialize)]
    struct Binary {
        installer: File,
    }
    #[derive(Deserialize)]
    struct File {
        link: String,
        checksum: String,
        size: u64,
    }
    #[derive(Deserialize)]
    struct Version {
        major: u16,
        openjdk_version: String,
    }
    let release = json::<Vec<Release>>(data)?
        .into_iter()
        .find(|release| release.version.major == version)
        .ok_or_else(|| format!("there is no installer for Java {version}"))?;
    let file = release.binary.installer;
    installer(
        &release.version.openjdk_version,
        &file.link,
        &format!("https://github.com/adoptium/temurin{version}-binaries/releases/download/"),
        &file.checksum,
        file.size,
    )
}

/// Cloudflare writes the checksums into the text of its release: one line `<file>: <SHA-256>` for each file.
fn cloudflare(data: &[u8]) -> Result<Installer, String> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
        body: String,
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        size: u64,
        browser_download_url: String,
    }
    let release: Release = json(data)?;
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == CLOUDFLARE_FILE)
        .ok_or_else(|| format!("there is no file `{CLOUDFLARE_FILE}`"))?;
    let checksum = release
        .body
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find_map(|(file, checksum)| (file.trim() == CLOUDFLARE_FILE).then_some(checksum.trim()))
        .ok_or_else(|| format!("there is no checksum for `{CLOUDFLARE_FILE}`"))?;
    installer(
        &release.tag_name,
        &asset.browser_download_url,
        "https://github.com/cloudflare/cloudflared/releases/download/",
        checksum,
        asset.size,
    )
}

/// Reads the version and the name of the newest installer.
fn tailscale_file(list: &[u8]) -> Result<(String, String), String> {
    #[derive(Deserialize)]
    struct List {
        #[serde(rename = "MSIsVersion")]
        version: String,
        #[serde(rename = "MSIs")]
        files: Files,
    }
    #[derive(Deserialize)]
    struct Files {
        amd64: String,
    }
    let list: List = json(list)?;
    let expected = format!("tailscale-setup-{}-amd64.msi", version_text(&list.version)?);
    if list.files.amd64 == expected {
        Ok((list.version, expected))
    } else {
        Err(format!("the name of the installer is not `{expected}`"))
    }
}

fn tailscale(version: &str, file: &str, checksum: &[u8]) -> Result<Installer, String> {
    let checksum = str::from_utf8(checksum).map_err(|error| error.to_string())?;
    // The server does not give the size.
    installer(
        version,
        &format!("{TAILSCALE_FILES}{file}"),
        TAILSCALE_FILES,
        checksum.trim(),
        MAX_INSTALLER_BYTES,
    )
}

/// Microsoft supplies no list. The checksum is from <https://github.com/microsoft/winget-pkgs>.
fn xna() -> Result<Installer, String> {
    let directory = "https://download.microsoft.com/download/\
                     5/3/A/53A804C8-EC78-43CD-A0F0-2FB4D45603D3/";
    installer(
        "4.0.30901.0",
        &format!("{directory}xnafx40_redist.msi"),
        directory,
        "2b03c130c4bb5f106b9619bea8150201f7e982709cfe9a0cc8bde75ff0a83b27",
        7_059_456,
    )
}

/// Examines the data of an installer.
///
/// `location` is the start of all addresses of this publisher.
/// Thus, changed data cannot select a file of a different person on the same host.
fn installer(
    version: &str,
    url: &str,
    location: &str,
    checksum: &str,
    bytes: u64,
) -> Result<Installer, String> {
    let path = url
        .strip_prefix(location)
        .filter(|path| !path.split('/').any(|part| matches!(part, "" | "." | "..")))
        .ok_or_else(|| format!("the address of the installer does not start with `{location}`"))?;
    let file_name = path.rsplit('/').next().unwrap_or(path);
    let is_permitted =
        |character: char| character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-');
    if file_name.strip_suffix(".msi").is_none()
        || file_name.starts_with('.')
        || !file_name.chars().all(is_permitted)
    {
        return Err("the name of the installer is not permitted".to_owned());
    }
    if bytes > MAX_INSTALLER_BYTES {
        return Err("the installer is too large".to_owned());
    }
    Ok(Installer {
        version: version_text(version)?.to_owned(),
        file_name: file_name.to_owned(),
        download: Download {
            url: url.to_owned(),
            checksum: Checksum::sha256(checksum).map_err(|error| error.to_string())?,
            max_bytes: bytes,
        },
    })
}

/// Examines a version that the user sees. It comes from the internet or from a different program.
pub(crate) fn version_text(text: &str) -> Result<&str, String> {
    let is_permitted = |character: char| {
        character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '+' | ':')
    };
    if (1..=40).contains(&text.len()) && text.chars().all(is_permitted) {
        Ok(text)
    } else {
        Err("the version contains characters that are not permitted".to_owned())
    }
}

fn json<T: DeserializeOwned>(data: &[u8]) -> Result<T, String> {
    serde_json::from_slice(data).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const HASH: &str = "914d00e351269a6f252cc12d938a7c1ce57352e856f7170f13a60145f5914fc6";
    const JAVA: &str = "https://github.com/adoptium/temurin25-binaries/releases/download/\
                        jdk-25.0.5.1%2B2/OpenJDK25U-jre_x64_windows_hotspot_25.0.5.1_2.msi";
    const CLOUDFLARED: &str = "https://github.com/cloudflare/cloudflared/releases/download/\
                               2026.12.2/cloudflared-windows-amd64.msi";

    fn adoptium_data() -> Value {
        json!([{
            "binary": { "installer": { "checksum": HASH, "link": JAVA, "size": 42_803_200 }, "os": "windows" },
            "vendor": "eclipse",
            "version": { "major": 25, "openjdk_version": "25.0.5.1+2-LTS" },
        }])
    }

    fn cloudflare_data() -> Value {
        json!({
            "tag_name": "2026.12.2",
            "body": format!(
                "Changes\n### SHA256 Checksums:\n```\ncloudflared-windows-amd64.exe: {}\n\
                 cloudflared-windows-amd64.msi: {HASH}\n```",
                "0".repeat(64),
            ),
            "assets": [
                { "name": "cloudflared-windows-amd64.exe", "size": 1, "browser_download_url": "x" },
                { "name": "cloudflared-windows-amd64.msi", "size": 20_026_880, "browser_download_url": CLOUDFLARED },
            ],
        })
    }

    fn tailscale_data() -> Value {
        json!({
            "Exes": ["tailscale-setup-1.106.6.exe"],
            "MSIs": { "amd64": "tailscale-setup-1.106.6-amd64.msi", "x86": "tailscale-setup-1.106.6-x86.msi" },
            "MSIsVersion": "1.106.6",
        })
    }

    #[test]
    fn reads_the_data_of_each_publisher() {
        let checksum = Checksum::sha256(HASH).unwrap();
        let java = adoptium(25, adoptium_data().to_string().as_bytes()).unwrap();
        assert_eq!(java.version, "25.0.5.1+2-LTS");
        assert_eq!(
            java.file_name,
            "OpenJDK25U-jre_x64_windows_hotspot_25.0.5.1_2.msi"
        );
        let expected = Download {
            url: JAVA.to_owned(),
            checksum,
            max_bytes: 42_803_200,
        };
        assert_eq!(java.download, expected);

        let cloudflared = cloudflare(cloudflare_data().to_string().as_bytes()).unwrap();
        assert_eq!(cloudflared.version, "2026.12.2");
        let expected = Download {
            url: CLOUDFLARED.to_owned(),
            checksum,
            max_bytes: 20_026_880,
        };
        assert_eq!(cloudflared.download, expected);

        let (version, file) = tailscale_file(tailscale_data().to_string().as_bytes()).unwrap();
        let tailscale = tailscale(&version, &file, format!("{HASH}\n").as_bytes()).unwrap();
        assert_eq!(tailscale.version, "1.106.6");
        assert_eq!(tailscale.file_name, "tailscale-setup-1.106.6-amd64.msi");
        assert_eq!(
            tailscale.download.url,
            "https://pkgs.tailscale.com/stable/tailscale-setup-1.106.6-amd64.msi"
        );
        assert_eq!(tailscale.download.checksum, checksum);

        assert_eq!(xna().unwrap().file_name, "xnafx40_redist.msi");
    }

    /// Each change must stop the installation.
    #[test]
    fn rejects_incorrect_data() {
        let changed = |mut data: Value, pointer: &str, value: Value| {
            *data.pointer_mut(pointer).unwrap() = value;
            data.to_string()
        };
        let other = JAVA.replace("adoptium", "attacker");
        let traversal = JAVA.replace("OpenJDK25U", "../../../../attacker/x/OpenJDK25U");
        for (pointer, value) in [
            ("", json!([])),
            ("", json!({})),
            ("/0/version/major", json!(26)),
            ("/0/version/openjdk_version", json!("25\u{1b}[2J")),
            ("/0/version/openjdk_version", json!("")),
            ("/0/binary/installer", Value::Null),
            ("/0/binary/installer/checksum", json!("")),
            ("/0/binary/installer/checksum", json!(HASH[1..])),
            ("/0/binary/installer/size", json!(500_000_001)),
            ("/0/binary/installer/link", json!(other)),
            ("/0/binary/installer/link", json!(traversal)),
            (
                "/0/binary/installer/link",
                json!(JAVA.replace("https", "http")),
            ),
            (
                "/0/binary/installer/link",
                json!(JAVA.replace(".msi", ".exe")),
            ),
            ("/0/binary/installer/link", json!(format!("{JAVA}?x=.msi"))),
            (
                "/0/binary/installer/link",
                json!(JAVA.replace("jre_", "jre\\")),
            ),
        ] {
            let data = changed(adoptium_data(), pointer, value);
            assert!(adoptium(25, data.as_bytes()).is_err(), "{data}");
        }

        for (pointer, value) in [
            ("/assets", json!([])),
            ("/body", json!("")),
            (
                "/body",
                json!(format!("cloudflared-windows-amd64.exe: {HASH}")),
            ),
            ("/body", json!("cloudflared-windows-amd64.msi: unknown")),
            ("/assets/1/browser_download_url", json!(JAVA)),
        ] {
            let data = changed(cloudflare_data(), pointer, value);
            assert!(cloudflare(data.as_bytes()).is_err(), "{data}");
        }

        for (pointer, value) in [
            ("/MSIsVersion", json!("1.106.5")),
            ("/MSIsVersion", json!("../x")),
            (
                "/MSIs/amd64",
                json!("../unstable/tailscale-setup-1.106.6-amd64.msi"),
            ),
            ("/MSIs", json!({})),
        ] {
            let data = changed(tailscale_data(), pointer, value);
            assert!(tailscale_file(data.as_bytes()).is_err(), "{data}");
        }
        for checksum in [&b""[..], b"\xff", b"<html></html>"] {
            assert!(tailscale("1.106.6", "tailscale-setup-1.106.6-amd64.msi", checksum).is_err());
        }
    }
}
