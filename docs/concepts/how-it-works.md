# How Spacesuit works

The official native Codex client owns the terminal. Its exact matching Linux
harness runs inside a local Docker-backed environment with the
project toolchain and managed workspace. Spacesuit compiles `spacesuit.yaml`
into one immutable, redacted plan, validates provider support, realizes outer
resources, inspects them, runs required negative probes, and only then delivers
credentials and starts Codex.

```mermaid
flowchart LR
  U["Developer"] --> C["Official native Codex client"]
  C -->|"authenticated host-loopback opaque transport"| H["Official Codex harness"]
  P["Resolved plan"] --> B["Selected Docker backend"]
  B --> E["Controlled Linux environment"]
  P --> K["External-target adapter"]
  H --> E
  E --> W["Managed workspace and tools"]
  E -->|"only configured grants"| R["Host, network, engine, and registry"]
  E -->|"explicit target grant"| K
```

Spacesuit does not implement the Codex protocol or model API. Runtime and target adapters
cannot reinterpret policy: configuration owns requested and effective grants;
providers return realized facts and proof. See the
[capability model](capability-model.md) and [security model](../security/model.md).
