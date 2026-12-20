"""Tests for no_secrets.py: what counts as a key, and what a PR cannot slip past it.

Every fake key here is glued together at run time, so this file itself holds no
key shape for GitHub's push protection or for the gate to find.
"""
import subprocess
import tempfile
import unittest
from pathlib import Path

import no_secrets as N

J = "".join
FAKE = {
    "GitHub token": J(["gh", "p_", "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8"]),
    "AWS access key": J(["AK", "IA", "Q3EGRIUWQ7XKZ5ML"]),
    "Anthropic key": J(["sk-", "ant-", "api03-", "Zq8xK2pLm9Rt4Vw7Yb1Nc6"]),
    "private key": J(["-----BEGIN ", "OPENSSH PRIVATE", " KEY-----"]),
    "Slack token": J(["xo", "xb-", "1234567890-abcdefghij"]),
    "Google API key": J(["AI", "za", "SyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q"]),
    "Discord token": J(["MTA4", "NzY1NDMyMTA5ODc2NTQz", ".", "GaBcDe", ".", "x1Y2z3A4b5C6d7E8f9G0h1I2j3K4l"]),
}
CF = J(["Xk9", "fQ2mZ7rT4vL8pW1nB6yC3hJ5sD0gA9eU2iO7k"])


def git(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout


class Lines(unittest.TestCase):
    def test_each_provider_shape_is_found(self):
        for rule, key in FAKE.items():
            self.assertIn(rule, N.line_finds(f'token = "{key}"'), rule)

    def test_a_cloudflare_token_assigned_in_a_script_is_found(self):
        for line in (f"CLOUDFLARE_API_TOKEN={CF}", f'export CF_API_TOKEN="{CF}"',
                     f"  api_key: {CF}", f'"accountId": "{CF}"'.replace("accountId", "account_id")):
            self.assertEqual(N.line_finds(line), ["secret assigned a literal"], line)

    def test_values_from_the_environment_are_fine(self):
        for line in ("CLOUDFLARE_API_TOKEN: ${{ secrets.CLOUDFLARE_API_TOKEN }}",
                     'token = os.environ["CLOUDFLARE_API_TOKEN"]', "API_TOKEN=$CLOUDFLARE_API_TOKEN",
                     "let secret = read_secret_from_the_environment();",
                     'password = "your_password_here_please_change1"'):
            self.assertEqual(N.line_finds(line), [], line)

    def test_dotted_names_are_not_discord_tokens(self):
        self.assertEqual(N.line_finds("mathlib.Algebra.Lie.NonUnitalNonAssocAlgebra.LieHom.to_non_unital_alg_hom-to_fun"), [])

    def test_the_marker_silences_only_the_assignment_rule(self):
        self.assertEqual(N.line_finds(f'let secret = "server-only-discount-7f3a91"; // not-a-secret'), [])
        self.assertEqual(N.line_finds(f'key = "{FAKE["GitHub token"]}"  # not-a-secret'), ["GitHub token"])


class Files(unittest.TestCase):
    def test_key_and_environment_files_are_refused(self):
        for path in (".env", "app/.env.production", "deploy/.dev.vars", "id_ed25519", "certs/site.pem",
                     "x/.oci/config", ".wrangler/config/default.toml", "infra/prod.tfvars", "credentials.json"):
            self.assertIsNotNone(N.file_find(path), path)

    def test_ordinary_files_and_examples_are_fine(self):
        for path in (".env.example", "id_ed25519.pub", "stack/keyring/src/lib.rs", "docs/keys.md", "wrangler.toml"):
            self.assertIsNone(N.file_find(path), path)


class History(unittest.TestCase):
    """The gate reads every commit of a change, and only what it adds."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        git(self.dir, "init", "-q", "-b", "main")
        git(self.dir, "config", "user.email", "t@example.invalid")
        git(self.dir, "config", "user.name", "t")
        self.commit("a.txt", "hello\n")
        self.base = git(self.dir, "rev-parse", "HEAD").strip()

    def tearDown(self):
        self.tmp.cleanup()

    def commit(self, path, text):
        p = self.dir / path
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
        git(self.dir, "add", "-A")
        git(self.dir, "commit", "-qm", path)

    def run_gate(self, *args):
        return subprocess.run(["python3", "-B", str(Path(N.__file__)), *args], cwd=self.dir,
                              capture_output=True, text=True)

    def test_a_key_added_then_deleted_is_still_refused(self):
        self.commit("deploy.sh", f"CLOUDFLARE_API_TOKEN={CF}\n")
        self.commit("deploy.sh", "CLOUDFLARE_API_TOKEN=$CF\n")
        r = self.run_gate(self.base, "HEAD")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("deploy.sh:1  secret assigned a literal", r.stdout)
        self.assertNotIn(CF, r.stdout + r.stderr, "the gate printed the key it found")

    def test_removing_an_old_key_is_allowed(self):
        self.commit("old.sh", f"CLOUDFLARE_API_TOKEN={CF}\n")
        base = git(self.dir, "rev-parse", "HEAD").strip()
        self.commit("old.sh", "echo gone\n")
        self.assertEqual(self.run_gate(base, "HEAD").returncode, 0)

    def test_an_added_key_file_is_refused_and_a_clean_change_passes(self):
        self.commit("src/lib.rs", "pub fn f() {}\n")
        self.assertEqual(self.run_gate(self.base, "HEAD").returncode, 0)
        self.commit(".env", "DEBUG=1\n")
        r = self.run_gate(self.base, "HEAD")
        self.assertEqual(r.returncode, 1)
        self.assertIn(".env  environment file", r.stdout)

    def test_staged_mode_reads_the_index(self):
        (self.dir / "k.txt").write_text(FAKE["AWS access key"] + "\n")
        git(self.dir, "add", "k.txt")
        r = self.run_gate("--staged")
        self.assertEqual(r.returncode, 1)
        self.assertIn("k.txt:1  AWS access key", r.stdout)


if __name__ == "__main__":
    unittest.main()
