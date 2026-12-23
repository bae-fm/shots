"""A run of rules_rust's build script runner with a script that fails."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

RUNNER = os.path.abspath(os.environ["RUNNER"])

# The runner asks rustc for the target's cfg values before it runs the script.
RUSTC = """#!/bin/sh
exit 0
"""

SCRIPT = """#!/bin/sh
echo "missing tool: make" >&2
exit 1
"""


class BuildScriptRunnerTest(unittest.TestCase):
    def test_a_failed_script_leaves_no_links_and_reports_its_own_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, text in (("rustc", RUSTC), ("script", SCRIPT)):
                (root / name).write_text(text)
                (root / name).chmod(0o755)
            (root / "lib.rs").write_text("")
            # The runfiles folder, no suffix to keep, and one file to link.
            (root / "runfiles.params").write_text("crate\n\nlib.rs=lib.rs\n")
            outputs = [
                "links",
                "env_out",
                "flags_out",
                "link_flags",
                "link_search_paths",
                "cdylib_link_flags",
                "bin_link_flags",
                "dep_env_out",
            ]

            run = subprocess.run(
                [
                    RUNNER,
                    "--script=script",
                    "--out_dir=out",
                    "--rundir=",
                    "--cargo_manifest_args=@runfiles.params",
                    *(f"--{name}={name}" for name in outputs),
                ],
                cwd=root,
                env={
                    "CARGO_MANIFEST_DIR": "crate",
                    "RUSTC": "./rustc",
                    "TARGET": "x86_64-unknown-linux-gnu",
                    "RULES_RUST_SYMLINK_EXEC_ROOT": "1",
                },
                capture_output=True,
                text=True,
            )

            self.assertEqual(run.returncode, 1, run.stderr)
            self.assertIn("Build script process failed with exit code 1", run.stderr)
            self.assertIn("missing tool: make", run.stderr)
            links = [path for path in root.rglob("*") if path.is_symlink()]
            self.assertEqual(links, [])


if __name__ == "__main__":
    unittest.main()
