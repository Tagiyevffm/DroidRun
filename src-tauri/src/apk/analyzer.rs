use super::arsc::Resources;
use super::axml::{self, Attribute, Event, Value};
use crate::models::{ApkInfo, CompatibilityReport, PermissionInfo, SignatureInfo};
use anyhow::{bail, Context, Result};
use base64::Engine;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

const RUNTIME_API: u32 = 35;
const DEVICE_ABIS: [&str; 2] = ["x86_64", "x86"];
const MAX_MANIFEST_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RESOURCES_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ICON_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Default)]
struct ManifestInfo {
    package_name: String,
    version_name: String,
    version_code: i64,
    min_sdk: u32,
    target_sdk: u32,
    compile_sdk: u32,
    label: Option<Label>,
    icon_ref: Option<u32>,
    permissions: Vec<String>,
    main_activity: Option<String>,
    debuggable: bool,
    uses_cleartext: Option<bool>,
}

#[derive(Debug)]
enum Label {
    Literal(String),
    Resource(u32),
}

#[derive(Default)]
pub struct ApkAnalyzer;

impl ApkAnalyzer {
    pub fn analyze(&self, path: &Path) -> Result<ApkInfo> {
        if !path.is_file() {
            bail!("APK file not found: {}", path.display());
        }
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        if !extension.eq_ignore_ascii_case("apk") {
            bail!("Only .apk files are supported");
        }
        let metadata = std::fs::metadata(path)?;
        let mut archive = ZipArchive::new(File::open(path)?)
            .with_context(|| format!("{} is not a valid APK/ZIP archive", path.display()))?;

        let manifest = read_zip_file(&mut archive, "AndroidManifest.xml", MAX_MANIFEST_BYTES)
            .context("APK does not contain AndroidManifest.xml")?;
        let events = axml::parse_manifest(&manifest)
            .context("Could not decode the binary AndroidManifest.xml")?;
        let manifest_info = parse_manifest_events(&events)?;
        if manifest_info.package_name.trim().is_empty() {
            bail!("The APK manifest has no package name");
        }

        let resources = read_zip_file(&mut archive, "resources.arsc", MAX_RESOURCES_BYTES)
            .ok()
            .and_then(|data| super::arsc::parse_resources(&data).ok());

        let app_name = resolve_label(&manifest_info, resources.as_ref())
            .unwrap_or_else(|| manifest_info.package_name.clone());
        let icon_data_url = resolve_icon(&mut archive, &manifest_info, resources.as_ref())
            .and_then(|(bytes, mime)| encode_icon(&bytes, &mime));
        let native_abis = collect_abis(&mut archive);
        let signature = detect_signatures(path, &mut archive).unwrap_or_else(|_| SignatureInfo {
            status: "Could not inspect signatures".to_string(),
            ..Default::default()
        });
        let permissions = manifest_info
            .permissions
            .iter()
            .map(|name| permission_info(name))
            .collect::<Vec<_>>();
        let compatibility = compatibility_for(&native_abis, manifest_info.min_sdk);
        let mut warnings = Vec::new();
        if signature.v1 || signature.v2 || signature.v3 {
            warnings.push(
                "APK signature blocks were detected. Android verifies the signature during installation; DroidRun does not."
                    .to_string(),
            );
        } else {
            warnings.push("No APK signing block was detected. Android will reject this package unless it is signed at install time.".to_string());
        }
        if manifest_info.debuggable {
            warnings.push(
                "This APK is debuggable. Debuggable apps expose additional runtime risk."
                    .to_string(),
            );
        }
        let risky = permissions.iter().filter(|p| p.dangerous).count();
        if risky > 0 {
            warnings.push(format!(
                "{risky} dangerous or special permission(s) requested. They are not granted automatically; Android will ask inside the app runtime."
            ));
        }
        if permissions
            .iter()
            .any(|p| p.name == "android.permission.INTERNET")
        {
            warnings.push(
                "This app requests network access. Use Runtime → Network isolation to run offline."
                    .to_string(),
            );
        }
        if metadata.len() > 250 * 1024 * 1024 {
            warnings.push(
                "This is a very large APK; installation and first launch may take several minutes."
                    .to_string(),
            );
        }
        if manifest_info.min_sdk > RUNTIME_API {
            warnings.push(format!(
                "Requires Android API {} but the runtime provides API {}.",
                manifest_info.min_sdk, RUNTIME_API
            ));
        }
        if manifest_info.uses_cleartext == Some(true) {
            warnings.push("The app permits cleartext HTTP traffic.".to_string());
        }

        Ok(ApkInfo {
            path: path
                .canonicalize()
                .unwrap_or_else(|_| path.to_path_buf())
                .display()
                .to_string(),
            file_name: path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("app.apk")
                .to_string(),
            app_name,
            package_name: manifest_info.package_name,
            version_name: if manifest_info.version_name.is_empty() {
                "Unknown".to_string()
            } else {
                manifest_info.version_name
            },
            version_code: manifest_info.version_code,
            min_sdk: manifest_info.min_sdk,
            target_sdk: manifest_info.target_sdk.max(manifest_info.min_sdk),
            compile_sdk: manifest_info.compile_sdk,
            size_bytes: metadata.len(),
            native_abis,
            permissions,
            main_activity: manifest_info.main_activity,
            icon_data_url,
            signature,
            compatibility,
            warnings,
            analyzed_at: chrono::Utc::now().to_rfc3339(),
        })
    }

    /// Extract the best raster launcher icon as PNG/WebP bytes, if one exists.
    pub fn extract_icon(&self, path: &Path) -> Result<Option<(Vec<u8>, String)>> {
        let mut archive = ZipArchive::new(File::open(path)?)?;
        let manifest = read_zip_file(&mut archive, "AndroidManifest.xml", MAX_MANIFEST_BYTES)?;
        let events = axml::parse_manifest(&manifest)?;
        let info = parse_manifest_events(&events)?;
        let resources = read_zip_file(&mut archive, "resources.arsc", MAX_RESOURCES_BYTES)
            .ok()
            .and_then(|data| super::arsc::parse_resources(&data).ok());
        Ok(resolve_icon(&mut archive, &info, resources.as_ref()))
    }
}

fn read_zip_file(archive: &mut ZipArchive<File>, name: &str, max_bytes: u64) -> Result<Vec<u8>> {
    let file = archive
        .by_name(name)
        .with_context(|| format!("missing {name}"))?;
    if file.size() > max_bytes {
        bail!("{name} is unexpectedly large");
    }
    let mut output = Vec::with_capacity(file.size().min(16 * 1024 * 1024) as usize);
    file.take(max_bytes + 1)
        .read_to_end(&mut output)
        .with_context(|| format!("could not read {name}"))?;
    if output.len() as u64 > max_bytes {
        bail!("{name} exceeded the size limit");
    }
    Ok(output)
}

fn attr<'a>(attrs: &'a [Attribute], name: &str) -> Option<&'a Attribute> {
    attrs.iter().find(|attribute| attribute.name == name)
}

fn attr_string(attrs: &[Attribute], name: &str) -> Option<String> {
    let value = &attr(attrs, name)?.value;
    match value {
        Value::String(text) => Some(text.clone()),
        _ => None,
    }
}

fn attr_u32(attrs: &[Attribute], name: &str) -> Option<u32> {
    let attribute = attr(attrs, name)?;
    match attribute.value {
        Value::Int(value) => u32::try_from(value).ok(),
        Value::Reference(_) => None,
        _ => None,
    }
}

fn attr_bool(attrs: &[Attribute], name: &str) -> Option<bool> {
    match attr(attrs, name)?.value {
        Value::Boolean(value) => Some(value),
        Value::Int(value) => Some(value != 0),
        _ => None,
    }
}

fn attr_reference(attrs: &[Attribute], name: &str) -> Option<u32> {
    match attr(attrs, name)?.value {
        Value::Reference(id) => Some(id),
        _ => None,
    }
}

fn normalize_component(package: &str, activity: &str) -> String {
    if activity.starts_with('.') {
        format!("{package}{activity}")
    } else if !activity.contains('.') {
        format!("{package}.{activity}")
    } else {
        activity.to_string()
    }
}

fn parse_manifest_events(events: &[Event]) -> Result<ManifestInfo> {
    let mut info = ManifestInfo {
        min_sdk: 1,
        target_sdk: 1,
        ..Default::default()
    };
    let mut current_activity: Option<String> = None;
    let mut filter_action_main = false;
    let mut filter_category_launcher = false;
    let mut saw_manifest = false;

    for event in events {
        match event {
            Event::Start { name, attributes } => match name.as_str() {
                "manifest" => {
                    saw_manifest = true;
                    info.package_name = attr_string(attributes, "package").unwrap_or_default();
                    info.version_code = attr(attributes, "versionCode")
                        .and_then(|a| match a.value {
                            Value::Int(v) => Some(v),
                            _ => None,
                        })
                        .unwrap_or(0);
                    info.version_name = attr_string(attributes, "versionName")
                        .or_else(|| {
                            attr(attributes, "versionName").and_then(|a| a.raw_value.clone())
                        })
                        .unwrap_or_default();
                    info.compile_sdk = attr_u32(attributes, "compileSdkVersion")
                        .or_else(|| attr_u32(attributes, "platformBuildVersionCode"))
                        .unwrap_or(0);
                }
                "uses-sdk" => {
                    if let Some(value) = attr(attributes, "minSdkVersion") {
                        info.min_sdk = match &value.value {
                            Value::Int(v) if *v > 0 => *v as u32,
                            _ => info.min_sdk,
                        };
                    }
                    if let Some(value) = attr(attributes, "targetSdkVersion") {
                        info.target_sdk = match &value.value {
                            Value::Int(v) if *v > 0 => *v as u32,
                            _ => info.target_sdk,
                        };
                    }
                }
                "uses-permission" | "uses-permission-sdk-23" => {
                    if let Some(permission) = attr_string(attributes, "name") {
                        if !info.permissions.contains(&permission) {
                            info.permissions.push(permission);
                        }
                    }
                }
                "application" => {
                    if let Some(value) = attr(attributes, "label") {
                        info.label = match &value.value {
                            Value::String(text)
                                if !text.starts_with('@') && !text.starts_with("res/") =>
                            {
                                Some(Label::Literal(text.clone()))
                            }
                            Value::Reference(id) => Some(Label::Resource(*id)),
                            _ => value
                                .raw_value
                                .as_ref()
                                .map(|text| Label::Literal(text.clone())),
                        };
                    }
                    info.icon_ref = attr_reference(attributes, "icon").or_else(|| {
                        match attr(attributes, "icon").map(|a| &a.value) {
                            Some(Value::Reference(id)) => Some(*id),
                            _ => None,
                        }
                    });
                    info.debuggable = attr_bool(attributes, "debuggable").unwrap_or(false);
                    info.uses_cleartext = attr_bool(attributes, "usesCleartextTraffic");
                }
                "activity" | "activity-alias" => {
                    if let Some(activity_name) = attr_string(attributes, "name") {
                        current_activity =
                            Some(normalize_component(&info.package_name, &activity_name));
                        filter_action_main = false;
                        filter_category_launcher = false;
                    }
                }
                "intent-filter" => {
                    filter_action_main = false;
                    filter_category_launcher = false;
                }
                "action" => {
                    if attr_string(attributes, "name").as_deref()
                        == Some("android.intent.action.MAIN")
                    {
                        filter_action_main = true;
                    }
                }
                "category" => {
                    if attr_string(attributes, "name").as_deref()
                        == Some("android.intent.category.LAUNCHER")
                    {
                        filter_category_launcher = true;
                    }
                }
                _ => {}
            },
            Event::End { name } => {
                if name == "intent-filter"
                    && filter_action_main
                    && filter_category_launcher
                    && current_activity.is_some()
                    && info.main_activity.is_none()
                {
                    info.main_activity = current_activity.clone();
                }
                if name == "activity" || name == "activity-alias" {
                    current_activity = None;
                    filter_action_main = false;
                    filter_category_launcher = false;
                }
            }
        }
    }
    if !saw_manifest {
        bail!("The binary manifest contains no <manifest> element");
    }
    if info.target_sdk == 0 {
        info.target_sdk = info.min_sdk;
    }
    if info.compile_sdk == 0 {
        info.compile_sdk = info.target_sdk.max(info.min_sdk);
    }
    Ok(info)
}

fn resolve_label(info: &ManifestInfo, resources: Option<&Resources>) -> Option<String> {
    match info.label.as_ref()? {
        Label::Literal(text) if !text.is_empty() => Some(text.clone()),
        Label::Literal(_) => None,
        Label::Resource(id) => resources.and_then(|table| table.string(*id)),
    }
}

fn resolve_icon(
    archive: &mut ZipArchive<File>,
    info: &ManifestInfo,
    resources: Option<&Resources>,
) -> Option<(Vec<u8>, String)> {
    let icon_ref = info.icon_ref?;
    let path = resources?.icon_path(icon_ref)?;
    let file = archive.by_name(&path).ok()?;
    if file.size() > MAX_ICON_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_ICON_BYTES).read_to_end(&mut bytes).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let mime = detect_image_mime(&bytes).unwrap_or_else(|| mime_for_path(&path).to_string());
    Some((bytes, mime))
}

fn detect_image_mime(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png".to_string())
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg".to_string())
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp".to_string())
    } else {
        None
    }
}

fn mime_for_path(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else {
        "image/png"
    }
}

fn encode_icon(bytes: &[u8], mime: &str) -> Option<String> {
    if bytes.len() > MAX_ICON_BYTES as usize {
        return None;
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

fn collect_abis(archive: &mut ZipArchive<File>) -> Vec<String> {
    let mut set = BTreeSet::new();
    for i in 0..archive.len() {
        let Ok(file) = archive.by_index(i) else {
            continue;
        };
        let name = file.name().to_string();
        let mut parts = name.split('/');
        if parts.next() != Some("lib") {
            continue;
        }
        if let Some(abi) = parts.next() {
            if matches!(
                abi,
                "arm64-v8a" | "armeabi-v7a" | "armeabi" | "x86" | "x86_64" | "riscv64"
            ) {
                if parts.next().is_some() {
                    set.insert(abi.to_string());
                }
            }
        }
    }
    let order = [
        "arm64-v8a",
        "armeabi-v7a",
        "armeabi",
        "x86_64",
        "x86",
        "riscv64",
    ];
    let mut values = set.into_iter().collect::<Vec<_>>();
    values.sort_by_key(|abi| order.iter().position(|item| item == abi).unwrap_or(99));
    values
}

fn compatibility_for(abis: &[String], min_sdk: u32) -> CompatibilityReport {
    let mut reasons = Vec::new();
    let supports_x86_64 = abis.iter().any(|abi| abi == "x86_64");
    let supports_x86 = abis.iter().any(|abi| abi == "x86");
    let has_native = !abis.is_empty();
    let supported_abi = !has_native || supports_x86_64 || supports_x86;
    let min_sdk_ok = min_sdk <= RUNTIME_API;
    let mut status = "compatible";
    if !has_native {
        reasons.push(
            "No native libraries: the APK is architecture-independent (DEX only).".to_string(),
        );
    } else if supports_x86_64 {
        reasons.push("Contains x86_64 native libraries for the DroidRun runtime.".to_string());
    } else if supports_x86 {
        reasons.push(
            "Contains 32-bit x86 libraries. Some 64-bit-only Android images cannot load them."
                .to_string(),
        );
        status = "warning";
    } else {
        reasons.push(format!(
            "Only {} native libraries are present; the x86_64 runtime cannot load them.",
            abis.join(", ")
        ));
        status = "unsupported";
    }
    if !min_sdk_ok {
        reasons.push(format!(
            "Requires API {min_sdk}; DroidRun currently provides API {RUNTIME_API}."
        ));
        status = "unsupported";
    }
    if status != "unsupported" {
        reasons.push("Android 15 / API 35 runtime, 2 GB emulated RAM by default.".to_string());
    }
    CompatibilityReport {
        status: status.to_string(),
        reasons,
        device_abis: DEVICE_ABIS.iter().map(|v| v.to_string()).collect(),
        supported_abi,
        min_sdk_ok,
    }
}

fn pretty_permission(name: &str) -> String {
    let short = name.rsplit('.').next().unwrap_or(name);
    short
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str().to_lowercase()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn permission_info(name: &str) -> PermissionInfo {
    const DANGEROUS: &[(&str, &str)] = &[
        ("android.permission.CAMERA", "Camera"),
        ("android.permission.RECORD_AUDIO", "Microphone"),
        ("android.permission.READ_CONTACTS", "Contacts"),
        ("android.permission.WRITE_CONTACTS", "Contacts"),
        ("android.permission.GET_ACCOUNTS", "Accounts"),
        ("android.permission.READ_SMS", "SMS"),
        ("android.permission.SEND_SMS", "SMS"),
        ("android.permission.RECEIVE_SMS", "SMS"),
        ("android.permission.READ_CALL_LOG", "Call log"),
        ("android.permission.WRITE_CALL_LOG", "Call log"),
        ("android.permission.CALL_PHONE", "Phone calls"),
        ("android.permission.READ_PHONE_STATE", "Phone state"),
        ("android.permission.READ_PHONE_NUMBERS", "Phone numbers"),
        (
            "android.permission.ACCESS_FINE_LOCATION",
            "Precise location",
        ),
        (
            "android.permission.ACCESS_COARSE_LOCATION",
            "Approximate location",
        ),
        (
            "android.permission.ACCESS_BACKGROUND_LOCATION",
            "Background location",
        ),
        ("android.permission.BODY_SENSORS", "Body sensors"),
        (
            "android.permission.ACTIVITY_RECOGNITION",
            "Activity recognition",
        ),
        (
            "android.permission.READ_EXTERNAL_STORAGE",
            "Files and media",
        ),
        (
            "android.permission.WRITE_EXTERNAL_STORAGE",
            "Files and media",
        ),
        ("android.permission.READ_MEDIA_IMAGES", "Photos"),
        ("android.permission.READ_MEDIA_VIDEO", "Videos"),
        ("android.permission.READ_MEDIA_AUDIO", "Audio files"),
        ("android.permission.POST_NOTIFICATIONS", "Notifications"),
        (
            "android.permission.SYSTEM_ALERT_WINDOW",
            "Display over other apps",
        ),
        (
            "android.permission.REQUEST_INSTALL_PACKAGES",
            "Install packages",
        ),
        (
            "android.permission.QUERY_ALL_PACKAGES",
            "Query installed apps",
        ),
        (
            "android.permission.MANAGE_EXTERNAL_STORAGE",
            "All files access",
        ),
        (
            "android.permission.ACCESS_FINE_LOCATION",
            "Precise location",
        ),
        ("android.permission.NEARBY_WIFI_DEVICES", "Nearby Wi-Fi"),
        ("android.permission.BLUETOOTH_SCAN", "Nearby devices"),
        ("android.permission.BLUETOOTH_CONNECT", "Bluetooth"),
    ];
    let found = DANGEROUS.iter().find(|(permission, _)| *permission == name);
    let dangerous = found.is_some()
        || name == "android.permission.SYSTEM_ALERT_WINDOW"
        || name == "android.permission.REQUEST_INSTALL_PACKAGES"
        || name == "android.permission.MANAGE_EXTERNAL_STORAGE";
    let label = found
        .map(|(_, label)| label.to_string())
        .unwrap_or_else(|| pretty_permission(name));
    let description = if name == "android.permission.INTERNET" {
        "Allows network access. DroidRun can optionally put the whole runtime in offline mode."
            .to_string()
    } else if dangerous {
        "Potentially sensitive. Android will not grant this automatically.".to_string()
    } else {
        "Normal Android permission.".to_string()
    };
    PermissionInfo {
        name: name.to_string(),
        label,
        dangerous,
        description,
    }
}

fn detect_signatures(path: &Path, archive: &mut ZipArchive<File>) -> Result<SignatureInfo> {
    let mut v1 = false;
    let mut signers = Vec::new();
    for i in 0..archive.len() {
        let Ok(file) = archive.by_index(i) else {
            continue;
        };
        let name = file.name().to_string();
        let upper = name.to_ascii_uppercase();
        if upper.starts_with("META-INF/")
            && (upper.ends_with(".RSA") || upper.ends_with(".DSA") || upper.ends_with(".EC"))
        {
            v1 = true;
            signers.push(
                name.rsplit('/')
                    .next()
                    .unwrap_or(&name)
                    .trim_end_matches(".RSA")
                    .trim_end_matches(".DSA")
                    .trim_end_matches(".EC")
                    .to_string(),
            );
        }
    }
    let (v2, v3) = detect_apk_signing_block(path).unwrap_or((false, false));
    let status = if v3 || v2 {
        if v3 {
            "APK Signing Block v2/v3 detected (not cryptographically verified by DroidRun)"
        } else {
            "APK Signing Block v2 detected (not cryptographically verified by DroidRun)"
        }
        .to_string()
    } else if v1 {
        "v1 (JAR) signature files detected (not cryptographically verified by DroidRun)".to_string()
    } else {
        "No supported signature block detected".to_string()
    };
    Ok(SignatureInfo {
        v1,
        v2,
        v3,
        signers,
        status,
    })
}

fn detect_apk_signing_block(path: &Path) -> Result<(bool, bool)> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    if size < 32 {
        return Ok((false, false));
    }
    let tail_len = size.min(65_557 + 22) as usize;
    file.seek(SeekFrom::Start(size - tail_len as u64))?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail)?;
    let mut eocd = None;
    for i in (0..tail.len().saturating_sub(21)).rev() {
        if tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06] {
            let comment_len = u16::from_le_bytes([tail[i + 20], tail[i + 21]]) as usize;
            if i + 22 + comment_len <= tail.len() {
                eocd = Some(i);
                break;
            }
        }
    }
    let Some(eocd_pos) = eocd else {
        return Ok((false, false));
    };
    let cd_offset = u32::from_le_bytes(
        tail[eocd_pos + 16..eocd_pos + 20]
            .try_into()
            .context("bad central directory offset")?,
    ) as u64;
    if cd_offset < 32 || cd_offset > size {
        return Ok((false, false));
    }
    file.seek(SeekFrom::Start(cd_offset - 24))?;
    let mut footer = [0u8; 24];
    file.read_exact(&mut footer)?;
    if &footer[8..24] != b"APK Sig Block 42" {
        return Ok((false, false));
    }
    let block_size = u64::from_le_bytes(footer[0..8].try_into().unwrap());
    let total = block_size.saturating_add(8);
    if total < 32 || total > cd_offset || total > 64 * 1024 * 1024 {
        return Ok((false, false));
    }
    file.seek(SeekFrom::Start(cd_offset - total))?;
    let mut block = vec![0u8; total as usize];
    file.read_exact(&mut block)?;
    let pairs_end = total.saturating_sub(24) as usize;
    let mut pos = 8usize;
    let mut v2 = false;
    let mut v3 = false;
    while pos + 12 <= pairs_end {
        let pair_len = u64::from_le_bytes(block[pos..pos + 8].try_into().unwrap()) as usize;
        if pair_len < 4 || pos + 8 + pair_len > pairs_end {
            break;
        }
        let id = u32::from_le_bytes(block[pos + 8..pos + 12].try_into().unwrap());
        match id {
            0x7109_871a => v2 = true,
            0xf053_68c0 | 0x1b93_ad61 => v3 = true,
            _ => {}
        }
        pos += 8 + pair_len;
    }
    Ok((v2, v3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_are_classified() {
        assert!(permission_info("android.permission.CAMERA").dangerous);
        assert!(!permission_info("android.permission.INTERNET").dangerous);
        assert_eq!(permission_info("android.permission.READ_SMS").label, "SMS");
    }

    #[test]
    fn abi_compatibility_is_explicit() {
        let arm = compatibility_for(&["arm64-v8a".to_string()], 23);
        assert_eq!(arm.status, "unsupported");
        let x86 = compatibility_for(&["x86_64".to_string()], 23);
        assert_eq!(x86.status, "compatible");
        let dex = compatibility_for(&[], 23);
        assert_eq!(dex.status, "compatible");
        let too_new = compatibility_for(&[], 40);
        assert_eq!(too_new.status, "unsupported");
    }

    #[test]
    fn activity_names_are_normalized() {
        assert_eq!(
            normalize_component("com.example.app", ".Main"),
            "com.example.app.Main"
        );
        assert_eq!(
            normalize_component("com.example.app", "Main"),
            "com.example.app.Main"
        );
        assert_eq!(
            normalize_component("com.example.app", "x.y.Main"),
            "x.y.Main"
        );
    }

    #[test]
    fn image_magic_is_detected() {
        assert_eq!(
            detect_image_mime(&[0x89, b'P', b'N', b'G', 13, 10, 26, 10]),
            Some("image/png".to_string())
        );
    }

    #[test]
    fn apk_analyzer_requires_apk_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("thing.txt");
        std::fs::write(&path, b"nope").unwrap();
        assert!(ApkAnalyzer.analyze(&path).is_err());
    }
}
