//! Apple's software update catalog: finding the full installer
//! (`InstallAssistant.pkg`, macOS 11 and later) of a macOS release.

use plist::Value;

use super::model::MacOsVersion;
use crate::error::AppError;

/// Public release catalog. It lists the full installers of every release from
/// High Sierra to Tahoe.
pub const CATALOG_URL: &str = "https://swscan.apple.com/content/catalogs/others/index-26-15-14-13-12-10.16-10.15-10.14-10.13-10.12-10.11-10.10-10.9-mountainlion-lion-snowleopard-leopard.merged-1.sucatalog";

const PACKAGE_NAME: &str = "InstallAssistant.pkg";
/// Mac Pro 2019, supported by macOS 10.15 to 26: a distribution that names it
/// installs on Intel Macs. Apple also publishes builds for new Apple Silicon
/// Macs only.
const INTEL_IDS: [&str; 2] = ["J160AP", "Mac-27AD2F918AE68F61"];

/// Releases that Apple ships as one `InstallAssistant.pkg`.
pub fn has_full_installer(version: MacOsVersion) -> bool {
    version >= MacOsVersion::BigSur
}

/// A catalog product with an `InstallAssistant.pkg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogProduct {
    pub id: String,
    pub package_url: String,
    pub package_size: u64,
    /// Chunklist of the package.
    pub integrity_url: String,
    pub distribution_url: String,
}

/// What a product's distribution file says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Distribution {
    pub title: String,
    /// "15.7.3"
    pub version: String,
    pub build: String,
    pub supports_intel: bool,
}

/// The catalog mixes `http` and `https` links to the same servers.
fn https(url: &str) -> String {
    match url.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    }
}

pub fn parse_catalog(bytes: &[u8]) -> Result<Vec<CatalogProduct>, AppError> {
    let bad = |why: String| AppError::new("APPLE_BAD_RESPONSE", format!("Apple's software catalog cannot be read: {why}"));
    let catalog = Value::from_reader(std::io::Cursor::new(bytes)).map_err(|e| bad(e.to_string()))?;
    let products = catalog
        .as_dictionary()
        .and_then(|d| d.get("Products"))
        .and_then(Value::as_dictionary)
        .ok_or_else(|| bad("it has no products".into()))?;
    Ok(products.iter().filter_map(|(id, product)| parse_product(id, product)).collect())
}

fn parse_product(id: &str, product: &Value) -> Option<CatalogProduct> {
    let product = product.as_dictionary()?;
    let text = |dict: &plist::Dictionary, key: &str| dict.get(key).and_then(Value::as_string).map(str::to_string);
    let package = product
        .get("Packages")?
        .as_array()?
        .iter()
        .filter_map(Value::as_dictionary)
        .find(|p| text(p, "URL").is_some_and(|url| url.rsplit('/').next() == Some(PACKAGE_NAME)))?;
    let distributions = product.get("Distributions")?.as_dictionary()?;
    let distribution = text(distributions, "English").or_else(|| text(distributions, "en"))?;
    Some(CatalogProduct {
        id: id.to_string(),
        package_url: https(&text(package, "URL")?),
        package_size: package.get("Size")?.as_unsigned_integer()?,
        integrity_url: https(&text(package, "IntegrityDataURL")?),
        distribution_url: https(&distribution),
    })
}

/// `<key>KEY</key> … <string>value</string>`
fn dist_value(text: &str, key: &str) -> Option<String> {
    let after = text.split_once(&format!("<key>{key}</key>"))?.1;
    let value = after.split_once("<string>")?.1.split_once("</string>")?.0.trim();
    (!value.is_empty()).then(|| value.to_string())
}

pub fn parse_distribution(text: &str) -> Option<Distribution> {
    let version = dist_value(text, "macOSProductVersion").or_else(|| dist_value(text, "VERSION"))?;
    let build = dist_value(text, "macOSProductBuildVersion").or_else(|| dist_value(text, "BUILD"))?;
    let title = text
        .split_once("<title>")
        .and_then(|(_, rest)| rest.split_once("</title>"))
        .map(|(title, _)| title.trim().to_string())
        .unwrap_or_default();
    let lower = text.to_ascii_lowercase();
    let supports_intel = INTEL_IDS.iter().any(|id| lower.contains(&id.to_ascii_lowercase()));
    Some(Distribution { title, version, build, supports_intel })
}

/// Sort key of "15.7.3".
fn version_key(version: &str) -> Vec<u32> {
    version.split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

/// The newest final build of `version` that installs on Intel Macs.
pub fn newest(found: Vec<(CatalogProduct, Distribution)>, version: MacOsVersion) -> Option<(CatalogProduct, Distribution)> {
    found
        .into_iter()
        .filter(|(_, d)| d.supports_intel && d.version.split('.').next() == Some(version.id()))
        .filter(|(_, d)| !d.title.to_ascii_lowercase().contains("beta"))
        .max_by_key(|(product, d)| (version_key(&d.version), d.build.len(), d.build.clone(), product.id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dist(title: &str, version: &str, build: &str, ids: &str) -> String {
        format!(
            "<installer-gui-script><title>{title}</title><auxinfo><dict><key>BUILD</key>\n<string>{build}</string>\n\
             <key>VERSION</key><string>{version}</string></dict></auxinfo><script>var supportedDeviceIDs = [{ids}];</script></installer-gui-script>"
        )
    }

    fn product(id: &str) -> CatalogProduct {
        CatalogProduct {
            id: id.into(),
            package_url: "https://swcdn.apple.com/x/InstallAssistant.pkg".into(),
            package_size: 1,
            integrity_url: String::new(),
            distribution_url: String::new(),
        }
    }

    #[test]
    fn catalog_products_need_a_full_installer_with_integrity_data() {
        let catalog = br#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>Products</key><dict>
          <key>093-1</key><dict>
            <key>Packages</key><array>
              <dict><key>URL</key><string>http://swcdn.apple.com/a/MajorOSInfo.pkg</string><key>Size</key><integer>9</integer></dict>
              <dict><key>URL</key><string>http://swcdn.apple.com/a/InstallAssistant.pkg</string><key>Size</key><integer>15000000000</integer>
                <key>IntegrityDataURL</key><string>https://swcdn.apple.com/a/InstallAssistant.pkg.integrityDataV1</string></dict>
            </array>
            <key>Distributions</key><dict><key>English</key><string>https://swdist.apple.com/a/093-1.English.dist</string></dict>
          </dict>
          <key>001-2</key><dict><key>Packages</key><array>
              <dict><key>URL</key><string>http://swcdn.apple.com/b/Safari.pkg</string><key>Size</key><integer>9</integer></dict></array>
            <key>Distributions</key><dict><key>English</key><string>https://swdist.apple.com/b.dist</string></dict></dict>
        </dict></dict></plist>"#;
        let products = parse_catalog(catalog).unwrap();
        assert_eq!(products.len(), 1);
        assert_eq!(products[0].package_url, "https://swcdn.apple.com/a/InstallAssistant.pkg");
        assert_eq!(products[0].package_size, 15_000_000_000);
        assert_eq!(parse_catalog(b"<html>").unwrap_err().code, "APPLE_BAD_RESPONSE");
    }

    #[test]
    fn newest_final_intel_build_wins() {
        let builds = [
            ("a", dist("macOS Sequoia", "15.9", "24G90", "'J160AP'")),
            ("b", dist("macOS Sequoia", "15.10", "24H20", "'J160AP','J274AP'")),
            ("silicon", dist("macOS Sequoia", "15.11", "24J1", "'J274AP'")),
            ("beta", dist("macOS Sequoia Beta", "15.12", "24K1", "'J160AP'")),
            ("other", dist("macOS Tahoe", "26.2", "25C56", "'J160AP'")),
        ];
        let found: Vec<_> = builds.iter().map(|(id, text)| (product(id), parse_distribution(text).unwrap())).collect();
        let (chosen, info) = newest(found.clone(), MacOsVersion::Sequoia).unwrap();
        assert_eq!((chosen.id.as_str(), info.version.as_str(), info.build.as_str()), ("b", "15.10", "24H20"));
        assert!(newest(found, MacOsVersion::Sonoma).is_none());
    }

    #[test]
    fn distributions_without_a_version_are_ignored() {
        assert_eq!(parse_distribution("<installer-gui-script/>"), None);
    }
}
