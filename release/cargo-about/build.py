"""Build the notice tool in the checkout with the reviewed dependency graph."""
import hashlib
from pathlib import Path
import subprocess
import tarfile
import tempfile
from urllib.request import urlopen

NAME = "cargo-about-0.9.3"
SHA256 = "f2309e4e7cd6fbb25c4c8d68e69c728936dec58a0cb7940dcb382d5be32aa52b"


def main():
    here = Path(__file__).resolve().parent
    root = here.parents[1]
    with tempfile.TemporaryDirectory() as temp:
        archive = Path(temp) / "source.crate"
        with urlopen(f"https://static.crates.io/crates/cargo-about/{NAME}.crate", timeout=60) as response:
            archive.write_bytes(response.read())
        if hashlib.sha256(archive.read_bytes()).hexdigest() != SHA256:
            raise ValueError("cargo-about archive checksum mismatch")
        with tarfile.open(archive, "r:gz") as package:
            package.extractall(temp, filter="data")
        source = Path(temp) / NAME
        (source / "Cargo.lock").write_bytes((here / "Cargo.lock").read_bytes())
        subprocess.run([
            "cargo", "install", "--root", root / "target/notice-tools",
            "--path", source, "--locked", "--features", "cli",
        ], cwd=root, check=True)


if __name__ == "__main__":
    main()
