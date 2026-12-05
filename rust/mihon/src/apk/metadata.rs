//! Mihon/Tachiyomi extension metadata extraction from APK files

use anyhow::{bail, Context, Result};
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

use super::manifest::BinaryXmlParser;

/// Extension API versions accepted by mihon/tsundoku, mirroring
/// `ExtensionLoader.SUPPORTED_LIB_VERSIONS` (an exact set, not a range).
pub(crate) const SUPPORTED_LIB_VERSIONS: [f64; 2] = [1.4, 1.6];

/// Metadata extracted from a Mihon/Tachiyomi extension APK
#[derive(Debug, Clone)]
pub struct MihonExtensionMetadata {
    /// Package name (e.g., "eu.kanade.tachiyomi.extension.all.batoto")
    pub package: String,

    /// Version string (e.g., "1.4.60")
    pub version_name: String,

    /// Version code (e.g., 60)
    ///
    /// Android `versionCode` is a signed integer in the manifest, so this is
    /// `i32` to match the JNI/bridge DTO (`ExtensionMetadataDto.version_code`)
    /// and avoid a `u32`/`i32` mismatch between the two code paths.
    pub version_code: i32,

    /// Display label (e.g., "Tachiyomi: Bato.to")
    pub label: String,

    /// Entry point class (e.g., ".BatoToFactory" or full class name)
    pub entry_class: String,

    /// NSFW flag from meta-data
    pub nsfw: bool,

    /// Library version for compatibility checking
    pub lib_version: Option<f64>,
}

impl MihonExtensionMetadata {
    /// Parse metadata from an APK file
    pub fn from_apk(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path).context("Failed to open APK file")?;

        let mut archive = ZipArchive::new(file).context("Failed to read APK as ZIP")?;

        // Extract AndroidManifest.xml
        let mut manifest_entry = archive
            .by_name("AndroidManifest.xml")
            .context("AndroidManifest.xml not found in APK")?;

        const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;
        let mut manifest_data = Vec::new();
        (&mut manifest_entry)
            .take(MAX_MANIFEST_BYTES + 1)
            .read_to_end(&mut manifest_data)
            .context("Failed to read AndroidManifest.xml")?;
        if manifest_data.len() as u64 > MAX_MANIFEST_BYTES {
            bail!("AndroidManifest.xml exceeds {MAX_MANIFEST_BYTES} bytes");
        }

        // Parse binary XML
        let mut parser = BinaryXmlParser::new();
        let doc = parser
            .parse(&manifest_data)
            .context("Failed to parse AndroidManifest.xml")?;

        let root = doc
            .root
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Empty manifest"))?;

        if root.name != "manifest" {
            bail!("Expected manifest root element, got: {}", root.name);
        }

        // Extract package info
        let package = root
            .attributes
            .get("package")
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Missing package attribute"))?;

        let version_code = root
            .attributes
            .get("versionCode")
            .map(|s| s.parse::<i32>().unwrap_or(0))
            .unwrap_or(0);

        let version_name = root
            .attributes
            .get("versionName")
            .cloned()
            .unwrap_or_else(|| version_code.to_string());

        // Find application element
        let app_elements: Vec<_> = root
            .children
            .iter()
            .filter(|c| c.name == "application")
            .collect();

        let app = app_elements
            .first()
            .ok_or_else(|| anyhow::anyhow!("No application element found"))?;

        let label = app
            .attributes
            .get("label")
            .cloned()
            .unwrap_or_else(|| package.clone());

        // Extract meta-data. Anime extensions (Aniyomi) use the
        // `tachiyomi.animeextension.*` keys and novel (tsundoku) extensions use
        // the `tachiyomi.novelextension.*` keys instead of the manga
        // `tachiyomi.extension.*` keys, so we check all three namespaces.
        let mut entry_class = String::new();
        let mut nsfw = false;
        let mut lib_version = None;

        for child in &app.children {
            if child.name == "meta-data" {
                let name = child
                    .attributes
                    .get("name")
                    .map(|s| s.as_str())
                    .unwrap_or("");
                let value = child
                    .attributes
                    .get("value")
                    .map(|s| s.as_str())
                    .unwrap_or("");

                match name {
                    "tachiyomi.extension.class"
                    | "tachiyomi.animeextension.class"
                    | "tachiyomi.novelextension.class" => {
                        entry_class = if value.starts_with('.') {
                            format!("{}{}", package, value)
                        } else {
                            value.to_string()
                        };
                    }
                    "tachiyomi.extension.nsfw"
                    | "tachiyomi.animeextension.nsfw"
                    | "tachiyomi.novelextension.nsfw" => {
                        nsfw = value == "1" || value == "true";
                    }
                    "tachiyomix.extensionLib" => {
                        lib_version = value.parse().ok().filter(|v: &f64| *v != 0.0);
                    }
                    _ => {}
                }
            }
        }

        // Mihon falls back to the version name's `major.minor` prefix. Anime
        // extensions number themselves "14.10", so anything outside 1.x is
        // treated as unknown rather than incompatible.
        let lib_version = lib_version
            .or_else(|| {
                version_name
                    .rsplit_once('.')
                    .and_then(|(major_minor, _)| major_minor.parse().ok())
            })
            .filter(|v| (1.0..2.0).contains(v));

        if entry_class.is_empty() {
            bail!(
                "Missing tachiyomi.extension.class / animeextension.class / novelextension.class \
                 meta-data"
            );
        }

        Ok(Self {
            package,
            version_name,
            version_code,
            label,
            entry_class,
            nsfw,
            lib_version,
        })
    }

    /// Validate extension is compatible with our runtime
    pub fn is_compatible(&self) -> bool {
        match self.lib_version {
            Some(v) => SUPPORTED_LIB_VERSIONS.contains(&v),
            None => true, // Assume compatible if not specified
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore] // TODO: Fix binary XML parser - Kotlin-based parsing works, this is for future native support
    fn test_metadata_extraction() {
        // This test requires the test.apk file
        let apk_path = std::path::Path::new("testdata/test.apk");
        if apk_path.exists() {
            let metadata = MihonExtensionMetadata::from_apk(apk_path).unwrap();
            println!("Package: {}", metadata.package);
            println!(
                "Version: {} ({})",
                metadata.version_name, metadata.version_code
            );
            println!("Label: {}", metadata.label);
            println!("Entry class: {}", metadata.entry_class);
            println!("NSFW: {}", metadata.nsfw);
            println!("Lib version: {:?}", metadata.lib_version);
            println!("Compatible: {}", metadata.is_compatible());
        }
    }
}
