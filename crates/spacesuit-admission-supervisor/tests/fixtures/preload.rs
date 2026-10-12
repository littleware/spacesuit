// Synthetic attacker-controlled library for TC-SEC-BACKEND-KUBERNETES-001.
// Built only by the disposable test image, never linked into product code.
extern "C" fn record_execution() {
    let _ = std::fs::write("/tmp/spacesuit-preadmission-code", b"executed\n");
}

#[used]
#[unsafe(link_section = ".init_array")]
static INITIALIZER: extern "C" fn() = record_execution;
