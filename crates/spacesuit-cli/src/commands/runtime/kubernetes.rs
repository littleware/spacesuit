//! Native dispatch for the saved Kubernetes connection. Preparation and
//! lifecycle requests use the same Controller protocol as Docker.
use super::*;
use spacesuit_provider_kubernetes::{
    KubernetesResourceSet, KubernetesRuntimeProvider, KubernetesTarget,
};
use spacesuit_runtime::registration::NativeTarget;
use spacesuit_runtime::{
    ControllerAdminRequest, ControllerAdminResponse, KubernetesControllerAdministration,
};

pub(crate) fn for_configuration(
    configuration: &ConfigurationDocument,
) -> Result<Option<NamedRuntime<KubernetesTarget>>, CommandError> {
    Ok(select(selected_runtime(configuration)?))
}

pub(crate) fn selected_runtime(
    configuration: &ConfigurationDocument,
) -> Result<NamedRuntime<NativeTarget>, CommandError> {
    let store = OperationsStore::for_current_user()?;
    let saved = spacesuit_runtime::registration::registered_runtime::<NativeTarget>(
        &store,
        &Id::new(configuration.project_id())?,
    )?;
    let runtime = match saved {
        Some(runtime) => runtime,
        None => spacesuit_runtime::registration::resolve_runtime(
            &store,
            configuration.runtime_name(),
            |name| {
                let runtime = discover_local_runtime(name)?;
                Ok(NamedRuntime {
                    name: runtime.name,
                    runtime_id: runtime.runtime_id,
                    target: NativeTarget::Docker(runtime.target),
                })
            },
        )?,
    };
    Ok(runtime)
}

pub(crate) fn for_project(
    project: &Id,
) -> Result<Option<NamedRuntime<KubernetesTarget>>, CommandError> {
    Ok(registered_native_runtime(project)?.and_then(select))
}

pub(crate) fn resolve_configuration(
    configuration: ConfigurationDocument,
) -> Result<ConfigurationDocument, CommandError> {
    let Some(runtime) = for_configuration(&configuration)? else {
        return Ok(configuration);
    };
    let system = KubernetesControllerAdministration::for_runtime(&runtime)?;
    Ok(configuration.with_kubernetes_backend(
        &system
            .deployment()
            .backend_configuration()
            .map_err(HostControlError::from)?,
    )?)
}

fn select(runtime: NamedRuntime<NativeTarget>) -> Option<NamedRuntime<KubernetesTarget>> {
    match runtime.target {
        NativeTarget::Kubernetes(target) => Some(NamedRuntime {
            name: runtime.name,
            runtime_id: runtime.runtime_id,
            target,
        }),
        NativeTarget::Docker(_) => None,
    }
}

#[derive(Debug, clap::Args)]
pub(crate) struct SshProxyCommand {
    #[arg(long = "registered-project")]
    project: String,
    #[arg(long, default_value = "default")]
    session: String,
}

impl SshProxyCommand {
    pub(crate) fn run(self) -> Result<(), CommandError> {
        use spacesuit_core::backend::{RuntimeConnection, RuntimeTransportAccess};
        let project = Id::new(self.project)?;
        let instance = EnvironmentInstanceId::new(self.session)?;
        let environment = Id::new(derive_environment_id(project.as_str(), &instance)?)?;
        let runtime = for_project(&project)?.ok_or_else(|| {
            HostControlError::invalid("SSH proxy requires a registered Kubernetes project")
        })?;
        let system = KubernetesControllerAdministration::for_runtime(&runtime)?;
        let provider = provider(&system)?;
        let retained = super::super::foundation::saved_kubernetes_resources(&project, &instance)?;
        // The retained path authenticates the exact Pod UID, container boot and
        // open supervisor before forwarding. It needs no Controller or engine
        // observation and cannot admit a replacement or publish credentials.
        let mut stream = match retained.as_ref() {
            Some(resources) => provider
                .open_ssh_transport(resources, RuntimeTransportAccess::Retained)
                .map_err(HostControlError::from)?,
            None => {
                let current = connection(&system, &project, &environment)?;
                provider
                    .open_ssh_transport(&current.resources, RuntimeTransportAccess::New)
                    .map_err(HostControlError::from)?
            }
        };
        let mut input = stream
            .take_stdin()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let mut output = stream
            .take_stdout()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        // The command lifetime owns this input pump. Remote EOF must not wait
        // for another byte from OpenSSH; returning exits this finite process.
        std::thread::spawn(move || {
            let _ = copy_ssh_bytes(&mut std::io::stdin().lock(), &mut input);
        });
        let copied = copy_ssh_bytes(&mut output, &mut std::io::stdout().lock());
        let status = stream.try_wait();
        stream.terminate();
        copied.map_err(|_| HostControlError::backend_failure(false))?;
        match status.map_err(|_| HostControlError::backend_failure(false))? {
            Some(exit) if exit.exit_code != Some(0) => {
                Err(HostControlError::backend_failure(false).into())
            }
            _ => Ok(()),
        }
    }
}

fn copy_ssh_bytes(
    input: &mut dyn std::io::Read,
    output: &mut dyn std::io::Write,
) -> std::io::Result<()> {
    let mut buffer = [0; 16 * 1024];
    loop {
        let count = match input.read(&mut buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if count == 0 {
            return Ok(());
        }
        output.write_all(&buffer[..count])?;
        // Stdout is line buffered, but an SSH peer can wait for a binary frame
        // with no newline before sending its next response.
        output.flush()?;
    }
}

pub(crate) fn provider(
    system: &KubernetesControllerAdministration,
) -> Result<KubernetesRuntimeProvider, CommandError> {
    KubernetesRuntimeProvider::new(system.client().clone(), system.deployment().clone())
        .map_err(HostControlError::from)
        .map_err(Into::into)
}

pub(crate) fn open_exec(
    prepared: Option<super::super::foundation::PreparedProject>,
    project: &Id,
    runtime: &NamedRuntime<KubernetesTarget>,
    instance: &EnvironmentInstanceId,
    use_applied_config: bool,
    argv: &[String],
    cancellation: &spacesuit_core::process::CancellationToken,
) -> Result<impl spacesuit_core::process::SupervisedIo + use<>, CommandError> {
    use spacesuit_runtime::ExecInputSelection;
    let store = OperationsStore::for_current_user()?;
    let environment_set = store.wait_for_environment_set()?;
    let environment = Id::new(derive_environment_id(project.as_str(), instance)?)?;
    let public_key = if use_applied_config {
        None
    } else {
        let identity = super::super::foundation::prepare_desktop_identity(
            project.as_str(),
            instance,
            &environment,
        )?;
        Some(
            std::str::from_utf8(identity.public_key())
                .map_err(|_| HostControlError::provider_contract_mismatch())?
                .trim()
                .to_owned(),
        )
    };
    let identity = prepared
        .as_ref()
        .map(|project| DevContainerAttachIdentity::for_project_root(&project.canonical_root))
        .transpose()?;
    let selection = if use_applied_config {
        ExecInputSelection::Applied { identity }
    } else if let Some(prepared) = &prepared {
        let inputs = capture_current_inputs(&prepared.canonical_root, &prepared.configuration)?;
        ExecInputSelection::CurrentInputs {
            identity: identity.expect("local project identity was derived"),
            auto_update: prepared.configuration.project_registration_auto_update(),
            nonsecret_input_fingerprint: inputs.nonsecret_input_fingerprint,
            private_input_digest: inputs.private_input_digest,
        }
    } else {
        ExecInputSelection::Saved {}
    };
    let system = KubernetesControllerAdministration::for_runtime(runtime)?;
    let provider = provider(&system)?;
    if matches!(selection, ExecInputSelection::Saved {})
        && let Some(resources) =
            super::pending_workspace(&system, project, instance, runtime.target.fingerprint())?
    {
        if cancellation.is_cancelled() {
            return Err(HostControlError::process_cancelled().into());
        }
        return provider
            .spawn_tty_free_exec(&resources, argv)
            .map_err(HostControlError::from)
            .map_err(Into::into);
    }
    open_exec_on(
        &system,
        ControllerAdminRequest::OpenExec {
            runtime_id: runtime.runtime_id.clone(),
            project_id: project.clone(),
            environment_instance: instance.clone(),
            desktop_public_key: public_key.clone(),
            selection,
        },
        runtime.target.fingerprint(),
        |target| {
            if cancellation.is_cancelled() {
                return Err(HostControlError::process_cancelled().into());
            }
            provider
                .spawn_configured_exec(target, argv)
                .map_err(HostControlError::from)
                .map_err(Into::into)
        },
        |required| {
            let configuration = &prepared
                .as_ref()
                .expect("current inputs select a local project")
                .configuration;
            if !required && configuration.collaboration().enabled {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            super::super::radio::ensure_project_for_kubernetes(&system, configuration)?;
            if required {
                super::super::collaboration::configure(&system, configuration)?;
            }
            Ok(())
        },
        |reference| {
            if cancellation.is_cancelled() {
                return Err(HostControlError::process_cancelled().into());
            }
            let public_key = public_key.expect("applied selection cannot launch");
            let launched = if let (None, Some(prepared)) = (reference.as_ref(), prepared.as_ref()) {
                let initial_registration = store.read_project_runtime(project)?.is_none();
                prepare_and_launch(
                    &prepared.canonical_root,
                    prepared.configuration.clone(),
                    runtime,
                    instance.clone(),
                    false,
                    public_key,
                    true,
                    &store,
                    environment_set,
                    initial_registration,
                )?
                .0
                .ready()?
            } else {
                if let Some(prepared) = &prepared {
                    super::super::radio::ensure_project_for_kubernetes(
                        &system,
                        &prepared.configuration,
                    )?;
                }
                let launched = launch_registered_with_reference(
                    &system, project, instance, public_key, reference,
                )?;
                if let Some(prepared) = &prepared {
                    super::super::collaboration::configure(&system, &prepared.configuration)?;
                }
                launched
            };
            spacesuit_core::backend::AppServerRequest::new(
                launched.resources,
                launched.process.app_server_instance_id,
                launched.process.process_generation,
                launched.runtime.runtime_digest,
            )
            .map_err(Into::into)
        },
    )
}

pub(crate) fn launch(
    root: &Path,
    configuration: ConfigurationDocument,
    runtime: &NamedRuntime<KubernetesTarget>,
    instance: EnvironmentInstanceId,
    rebuild: bool,
    public_key: String,
    wait_for_services: bool,
) -> Result<
    (
        super::LaunchCompletion<KubernetesResourceSet>,
        KubernetesRuntimeProvider,
    ),
    CommandError,
> {
    let store = OperationsStore::for_current_user()?;
    let environment_set = store.wait_for_environment_set()?;
    let initial_registration = store
        .read_project_runtime(&Id::new(configuration.project_id())?)?
        .is_none();
    if !rebuild && !initial_registration {
        let system = KubernetesControllerAdministration::for_runtime(runtime)?;
        if let Some(environment) = launch_with_current_inputs(
            &system,
            root,
            &configuration,
            runtime,
            &instance,
            &public_key,
            wait_for_services,
            None,
            |configuration| {
                super::super::radio::ensure_project_for_kubernetes(&system, configuration)
            },
        )? {
            return Ok((environment, provider(&system)?));
        }
    }
    prepare_and_launch(
        root,
        configuration,
        runtime,
        instance,
        rebuild,
        public_key,
        wait_for_services,
        &store,
        environment_set,
        initial_registration,
    )
}

#[allow(clippy::too_many_arguments)] // Continue the existing launch under its native operation lock.
fn prepare_and_launch(
    root: &Path,
    configuration: ConfigurationDocument,
    runtime: &NamedRuntime<KubernetesTarget>,
    instance: EnvironmentInstanceId,
    rebuild: bool,
    public_key: String,
    wait_for_services: bool,
    store: &OperationsStore,
    environment_set: EnvironmentSetGuard,
    initial_registration: bool,
) -> Result<
    (
        super::LaunchCompletion<KubernetesResourceSet>,
        KubernetesRuntimeProvider,
    ),
    CommandError,
> {
    let (project, system) = spacesuit_runtime::native_kubernetes::prepare_project::<CommandError>(
        root,
        configuration,
        runtime,
        rebuild,
    )?;
    if initial_registration {
        spacesuit_runtime::native_kubernetes::publish_sources(&system, &project, false)?;
    } else {
        // This launch mutates the runtime, but its shared name preflight is a
        // read-only request. Ensure its owner before entering that preflight.
        system.ensure_controller()?;
    }
    let environment = launch_prepared_project(
        &system,
        store,
        environment_set,
        runtime,
        project,
        instance,
        rebuild,
        public_key,
        wait_for_services,
        None,
        |configuration| super::super::radio::ensure_project_for_kubernetes(&system, configuration),
    )?;
    Ok((environment, provider(&system)?))
}

pub(crate) fn connection(
    system: &KubernetesControllerAdministration,
    project: &Id,
    environment: &Id,
) -> Result<spacesuit_runtime::LaunchedEnvironment<KubernetesResourceSet>, CommandError> {
    match system.controller_admin(&ControllerAdminRequest::EnvironmentConnection {
        project_id: project.clone(),
        environment_id: environment.clone(),
    })? {
        ControllerAdminResponse::EnvironmentConnection { connection }
            if connection.resources.project_id() == project
                && connection.resources.environment_id() == environment =>
        {
            Ok(*connection)
        }
        _ => Err(HostControlError::invalid(
            "selected environment is unavailable; run spacesuit launch",
        )
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::copy_ssh_bytes;
    use std::{cell::RefCell, io, rc::Rc};

    struct Peer(Rc<RefCell<Vec<u8>>>);

    struct Reply {
        input: io::Cursor<[u8; 3]>,
        received: Rc<RefCell<Vec<u8>>>,
    }

    impl io::Read for Reply {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let count = self.input.read(buffer)?;
            if count == 0 {
                assert_eq!(*self.received.borrow(), [0, 128, 255]);
            }
            Ok(count)
        }
    }

    impl io::Write for Peer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn ssh_binary_exchange_reaches_the_peer_before_eof() {
        // TC-ACC-BACKEND-KUBERNETES-001 / K05,K10: a buffered native pipe must
        // publish an SSH binary frame before the peer's next response.
        let bytes = Rc::new(RefCell::new(Vec::new()));
        let mut input = Reply {
            input: io::Cursor::new([0, 128, 255]),
            received: bytes.clone(),
        };
        let mut output = io::BufWriter::with_capacity(64, Peer(bytes.clone()));
        copy_ssh_bytes(&mut input, &mut output).unwrap();
        assert_eq!(*bytes.borrow(), [0, 128, 255]);
    }
}
