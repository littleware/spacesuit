//! Registration-only inspection through the qualified native Docker connection.
use super::unique_id;
use spacesuit_core::{
    backend::{ContainerImage, ImageRootLayout},
    host_control::HostControlError,
    operations::TargetArchitecture,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
};
use std::time::Duration;

pub(crate) fn inspect_image_root_layout(
    image: &ContainerImage,
    architecture: TargetArchitecture,
) -> Result<ImageRootLayout, HostControlError> {
    let name = unique_id("spacesuit-image-layout")?;
    inspect(image, architecture, name.as_str(), docker)
}

fn docker(arguments: &[String], timeout: Duration) -> Result<Vec<u8>, HostControlError> {
    let mut command = NativeCommand::new("docker")?.args(arguments);
    for key in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "HOME",
        "APPDATA",
        "LOCALAPPDATA",
        "DOCKER_CONFIG",
        "DOCKER_CONTEXT",
        "DOCKER_HOST",
        "DOCKER_TLS_VERIFY",
        "DOCKER_CERT_PATH",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command = command.env(key, value);
        }
    }
    let output = command
        .run_supervised(
            None,
            SupervisionLimits::new(4096, 64 * 1024, timeout)?,
            CancellationToken::default(),
        )
        .map_err(|_| unavailable())?;
    if output.termination != SupervisedTermination::Natural
        || output.process != (NativeProcessTermination::Exit { exit_code: 0 })
    {
        return Err(unavailable());
    }
    Ok(output.stdout)
}

fn unavailable() -> HostControlError {
    HostControlError::backend_rejected(
        "normal Kubernetes image layout inspection failed during registration",
    )
}

fn container_id(bytes: &[u8]) -> Result<String, HostControlError> {
    let value = std::str::from_utf8(bytes)
        .map_err(|_| unavailable())?
        .trim();
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(unavailable());
    }
    Ok(value.to_owned())
}

fn inspect(
    image: &ContainerImage,
    architecture: TargetArchitecture,
    name: &str,
    mut run: impl FnMut(&[String], Duration) -> Result<Vec<u8>, HostControlError>,
) -> Result<ImageRootLayout, HostControlError> {
    let arguments = [
        "create",
        "--pull=missing",
        &format!("--platform=linux/{}", architecture.as_str()),
        "--name",
        name,
        "--label",
        &format!("spacesuit.image-layout={name}"),
        "--user=1000:1000",
        "--network=none",
        "--read-only",
        "--cap-drop=ALL",
        "--security-opt=no-new-privileges",
        "--pids-limit=32",
        "--memory=128m",
        "--cpus=1",
        "--entrypoint=/usr/bin/find",
        image.as_str(),
        "/",
        "-mindepth",
        "1",
        "-maxdepth",
        "1",
        "-type",
        "d",
        "-printf",
        "%f\\0",
    ]
    .map(String::from);
    let created = run(&arguments, Duration::from_secs(600)).and_then(|bytes| container_id(&bytes));
    let id = match created {
        Ok(id) => id,
        Err(original) => {
            // A timed-out create may have completed in the daemon. Resolve only
            // our random name and require the exact label/image before cleanup.
            let format = r#"[{{json .Id}},{{json (index .Config.Labels "spacesuit.image-layout")}},{{json .Config.Image}}]"#;
            let observed = run(
                &[
                    "container".into(),
                    "inspect".into(),
                    "--format".into(),
                    format.into(),
                    name.into(),
                ],
                Duration::from_secs(30),
            );
            if let Ok(bytes) = observed {
                let [id, owner, selected]: [String; 3] =
                    serde_json::from_slice(&bytes).map_err(|_| unavailable())?;
                let id = container_id(id.as_bytes())?;
                if owner != name || selected != image.as_str() {
                    return Err(unavailable());
                }
                run(
                    &["rm".into(), "--force".into(), "--volumes".into(), id],
                    Duration::from_secs(30),
                )?;
            }
            return Err(original);
        }
    };
    let result = run(
        &["start".into(), "--attach".into(), id.clone()],
        Duration::from_secs(30),
    )
    .and_then(|bytes| {
        if !bytes.ends_with(&[0]) {
            return Err(unavailable());
        }
        let roots = bytes[..bytes.len() - 1]
            .split(|byte| *byte == 0)
            .map(|root| String::from_utf8(root.to_vec()).map_err(|_| unavailable()))
            .collect::<Result<Vec<_>, _>>()?;
        ImageRootLayout::from_image_directories(image.clone(), roots)
    });
    run(
        &["rm".into(), "--force".into(), "--volumes".into(), id],
        Duration::from_secs(30),
    )
    .map_err(|_| {
        HostControlError::backend_rejected("image layout inspection container cleanup failed")
    })?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacesuit_core::configuration::Digest;

    #[test]
    fn registration_inspects_only_the_selected_image_and_cleans_failed_inspection() {
        let image = ContainerImage::new(format!(
            "registry.example.test/image@{}",
            Digest::of_text("image")
        ))
        .unwrap();
        for (architecture, fail) in [
            (TargetArchitecture::Arm64, false),
            (TargetArchitecture::Arm64, true),
            (TargetArchitecture::Amd64, false),
            (TargetArchitecture::Amd64, true),
        ] {
            let mut calls = Vec::new();
            let id = "a".repeat(64);
            let result = inspect(&image, architecture, "owned-probe", |arguments, _| {
                calls.push(arguments.to_vec());
                match arguments[0].as_str() {
                    "create" => Ok(id.as_bytes().to_vec()),
                    "start" if fail => Err(unavailable()),
                    "start" => Ok(b"workspace\0home\0opt\0custom\0dev\0".to_vec()),
                    "rm" => Ok(Vec::new()),
                    _ => panic!("unexpected command"),
                }
            });
            assert_eq!(result.is_err(), fail);
            for required in [
                &format!("--platform=linux/{}", architecture.as_str()),
                "--user=1000:1000",
                "--network=none",
                "--read-only",
                "--cap-drop=ALL",
                "--security-opt=no-new-privileges",
                image.as_str(),
            ] {
                assert!(calls[0].iter().any(|argument| argument == required));
            }
            assert_eq!(
                calls.last().unwrap(),
                &["rm", "--force", "--volumes", id.as_str()]
            );
            if let Ok(layout) = result {
                assert_eq!(layout.roots(), ["custom", "home", "opt", "workspace"]);
            }
        }
    }
}
