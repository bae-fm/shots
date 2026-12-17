"""Runs a Rust test binary as cargo would: in its crate's folder, with
CARGO_MANIFEST_DIR set, its tests as threads of one process.

Usage: rust_tests.py BINARY CRATE_FOLDER -- [WORD...]

Each WORD, which Bazel's --test_arg adds, and Bazel's --test_filter reach
libtest.
"""

import os
import subprocess
import sys


def main():
    binary, folder, *rest = sys.argv[1:]
    words = rest[rest.index("--") + 1 :]
    binary = os.path.abspath(binary)
    env = dict(os.environ)
    if env.get("TESTBRIDGE_TEST_ONLY"):
        words.append(env.pop("TESTBRIDGE_TEST_ONLY"))
    os.chdir(folder)
    env["CARGO_MANIFEST_DIR"] = os.getcwd()
    sys.exit(subprocess.run([binary, *words], env=env).returncode)


main()
