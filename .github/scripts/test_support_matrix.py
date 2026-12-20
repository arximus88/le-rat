from pathlib import Path
import re
import unittest

import support_matrix as sm

LEGEND = {"yes": ["Y", "Works"], "plan": ["P", "Planned"]}


def data(cells):
    return {"legend": LEGEND, "grids": [{"id": "g", "title": "T", "columns": ["A", "B"],
                                         "rows": [{"capability": "Runs", "cells": cells}]}]}


class SupportMatrix(unittest.TestCase):
    def test_the_page_links_every_cell_and_the_readme_shows_the_image_unfolded(self):
        d = data([["yes", "native", 15, "4 of 8 features"], ["plan", "", 0, "0 of 8 features"]])
        md, page = sm.render(d, "md"), sm.render(d, "html")
        # The README shows the grid as an image that fits the page: no table
        # that scrolls sideways, and nothing folded away behind a click.
        self.assertIn('<img src="site/support-g.svg" alt="T" width="100%">', md)
        self.assertNotIn("<details", md)
        self.assertNotIn("| **Runs** |", md)
        self.assertIn('<td class="s-yes" data-label="A"><a href="https://github.com/openrattleorg/rattle/issues/15">Y 4 of 8 features, native</a></td><td class="s-plan" data-label="B">P 0 of 8 features</td>', page)

    def test_a_row_with_the_wrong_width_or_an_unknown_status_is_refused(self):
        with self.assertRaises(ValueError):
            sm.render(data([["yes", "", 0, "1 of 1 features"]]), "md")
        with self.assertRaises(ValueError):
            sm.render(data([["yes", "", 0, "1 of 1 features"], ["maybe", "", 0, "0 of 1 features"]]), "html")

    def test_a_checklist_cell_counts_its_areas_open_rows(self):
        d = data([["checklist", "backend", 69], ["checklist", "cloud", 70]])
        d["legend"] = {"yes": ["Y", "Works"], "dev": ["D", "Dev"], "plan": ["P", "Planned"]}
        rows = [{"area": "backend", "openrattle": "Yes"}, {"area": "backend", "openrattle": "No"},
                {"area": "backend", "openrattle": "Owner don't need it"}, {"area": "cloud", "openrattle": "No"}]
        cells = sm.from_checklist(d, rows)["grids"][0]["rows"][0]["cells"]
        self.assertEqual(cells, [["dev", "", 69, "2 of 3 features"], ["plan", "", 70, "0 of 1 features"]])
        rows[1]["openrattle"] = "Yes"
        cells = sm.from_checklist(d, rows)["grids"][0]["rows"][0]["cells"]
        self.assertEqual(cells[0], ["yes", "", 69, "3 of 3 features"])
        with self.assertRaises(ValueError):
            sm.from_checklist(data([["checklist", "nowhere", 1], ["yes", "", 0, {"areas": ["backend"]}]]), rows)

    def test_every_cell_shows_n_of_m_and_m_grows_with_the_checklist(self):
        # The owner: every cell shows its progress as "182 of 520", and the
        # 520 grows when rows are added. A platform cell counts its areas'
        # rows done only where Rattle runs there (status yes).
        rows = [{"id": "a", "area": "proofs", "openrattle": "Yes"},
                {"id": "b", "area": "proofs", "openrattle": "No"}]
        d = data([["yes", "native", 1, {"areas": ["proofs"]}], ["plan", "", 2, {"areas": ["proofs"]}]])
        d["grids"][0]["rows"].append({"capability": "CI", "checks": ["build", "test", "lint"],
                                       "cells": [["yes", "", 3, {"checks": ["build", "test"]}],
                                                 ["plan", "", 4, {"rows": ["a", "b"]}]]})
        grid = sm.from_checklist(d, rows)["grids"][0]["rows"]
        self.assertEqual([c[3] for c in grid[0]["cells"]], ["1 of 2 features", "0 of 2 features"])
        self.assertEqual([c[3] for c in grid[1]["cells"]], ["2 of 3 checks", "1 of 2 features"])
        rows.append({"id": "c", "area": "proofs", "openrattle": "No"})
        grid = sm.from_checklist(d, rows)["grids"][0]["rows"]
        self.assertEqual(grid[0]["cells"][0][3], "1 of 3 features")
        for bad in ([["yes", "", 0]], [["yes", "", 0, {"rows": ["zz"]}]],
                    [["yes", "", 0, {"areas": ["nowhere"]}]]):
            with self.assertRaises(ValueError):
                sm.from_checklist(data(bad), rows)

    def test_the_published_grid_has_a_count_in_every_cell_and_no_proof_level_codes(self):
        # "dont just write a2 etc in the cell": the A1-A3 codes stay in the
        # roadmap, never as a cell's words.
        root = Path(__file__).resolve().parents[2]
        page = (root / "site" / "index.html").read_text()
        block = page[page.index(sm.START):page.index(sm.END)]
        cells = re.findall(r"<td[^>]*>(.*?)</td>", block)
        self.assertTrue(cells)
        for cell in cells:
            words = re.sub(r"<[^>]+>", "", cell)
            self.assertRegex(words, r"\d+ of \d+ (features|checks)")
            self.assertNotRegex(words, r"\bA[1-3]\b")

    def test_splice_keeps_text_outside_the_markers(self):
        out = sm.splice(f"a {sm.START}old{sm.END} b", f"{sm.START}new{sm.END}")
        self.assertEqual(out, f"a {sm.START}new{sm.END} b")

    def test_the_site_table_stays_a_grid_on_a_phone(self):
        # The owner wants the support tables as a row-and-column grid at
        # every width (small text on a phone is fine), never stacked cards,
        # and never words split letter by letter.
        css = (Path(__file__).resolve().parents[2] / "site" / "style.css").read_text()
        support = "\n".join(line for line in css.splitlines() if "table.support" in line)
        self.assertNotIn("display: block", support)
        self.assertNotIn("display: none", support)
        self.assertNotIn("attr(data-label)", css)
        self.assertNotIn("anywhere", support)
        self.assertNotIn("break-all", css)
        # On a phone the grid is the desktop grid zoomed out: the header cells
        # follow the table's font (the generic 14px spaced-out th rule split
        # "COMPILER" into "COM PILE R"), so the phone block sets them to 1em.
        phone = css[css.index("@media (max-width: 960px)"):]
        phone = phone[:phone.index("\n}\n")]
        self.assertRegex(phone, r"table\.support \{ font-size: [\d.]+vw; \}")
        self.assertIn("font-size: 1em; letter-spacing: 0", phone)


if __name__ == "__main__":
    unittest.main()
