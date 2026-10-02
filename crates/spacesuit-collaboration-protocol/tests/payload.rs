//! TC-SEC-RADIO-005: validate the executable-data boundary before materialization.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use spacesuit_collaboration_protocol::{digest, payload::*};

fn bundle() -> Bundle {
    let mut targets = Vec::new();
    let mut files = Vec::new();
    for (architecture, machine) in [
        (Architecture::X86_64, 62_u16),
        (Architecture::Aarch64, 183_u16),
    ] {
        let mut artifacts = Vec::new();
        for (name, mode) in [
            (WORKER_NAME, 0o500),
            (COMMAND_NAME, 0o555),
            (SKILL_NAME, 0o444),
        ] {
            let bytes = if name == SKILL_NAME {
                b"Bounded communication instructions".to_vec()
            } else {
                let mut elf = vec![0; 120];
                elf[..6].copy_from_slice(b"\x7fELF\x02\x01");
                elf[16..18].copy_from_slice(&2_u16.to_le_bytes());
                elf[18..20].copy_from_slice(&machine.to_le_bytes());
                elf[32..40].copy_from_slice(&64_u64.to_le_bytes());
                elf[54..56].copy_from_slice(&56_u16.to_le_bytes());
                elf[56..58].copy_from_slice(&1_u16.to_le_bytes());
                elf[64..68].copy_from_slice(&1_u32.to_le_bytes());
                elf
            };
            artifacts.push(Artifact {
                name: name.into(),
                mode,
                sha256: digest(&bytes),
                bytes: bytes.len() as u64,
            });
            files.push(File {
                architecture,
                name: name.into(),
                data: STANDARD.encode(&bytes),
            });
        }
        targets.push(Target {
            architecture,
            artifacts,
        });
    }
    Bundle {
        manifest: Manifest {
            version: 1,
            release_version: env!("CARGO_PKG_VERSION").into(),
            targets,
        },
        files,
    }
}

#[test]
fn fixed_inventory_rejects_unowned_paths_duplicates_wrong_modes_and_changed_bytes() {
    let original = bundle();
    original.validate().unwrap();
    for change in 0..5 {
        let mut changed = original.clone();
        match change {
            0 => changed.files[0].name = "../worker".into(),
            1 => changed.manifest.targets[1].architecture = Architecture::X86_64,
            2 => changed.manifest.targets[0].artifacts[0].mode = 0o777,
            3 => changed.files[0].data = STANDARD.encode(b"changed"),
            4 => changed.manifest.release_version = "different-release".into(),
            _ => unreachable!(),
        }
        assert!(changed.validate().is_err());
    }
}

#[test]
fn digest_match_cannot_hide_a_wrong_machine_dynamic_loader_or_invalid_header() {
    for change in 0..3 {
        let mut changed = bundle();
        let mut bytes = STANDARD.decode(&changed.files[0].data).unwrap();
        match change {
            0 => bytes[18..20].copy_from_slice(&183_u16.to_le_bytes()),
            1 => bytes[64..68].copy_from_slice(&3_u32.to_le_bytes()),
            2 => bytes[32..40].copy_from_slice(&u64::MAX.to_le_bytes()),
            _ => unreachable!(),
        }
        changed.files[0].data = STANDARD.encode(&bytes);
        changed.manifest.targets[0].artifacts[0].sha256 = digest(&bytes);
        assert!(changed.validate().is_err());
    }
}
