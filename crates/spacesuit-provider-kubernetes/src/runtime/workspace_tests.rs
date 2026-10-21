//! FR-WORKSPACE-003-DURABILITY: actual filesystem publication and recovery.
use super::{GIT_SCRIPT, STORAGE_SCRIPT, WORKSPACE_BATCH_SCRIPT};
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
#[ignore = "requires explicit Docker context and a Spacesuit image with Python and Git"]
fn workspace_publication_recovers_interrupted_moves_and_preserves_completed_work() {
    let context = std::env::var("SPACESUIT_WP026_DOCKER_CONTEXT").unwrap();
    let image = std::env::var("SPACESUIT_WP026_BASE_IMAGE").unwrap();
    let mut child = Command::new("docker")
        .args([
            "--context",
            &context,
            "run",
            "--rm",
            "--network",
            "none",
            "--read-only",
            "--cap-drop",
            "ALL",
            "--user",
            "1000:1000",
            "--tmpfs",
            "/tmp:size=64m",
            "--interactive",
            "--entrypoint",
            "python3",
            &image,
            "-I",
            "-S",
            "-c",
            HARNESS,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            &serde_json::to_vec(&serde_json::json!({
                "storage": STORAGE_SCRIPT, "git": GIT_SCRIPT, "batch": WORKSPACE_BATCH_SCRIPT,
            }))
            .unwrap(),
        )
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        output.stdout,
        b"workspace publication and recovery passed\n"
    );
}

const HARNESS: &str = r#"
import json, os, pathlib, subprocess, sys, tempfile
scripts = json.loads(sys.stdin.read())
script = scripts['storage']
key = 'a' * 64
def storage(root, action, fault=None, expected=0):
    prefix = ''
    if fault:
        comparison = '==' if fault == 'git' else '!='
        prefix = 'mv() { /usr/bin/mv "$@" || return; local source=${@: -2:1}; if [[ ${source##*/} ' + comparison + ' .git ]]; then return 74; fi; }\n'
    result = subprocess.run(['/bin/bash', '--noprofile', '--norc', '-c', prefix + script, 'workspace-fixture', action, str(root), key],
        input=b'["nested/input"]', stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    assert result.returncode == expected, (action, fault, result.returncode, result.stderr)
def git(root, *args):
    return subprocess.check_output(['git', '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid', '-C', str(root), *args], stderr=subprocess.DEVNULL)

def batch(root, action, steps, expected=0):
    result = subprocess.run(['/bin/bash', '--noprofile', '--norc', '-c', scripts['batch'],
        'workspace-batch-fixture', action, str(root), key, script, scripts['git']],
        input=json.dumps({'targets': [], 'steps': steps}).encode(), stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    assert result.returncode == expected, (action, result.returncode, result.stderr)

def step(argv, mutates=False, expected=None):
    return {'argv': argv, 'mutates': mutates, 'host': None, 'header': None, 'key': None,
        'known_hosts': None, 'expected': None if expected is None else {'kind': 'exact', 'value': expected}}

with tempfile.TemporaryDirectory() as temporary:
    base = pathlib.Path(temporary)
    foreign = base / 'foreign'
    foreign.mkdir()
    (foreign / 'canary').write_bytes(b'unchanged')
    root = base / 'batched'
    root.mkdir()
    tree = root / ('.spacesuit-acquire-' + key) / 'tree'
    initialize = step(['init', '--initial-branch=main', str(tree)], True)
    verify = ['-C', str(tree), 'symbolic-ref', '--short', 'HEAD']
    batch(root, 'acquire', [initialize, step(verify, expected='wrong-branch')], 75)
    assert not (root / '.git').exists() and (tree / '.git').is_dir()
    batch(root, 'acquire', [initialize, step(verify, expected='main')])
    assert not (root / '.git').exists(), 'Publishing must remain a separate durable phase'
    batch(root, 'publish', [step(['-C', str(root), 'symbolic-ref', '--short', 'HEAD'], expected='main')])
    (root / 'retained').write_bytes(b'acknowledged work')
    batch(root, 'publish', [])
    assert (root / 'retained').read_bytes() == b'acknowledged work'
    batch(root, 'acquire', [initialize], 73)
    assert (root / 'retained').read_bytes() == b'acknowledged work'
    for fault in ['file', 'git']:
        root = base / fault
        root.mkdir()
        (root / 'nested').mkdir()
        (root / 'nested/input').touch()
        storage(root, 'inspect')
        storage(root, 'begin')
        stage = root / ('.spacesuit-acquire-' + key)
        tree = stage / 'tree'
        tree.mkdir()
        (tree / 'partial-clone').write_text('incomplete')
        storage(root, 'begin')
        assert not tree.exists()
        tree.mkdir()
        git(tree, 'init', '--initial-branch=main')
        (tree / 'nested').mkdir()
        (tree / 'nested/input').write_bytes(b'repository bytes beneath a projection')
        (tree / 'tracked').write_bytes(b'acknowledged\0\xff\n')
        (tree / 'link').symlink_to('tracked')
        git(tree, 'add', '.')
        git(tree, 'commit', '-m', 'synthetic acquisition')
        commit = git(tree, 'rev-parse', 'HEAD')
        storage(root, 'sync')
        storage(root, 'publish', fault, 74)
        storage(root, 'publish')
        assert git(root, 'rev-parse', 'HEAD') == commit
        assert git(root, 'status', '--porcelain') == b''
        assert (root / 'nested/input').read_bytes() == b'repository bytes beneath a projection'
        assert (root / 'link').is_symlink()
        assert not stage.exists()
        (root / 'untracked').write_bytes(b'kept after completion')
        (root / 'tracked').write_bytes(b'dirty after completion')
        storage(root, 'publish')
        assert (root / 'untracked').read_bytes() == b'kept after completion'
        assert (root / 'tracked').read_bytes() == b'dirty after completion'
        storage(root, 'inspect', expected=73)
    root = base / 'collision'
    root.mkdir()
    stage = root / ('.spacesuit-acquire-' + key)
    stage.symlink_to(foreign, target_is_directory=True)
    storage(root, 'begin', expected=73)
    stage.unlink()
    stage.mkdir()
    (stage / 'owner').write_text('another-acquisition')
    (stage / 'tree').mkdir()
    (stage / 'tree/retained').write_bytes(b'not ours')
    storage(root, 'begin', expected=73)
    assert (stage / 'tree/retained').read_bytes() == b'not ours'
    assert (foreign / 'canary').read_bytes() == b'unchanged'
print('workspace publication and recovery passed')
"#;
