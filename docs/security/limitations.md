# Security limitations

Spacesuit does not protect against:

- a trusted host or external-target administrator;
- a defect or compromise in trusted runtime, kernel, hypervisor, CNI, storage,
  identity, or network enforcement infrastructure;
- damage to host files, engines, devices, networks, services, credentials, or
  external targets deliberately granted by the owner;
- data sent by Codex or another granted process to an allowed destination;
- physical device/filesystem corruption or explicitly authorized deletion.

A granted host engine or privileged engine can materially expand authority and
may defeat narrower inner controls. Spacesuit reports that result rather than
assigning a reassuring mode name. Unsupported enforcement rejects the plan.
