//! K24 subset: private imported Controller artifacts preserve one registered
//! environment and useful same-thread work across upgrade and compatible rollback.
//! Signed/public delivery, Hub upgrades and incompatible-state refusal remain
//! separate acceptance assertions; this fixture does not qualify them.
use super::*;
use spacesuit_core::{
    backend::{RuntimeProvider, RuntimeResources},
    configuration::Digest,
};
use spacesuit_provider_kubernetes::KubernetesRuntimeProvider;

#[test]
#[ignore = "requires idle local k3d, distinct imported Controller pins, public CLI and selected signed-in Codex authentication"]
fn registered_model_work_continues_through_controller_upgrade_and_rollback() {
    let original_image = ImagePin::new(setting("SPACESUIT_K8S_CONTROLLER_IMAGE")).unwrap();
    let successor = ImagePin::new(setting("SPACESUIT_K8S_UPGRADE_CONTROLLER_IMAGE")).unwrap();
    assert_ne!(
        original_image, successor,
        "upgrade requires a distinct artifact"
    );
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-system-upgrade").unwrap();
    let project = Id::new("wp026-system-upgrade-selection").unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), false);
        let registration = fixture.runtime.bind_project(project.clone());
        fixture.store.write_project_runtime(&registration).unwrap();
        register_model_project(&fixture, &project, "default-allow", None);
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                project.as_str(),
                "--format",
                "json",
            ],
            true,
        );
        exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; sudo apk add --no-cache python3; printf '%s\n' 'def total(values):' '    return sum(values[:-1])' > /workspace/total.py; printf '%s' \"$1\" > /workspace/test_total.py; git -C /workspace add total.py test_total.py; git -C /workspace -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture",
                "create-fixture",
                TEST_SOURCE,
            ],
            true,
        );
        exec(&project, &["python3", "-m", "unittest", "-v"], false);
        let thread = model_command(
            &project,
            None,
            "Fix total.py so total returns the sum of all supplied values. Keep the change minimal, do not edit test_total.py, and run python3 -m unittest -v.",
        );
        let tests_digest = Digest::of_text(TEST_SOURCE);
        let verify = |assertions: &str| {
            exec(
                &project,
                &[
                    "python3",
                    "-c",
                    "import hashlib,pathlib,sys,unittest; assert hashlib.sha256(pathlib.Path('test_total.py').read_bytes()).hexdigest() == sys.argv[1]; assert unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.discover('.')).wasSuccessful(); exec(sys.argv[2]); print(hashlib.sha256(pathlib.Path('total.py').read_bytes()).hexdigest())",
                    &tests_digest.as_str()[7..],
                    assertions,
                ],
                true,
            )
        };
        let mut previous_assertions = "pass";
        let mut previous_code = verify(previous_assertions);
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(
                project.as_str(),
                &Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        let identity = || {
            let administration =
                crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
            let current = update::connection(&administration, &project, &environment);
            let mut provider = KubernetesRuntimeProvider::new(
                fixture.client.clone(),
                administration.deployment().clone(),
            )
            .unwrap();
            let lifetime = provider
                .process_lifetime(&current.resources, &current.process)
                .unwrap();
            let physical = current
                .resources
                .physical()
                .expect("observed healthy environment");
            assert!(current.process.running && current.resources.application_ready());
            json!({
                "resources": current.resources.identity_fingerprint().unwrap(),
                "pod": physical.pod_uid, "container": physical.container_id,
                "restarts": physical.restart_count, "process": current.process,
                "lifetime": lifetime, "runtime": current.runtime,
                "generation": current.environment_generation,
            })
        };
        let before = identity();
        let before_claims = claims(&fixture.deployment);
        assert!(!before_claims.is_empty());
        eprintln!("Controller upgrade: initial public model edit passed independent tests");

        for (stage, image, prompt, assertions) in [
            (
                "upgrade",
                successor,
                "Extend total.py with an optional keyword-only start argument defaulting to zero, added to the total. Do not edit test_total.py. Run the existing tests and check total([2, 3], start=7) == 12.",
                "from total import total; assert total([2,3], start=7)==12; assert total([], start=4)==4",
            ),
            (
                "rollback",
                original_image,
                "Extend total.py with an optional keyword-only factor argument defaulting to one. Return start plus factor times the sum of values. Keep the change minimal, preserve test_total.py, and run python3 -m unittest -v. Also verify total([2,3], start=7, factor=2) == 17.",
                "from total import total; assert total([2,3], start=7,factor=2)==17; assert total([],start=4,factor=3)==4; assert total([2,3],start=7)==12",
            ),
        ] {
            // Reuse installation setup's Controller replacement, preserving
            // the original registration, environment image and accepted plan.
            let mut state = load(&fixture.store, &name).unwrap().unwrap();
            assert!(state.ready && state.removal.is_none());
            let mut deployment = state.deployment.clone().unwrap();
            assert_ne!(deployment.images.controller, image);
            deployment.images.controller = image;
            state.ready = false;
            state.deployment = Some(deployment.clone());
            state.save(&fixture.store).unwrap();
            fixture
                .client
                .install_controller_workload(&deployment)
                .unwrap();
            fixture.client.start_controller(&deployment).unwrap();
            wait_ready(&fixture.client, &deployment).unwrap();
            state.ready = true;
            state.save(&fixture.store).unwrap();
            assert_eq!(
                identity(),
                before,
                "healthy identity changed during {stage}"
            );

            // Public exec ensures launch from the unchanged saved registration.
            assert_eq!(verify(previous_assertions), previous_code);
            assert!(
                model_command(&project, Some(&thread), prompt) == thread,
                "upstream thread changed during {stage}",
            );
            let changed_code = verify(assertions);
            assert_ne!(
                changed_code, previous_code,
                "model made no new edit after {stage}"
            );
            previous_code = changed_code;
            previous_assertions = assertions;
            assert_eq!(identity(), before, "healthy identity changed after {stage}");
            assert_eq!(claims(&deployment), before_claims);
            assert_eq!(
                fixture
                    .store
                    .read_runtime::<KubernetesTarget>(&name)
                    .unwrap(),
                Some(fixture.runtime.clone())
            );
            assert_eq!(
                fixture.store.read_project_runtime(&project).unwrap(),
                Some(registration.clone())
            );
            eprintln!(
                "Controller {stage}: public exec and same-thread model edit passed independent tests; healthy Pod, managed process, runtime and exact claims preserved"
            );
        }
    }));
    // Public uninstall runs after either success or panic, including a partial
    // image transition whose ready flag has not yet been restored.
    if load(&store, &name).unwrap().is_some() {
        assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
    }
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}
