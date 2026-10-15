"""Build variant source trees into /tmp/claude-1000/balance/bin/<name>."""
import os, subprocess, sys, glob, shutil, pathlib
ROOT = "/tmp/claude-1000/balance"
env = dict(os.environ, PATH=os.path.expanduser("~/.cargo/bin") + ":" + os.environ["PATH"], CARGO_TARGET_DIR=f"{ROOT}/target")
for v in sys.argv[1:]:
    for f in glob.glob(f"{ROOT}/src/{v}/src/*.rs"):
        pathlib.Path(f).touch()
    subprocess.run(["cargo", "build", "--release", "--quiet", "--manifest-path", f"{ROOT}/src/{v}/Cargo.toml"], env=env, check=True)
    shutil.copy(f"{ROOT}/target/release/hollowmark", f"{ROOT}/bin/{v}")
    print("built", v)
