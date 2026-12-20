"""Tests for trusted_base.py: which paths are trusted, and what counts as a reason."""
import unittest

import trusted_base as T
from test_automerge_gate import Repo, criss_cross, git

PATS = T.patterns("* @o\n/antt/kernels/ @o\n/antt/devloop.sh @o\n**/lean-toolchain @o\n**/third_party/ @o\n/.github/ @o\n")


class Paths(unittest.TestCase):
    def test_trusted(self):
        for path in ("antt/kernels/a.rs", "antt/devloop.sh", "x86-model/lean-toolchain", "lean-toolchain",
                     "rattle/third_party/x/y", "third_party/z", ".github/workflows/a.yml"):
            self.assertTrue(T.trusted(path, PATS), path)

    def test_not_trusted(self):
        for path in ("antt/devloop.sh.bak", "antt/kernelsX/a", "x/lean-toolchain.txt", "my_third_party/a",
                     "stack/ui/src/lib.rs", "github/a", "antt/docs/kernels/a.md"):
            self.assertFalse(T.trusted(path, PATS), path)

    def test_the_real_list_reads(self):
        self.assertIn("/antt/kernels/", T.patterns())


class FailsClosed(unittest.TestCase):
    def test_unknown_pattern_forms_are_refused(self):
        for bad in ("*.rs", "docs", "/antt/crates/antt-*/", "antt/lib/", "/a/[ab]/"):
            with self.assertRaises(T.BadPattern, msg=bad):
                T.patterns(f"{bad} @o\n")


class Reasons(unittest.TestCase):
    def test_text_counts(self):
        self.assertTrue(T.soundness_text("## Soundness\nThe kernel is unchanged.\n## Other\n"))

    def test_missing_empty_or_comment_only_does_not(self):
        for body in ("", "## Summary\nx", "## Soundness\n\n## Next\ny", "## Soundness\n<!-- say why -->\n"):
            self.assertFalse(T.soundness_text(body), body)


class MergeResult(unittest.TestCase):
    def test_a_revert_hidden_by_two_merge_bases_is_seen(self):
        repo = Repo()
        self.addCleanup(repo.tmp.cleanup)
        core = criss_cross(repo.dir)
        self.assertIn(core, T.changed_files("main", "evil", cwd=repo.dir))

    def test_a_conflict_is_refused(self):
        repo = Repo()
        self.addCleanup(repo.tmp.cleanup)
        git(repo.dir, "checkout", "-q", "-b", "x", "main")
        repo.write("docs/guide.md", "x\n")
        git(repo.dir, "commit", "-qam", "x")
        git(repo.dir, "checkout", "-q", "main")
        repo.write("docs/guide.md", "y\n")
        git(repo.dir, "commit", "-qam", "y")
        self.assertIsNone(T.changed_files("main", "x", cwd=repo.dir))


if __name__ == "__main__":
    unittest.main()


class CoreSelfMerge(unittest.TestCase):
    CO = ("* @o\n/docs/\n/stack/\n/antt/kernels/ @o @openrattleorg/core-maintainers\n"
          "/antt/kernels/build.rs @o\n/.github/ @o\n/tools/ @o\n")

    def test_core_and_open_paths_are_the_core_maintainers_to_merge(self):
        self.assertEqual(T.owner_only(["antt/kernels/a.rs", "stack/x.rs", "docs/a.md"], self.CO), [])

    def test_the_owners_paths_stay_the_owners(self):
        files = [".github/workflows/a.yml", "tools/x.py", "README.md", "antt/kernels/build.rs", "antt/kernels/b.rs"]
        self.assertEqual(T.owner_only(files, self.CO), files[:4])

    def test_the_core_list_is_read_from_maintainers(self):
        self.assertEqual(T.core_maintainers("x\nCore maintainers: @AlxcBTW @Bo\ny\n"), {"alxcbtw", "bo"})
        self.assertEqual(T.core_maintainers("nothing\n"), set())
        self.assertIn("alxcbtw", T.core_maintainers())
