"""Make a variant source tree from head with text replacements in src/creatures.rs.
python3 variant.py <name> <old>=><new> ..."""
import shutil, sys
ROOT = "/tmp/claude-1000/balance/src"
name = sys.argv[1]
shutil.rmtree(f"{ROOT}/{name}", ignore_errors=True)
shutil.copytree(f"{ROOT}/head", f"{ROOT}/{name}", ignore=shutil.ignore_patterns("viewer", "worker", "logos", "docs"))
p = f"{ROOT}/{name}/src/creatures.rs"
s = open(p).read()
for rep in sys.argv[2:]:
    old, new = rep.split("=>")
    assert old in s, old
    s = s.replace(old, new)
open(p, "w").write(s)
print("variant", name)
