"""Zoom geometry: the model solved from readings, KOVAN's divider rule, the closed-form Fit target."""
import math
import unittest

from kovan_iterm2 import zoom


def grid(cell_w, chrome_w, cell_h, chrome_h, font, width, height):
    return (math.floor((width - chrome_w) / (cell_w * font)), math.floor((height - chrome_h) / (cell_h * font)))


class Geometry(unittest.TestCase):
    def test_pinned_frame_model_from_two_readings_predicts_the_others(self):
        truth = (0.602, 398.0, 1.17, 28.0)
        readings = []
        for font in (12, 22):
            cols, rows = grid(*truth[:2], *truth[2:], font, 1920, 1049)
            readings.append(zoom.Reading(font, 1920, 1049, cols, rows))
        model = zoom.fit_model(readings)
        for font in (14, 16, 18, 20):
            cols, rows = grid(*truth[:2], *truth[2:], font, 1920, 1049)
            with self.subTest(font=font):
                self.assertLessEqual(abs(model.x.cells(1920, font) - cols), 1)
                self.assertLessEqual(abs(model.y.cells(1049, font) - rows), 1)

    def test_two_frames_separate_cell_and_chrome(self):
        truth = (0.602, 398.0, 1.17, 28.0)
        readings = []
        for font, w, h in ((14, 1920, 1049), (20, 1400, 800), (17, 1700, 950)):
            cols, rows = grid(*truth[:2], *truth[2:], font, w, h)
            readings.append(zoom.Reading(font, w, h, cols, rows))
        model = zoom.fit_model(readings)
        self.assertAlmostEqual(model.x.cell, 0.602, delta=0.02)
        self.assertAlmostEqual(model.x.chrome, 398, delta=40)
        cols, _ = grid(*truth[:2], *truth[2:], 16, 1600, 900)
        self.assertLessEqual(abs(model.x.cells(1600, 16) - cols), 1)    # a frame never measured

    def test_pinned_readings_that_disagree_are_refused(self):
        with self.assertRaises(ValueError):            # 16pt->158 and 22pt->140 cannot share one frame
            zoom.fit_model([zoom.Reading(16, 1920, 1049, 158, 53), zoom.Reading(22, 1920, 1049, 140, 38)])

    def test_measured_iterm2_readings_are_one_model(self):
        # Measured on the Mac desk 2026-12-19 at a pinned 1920x1049 frame: 16pt -> 158x53, 22pt -> 114x38.
        model = zoom.fit_model([zoom.Reading(16, 1920, 1049, 158, 53), zoom.Reading(22, 1920, 1049, 114, 38)])
        self.assertEqual(model.x.cells(1920, 16), 158)
        self.assertEqual(model.x.cells(1920, 22), 114)
        self.assertEqual(model.y.cells(1049, 16), 53)

    def test_one_reading_or_one_size_is_refused(self):
        r = zoom.Reading(16, 1920, 1049, 158, 53)
        with self.assertRaises(ValueError):
            zoom.fit_model([r])
        with self.assertRaises(ValueError):
            zoom.fit_model([r, r])

    def test_rail_width_matches_kovan(self):
        # src/mux/machines/desk.rs: (cols / 3).clamp(25, 44).min(cols.saturating_sub(3).max(1))
        for cols, want in ((149, 44), (114, 38), (158, 44), (60, 25), (20, 17), (3, 1)):
            with self.subTest(cols=cols):
                self.assertEqual(zoom.rail_width(cols), want)

    def test_desk_cols_hold_the_remote_window(self):
        for remote in (80, 113, 158, 200):
            total = zoom.desk_cols_for(remote)
            with self.subTest(remote=remote):
                self.assertGreaterEqual(total - zoom.adaptive_width(total, remote) - 1, remote)
                smaller = total - 1
                self.assertLess(smaller - zoom.adaptive_width(smaller, remote) - 1, remote)   # and it is the smallest

    def test_adaptive_rail_matches_kovan(self):
        # src/mux/machines/desk.rs adaptive_width: usual.min(cols.saturating_sub(needed).saturating_sub(1).max(25))
        for cols, remote, want in ((184, 158, 25), (200, 158, 41), (240, 158, 44), (149, None, 44), (60, 80, 25)):
            with self.subTest(cols=cols, remote=remote):
                self.assertEqual(zoom.adaptive_width(cols, remote), want)

    def test_desk_width_is_the_remote_plus_the_narrowest_rail(self):
        # With the remote size known KOVAN narrows the rail to 25: 158 remote columns need 158 + 25 + 1 = 184,
        # not the 203 the fixed rail gave (that made the Fit font 8-13 % smaller than GNOME's).
        self.assertEqual(zoom.desk_cols_for(158), 184)
        self.assertEqual(zoom.desk_cols_for(80), 106)

    def test_reset_returns_to_the_profile_size(self):
        self.assertEqual(zoom.reset_size("Menlo-Regular 18", 16), 18)
        self.assertEqual(zoom.reset_size("JetBrainsMono-Regular 13.5", 16), 13.5)
        self.assertEqual(zoom.reset_size(None, 16), 16)
        self.assertEqual(zoom.reset_size("18", 16), 16, "an unreadable profile font falls back")

    def test_settle_waits_for_the_change_not_a_fixed_time(self):
        import asyncio

        seen = []

        async def read():
            seen.append(len(seen))
            return seen[-1]

        got = asyncio.run(zoom.settle(read, lambda v: v >= 3, timeout=2.0, every=0.001))
        self.assertEqual(got, 3, "returns as soon as the change is seen")
        slow = asyncio.run(zoom.settle(read, lambda v: False, timeout=0.05, every=0.01))
        self.assertGreater(slow, 3, "gives up after the timeout with the last value")

    def test_fit_font_is_the_largest_that_holds_the_grid(self):
        model = zoom.fit_model([zoom.Reading(16, 1920, 1049, 158, 53), zoom.Reading(22, 1920, 1049, 114, 38)])
        need = zoom.desk_cols_for(158)          # a remote 158-column window
        f = zoom.fit_font(model, 1920, 1049, need, 40)
        self.assertGreaterEqual(model.x.cells(1920, f), need)
        self.assertGreaterEqual(model.y.cells(1049, f), 40)
        self.assertLess(model.x.cells(1920, f + 1), need)                  # one point larger no longer fits
        with self.assertRaises(ValueError):
            zoom.fit_font(model, 1920, 1049, 5000, 40)                     # cannot fit: say so, never a tiny font

    def test_pinned_fit_from_one_reading_never_overshoots(self):
        truth = (0.602, 398.0, 1.17, 28.0)
        cols, rows = grid(*truth[:2], *truth[2:], 16, 1920, 1049)
        need = zoom.desk_cols_for(158)
        f = zoom.pinned_fit(16, cols, rows, need, 40)
        got_cols, got_rows = grid(*truth[:2], *truth[2:], f, 1920, 1049)
        self.assertGreaterEqual(got_cols, need)
        self.assertGreaterEqual(got_rows, 40)
        with self.assertRaises(ValueError):
            zoom.pinned_fit(16, cols, rows, 5000, 40)

    def test_font_strings(self):
        self.assertEqual(zoom.split_font("DejaVuSansMono 16"), ("DejaVuSansMono", 16.0))
        self.assertEqual(zoom.split_font("Menlo-Regular 12.5"), ("Menlo-Regular", 12.5))
        with self.assertRaises(ValueError):
            zoom.split_font("16")

    def test_cli_dispatches_zoom(self):
        from kovan_iterm2 import cli
        self.assertIn("zoom", cli.OWN)

    def test_steps(self):
        self.assertEqual(zoom.step(16, "larger", 16), 17)
        self.assertEqual(zoom.step(16.5, "smaller", 16), 16)
        self.assertEqual(zoom.step(zoom.MIN_FONT, "smaller", 16), zoom.MIN_FONT)
        self.assertEqual(zoom.step(zoom.MAX_FONT, "larger", 16), zoom.MAX_FONT)
        self.assertEqual(zoom.step(30, "reset", 16), 16)
        with self.assertRaises(ValueError):
            zoom.step(16, "bigger", 16)


if __name__ == "__main__":
    unittest.main()
