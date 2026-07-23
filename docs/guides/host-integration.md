# Host integration

Host integration is configured directly and can include explicit read-only host
views, copied inputs, selected services, ports, routes, devices, privileges,
credentials, or container-engine access. A broad grant is intentionally
powerful and expands effective authority.

Host-engine access always requires an explicit `allow` or `deny`. Backend
selection, an image default, a command-line flag, or an environment variable
cannot infer it. The authority report shows each grant, realization, proof, and
residual risk. If a backend cannot implement the exact choice, launch fails
before credentials or project execution.
