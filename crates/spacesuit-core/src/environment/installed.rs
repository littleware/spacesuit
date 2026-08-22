use serde::Deserialize;

use crate::{
    configuration::Digest,
    host_control::{HostControlError, VerifiedImage},
};

use super::Platform;

const EMBEDDED_COMPATIBILITY_MANIFEST: Option<&str> =
    option_env!("SPACESUIT_IMAGE_COMPATIBILITY_MANIFEST");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InstalledImageCompatibilityManifest {
    contract_version: String,
    image_reference: String,
    image_digest: Digest,
    platforms: [Platform; 2],
    verification_evidence_digest: Digest,
    authenticity_binding: String,
}

/// Resolve the image identity embedded into an installed, signed Spacesuit
/// binary by the release build. Ordinary source builds contain no record and
/// fail closed.
pub fn installed_image() -> Result<VerifiedImage, HostControlError> {
    EMBEDDED_COMPATIBILITY_MANIFEST
        .ok_or_else(HostControlError::installed_image_unverified)
        .and_then(parse_installed_image_manifest)
}

fn parse_installed_image_manifest(value: &str) -> Result<VerifiedImage, HostControlError> {
    let manifest: InstalledImageCompatibilityManifest =
        serde_json::from_str(value).map_err(|_| HostControlError::installed_image_unverified())?;
    let mut platforms = manifest.platforms;
    platforms.sort();
    let valid = manifest.contract_version == "spacesuit.image-compatibility/v1"
        && manifest.authenticity_binding == "signed-installed-binary"
        && platforms == [Platform::LinuxAmd64, Platform::LinuxArm64]
        && !manifest.verification_evidence_digest.as_str().is_empty();
    if !valid {
        return Err(HostControlError::installed_image_unverified());
    }
    VerifiedImage::new(
        manifest.image_reference,
        manifest.image_digest.to_string(),
        true,
    )
}

#[cfg(test)]
mod tests {
    use crate::host_control::HostControlErrorCode;

    use super::parse_installed_image_manifest;

    #[test]
    fn strict_embedded_manifest_supplies_the_init_image_pair() {
        let valid = r#"{
            "contractVersion":"spacesuit.image-compatibility/v1",
            "imageReference":"ghcr.io/example/spacesuit",
            "imageDigest":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "platforms":["linux/arm64","linux/amd64"],
            "verificationEvidenceDigest":"sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "authenticityBinding":"signed-installed-binary"
        }"#;
        parse_installed_image_manifest(valid).unwrap();

        for invalid in [
            valid.replace("signed-installed-binary", "unsigned"),
            valid.replace("linux/arm64", "linux/amd64"),
            valid.replace("\n        }", ",\"unknown\":true\n        }"),
        ] {
            let error = parse_installed_image_manifest(&invalid).unwrap_err();
            assert_eq!(error.code, HostControlErrorCode::InitImageUnverified);
        }
    }
}
