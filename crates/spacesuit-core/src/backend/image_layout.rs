//! Immutable image facts captured before normal Kubernetes realization.
use super::ContainerImage;
use crate::host_control::HostControlError;
use serde::{Deserialize, Serialize};

const EXCLUDED: &[&str] = &["dev", "proc", "sys", "tmp", "run", "spacesuit", "seed"];

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ImageRootLayout {
    image: ContainerImage,
    roots: Vec<String>,
}

impl ImageRootLayout {
    pub fn new(image: ContainerImage, roots: Vec<String>) -> Result<Self, HostControlError> {
        let layout = Self { image, roots };
        layout.validate_for(&layout.image)?;
        Ok(layout)
    }

    /// Native inspection reports actual top-level directories, including runtime
    /// mounts. Only the declared persistent roots belong in the saved layout.
    pub fn from_image_directories(
        image: ContainerImage,
        mut roots: Vec<String>,
    ) -> Result<Self, HostControlError> {
        roots.retain(|root| !EXCLUDED.contains(&root.as_str()));
        roots.sort();
        Self::new(image, roots)
    }

    pub fn roots(&self) -> &[String] {
        &self.roots
    }

    pub fn validate_for(&self, image: &ContainerImage) -> Result<(), HostControlError> {
        ContainerImage::new(self.image.as_str())?;
        if &self.image != image
            || self.roots.is_empty()
            || self.roots.len() > 32
            || ["home", "opt", "workspace"]
                .iter()
                .any(|required| !self.roots.iter().any(|root| root == required))
            || self.roots.windows(2).any(|pair| pair[0] >= pair[1])
            || self.roots.iter().any(|root| {
                root.is_empty()
                    || root.len() > 64
                    || !root.as_bytes()[0].is_ascii_alphanumeric()
                    || !root
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
                    || EXCLUDED.contains(&root.as_str())
            })
        {
            return Err(HostControlError::invalid(
                "image root layout is invalid or belongs to another image",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::configuration::Digest;

    #[test]
    fn captured_layout_is_bounded_and_bound_to_the_selected_image() {
        let image = ContainerImage::new(format!(
            "registry.example.test/image@{}",
            Digest::of_text("image")
        ))
        .unwrap();
        let roots = ["workspace", "dev", "opt", "custom", "home", "proc"]
            .map(String::from)
            .to_vec();
        let layout = ImageRootLayout::from_image_directories(image.clone(), roots).unwrap();
        assert_eq!(layout.roots(), ["custom", "home", "opt", "workspace"]);
        let other = ContainerImage::new(Digest::of_text("other").as_str()).unwrap();
        assert!(layout.validate_for(&other).is_err());
        for invalid in ["../escape", "", "seed", "home", "a/b"] {
            let mut roots = layout.roots().to_vec();
            roots.push(invalid.into());
            roots.sort();
            assert!(ImageRootLayout::new(image.clone(), roots).is_err());
        }
        let schema: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../spec/system/interfaces/backend-kubernetes/schema.json"
        ))
        .unwrap();
        let roots_schema = &schema["$defs"]["ImageRootLayout"]["properties"]["roots"];
        let maximum_name = roots_schema["items"]["maxLength"].as_u64().unwrap() as usize;
        for length in [maximum_name - 1, maximum_name, maximum_name + 1] {
            let mut roots = vec![
                "a".repeat(length),
                "home".into(),
                "opt".into(),
                "workspace".into(),
            ];
            roots.sort();
            assert_eq!(
                ImageRootLayout::new(image.clone(), roots).is_ok(),
                length <= maximum_name
            );
        }
        let maximum_roots = roots_schema["maxItems"].as_u64().unwrap() as usize;
        for count in [maximum_roots - 1, maximum_roots, maximum_roots + 1] {
            let mut roots = vec!["home".into(), "opt".into(), "workspace".into()];
            roots.extend((3..count).map(|index| format!("directory-{index}")));
            roots.sort();
            assert_eq!(
                ImageRootLayout::new(image.clone(), roots).is_ok(),
                count <= maximum_roots
            );
        }
    }
}
