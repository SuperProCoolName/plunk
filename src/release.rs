use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Read},
    time::Duration,
};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const REPO: &str = "SuperProCoolName/plunk";
const MAX_ZIP: usize = 64 * 1024 * 1024;
const MAX_EXE: usize = 32 * 1024 * 1024;
pub const GUI: &str = "plunk.exe";
pub const CLI: &str = "plunk-cli.exe";

#[derive(Clone)]
pub struct Release {
    pub version: String,
    digest: String,
    size: usize,
}

pub struct Binaries {
    pub gui: Vec<u8>,
    pub cli: Vec<u8>,
}

type Result<T> = std::result::Result<T, String>;

fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.');
    let mut numbers = [0; 3];
    for (number, part) in numbers.iter_mut().zip(parts.by_ref().take(3)) {
        *number = part.parse().ok()?;
    }
    let [major, minor, patch] = numbers;
    (text == format!("{major}.{minor}.{patch}")).then_some(numbers)
}

fn asset_name(version: &str) -> String {
    format!("Plunk-{version}-Windows-x64.zip")
}

fn read_release(value: &Value, current: [u32; 3]) -> Result<Option<Release>> {
    let tag = value["tag_name"]
        .as_str()
        .and_then(|tag| tag.strip_prefix('v'))
        .ok_or("GitHub returned an unexpected Plunk version.")?;
    let latest = version(tag).ok_or("GitHub returned an unexpected Plunk version.")?;
    if latest <= current {
        return Ok(None);
    }
    let name = asset_name(tag);
    let asset = value["assets"]
        .as_array()
        .and_then(|assets| assets.iter().find(|asset| asset["name"] == name))
        .ok_or("The latest release has no Windows x64 ZIP.")?;
    let digest = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("GitHub did not provide a SHA-256 checksum for the update.")?;
    let size = asset["size"]
        .as_u64()
        .filter(|size| (1..=MAX_ZIP as u64).contains(size))
        .ok_or("The update ZIP has an unexpected size.")?;
    Ok(Some(Release {
        version: tag.into(),
        digest: digest.to_ascii_lowercase(),
        size: size as usize,
    }))
}

fn get(url: &str, limit: usize, timeout: Duration) -> Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_global(Some(timeout))
        .user_agent(concat!("Plunk/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .call()
        .map_err(|error| format!("Could not reach GitHub. {error}"))?;
    response
        .body_mut()
        .with_config()
        .limit(limit as u64)
        .read_to_vec()
        .map_err(|error| format!("Could not read the GitHub response. {error}"))
}

pub fn check() -> Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let bytes = get(&url, 1024 * 1024, Duration::from_secs(20))?;
    let release = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let current = version(env!("CARGO_PKG_VERSION")).ok_or("Plunk has an unexpected version.")?;
    read_release(&release, current)
}

impl Release {
    pub fn download(&self) -> Result<Binaries> {
        let name = asset_name(&self.version);
        let url = format!(
            "https://github.com/{REPO}/releases/download/v{}/{name}",
            self.version
        );
        let bytes = get(&url, self.size + 1, Duration::from_secs(90))?;
        self.unpack(&bytes)
    }

    fn unpack(&self, bytes: &[u8]) -> Result<Binaries> {
        if bytes.len() != self.size || format!("{:x}", Sha256::digest(bytes)) != self.digest {
            return Err("The update ZIP failed verification. Check for updates again.".into());
        }
        let mut zip =
            zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
        let mut executable = |name| -> Result<Vec<u8>> {
            let file = zip
                .by_name(&format!("Plunk/{name}"))
                .map_err(|error| error.to_string())?;
            let size = file.size();
            if !file.is_file() || size > MAX_EXE as u64 {
                return Err(format!("The update contains an invalid {name}."));
            }
            let mut data = Vec::new();
            file.take(size + 1)
                .read_to_end(&mut data)
                .map_err(|error| error.to_string())?;
            if data.len() as u64 != size || !data.starts_with(b"MZ") {
                return Err(format!("The update contains an invalid {name}."));
            }
            Ok(data)
        };
        Ok(Binaries {
            gui: executable(GUI)?,
            cli: executable(CLI)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    #[test]
    fn checks_stable_versions_and_requires_package_digest() {
        let mut release = json!({"tag_name": "v0.1.10", "assets": [{
            "name": "Plunk-0.1.10-Windows-x64.zip", "digest": format!("sha256:{}", "a".repeat(64)),
            "size": 15
        }]});
        let update = read_release(&release, [0, 1, 9]).unwrap().unwrap();
        assert_eq!(update.version, "0.1.10");
        assert!(update.unpack(b"corrupted bytes").is_err());
        assert!(read_release(&release, [0, 1, 10]).unwrap().is_none());
        release["assets"][0]["digest"] = Value::Null;
        assert!(read_release(&release, [0, 1, 9]).is_err());
        release["tag_name"] = json!("v0.1.10-rc.1");
        assert!(read_release(&release, [0, 1, 9]).is_err());
    }

    #[test]
    fn unpacks_only_the_two_binaries_from_the_windows_release() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in [
            ("Plunk/plunk.exe", &b"MZ gui"[..]),
            ("Plunk/plunk-cli.exe", &b"MZ cli"[..]),
            ("Plunk/setup-tools.ps1", &b"setup"[..]),
        ] {
            zip.start_file(
                name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            zip.write_all(data).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let release = Release {
            version: "0.1.9".to_string(),
            digest: format!("{:x}", Sha256::digest(&bytes)),
            size: bytes.len(),
        };
        let binaries = release.unpack(&bytes).unwrap();
        assert_eq!(binaries.gui, b"MZ gui");
        assert_eq!(binaries.cli, b"MZ cli");
    }
}
