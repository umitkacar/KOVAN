"""Badge and tab color plan for iTerm2 sessions, built only from KOVAN list output."""

import unittest
from pathlib import Path

from kovan_iterm2 import badges
from kovan_iterm2.state import STYLES, parse_list

FIXTURES = Path(__file__).with_name("fixtures")


def panes(name):
    return parse_list((FIXTURES / name).read_bytes())


def step(tracker, *args):
    """One poll whose writes all succeed: plan, then commit everything."""
    actions = tracker.plan(*args)
    tracker.commit(actions)
    return actions


class PaneNumber(unittest.TestCase):
    def test_reads_the_tmux_pane_number(self):
        self.assertEqual(badges.pane_number("%0"), 0)
        self.assertEqual(badges.pane_number("%17"), 17)

    def test_refuses_anything_else(self):
        for bad in ("", "%", "17", "%-1", "%1a", "% 1", "%01x", "%+1", "%١"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                badges.pane_number(bad)


class BadgeText(unittest.TestCase):
    def test_interpolation_is_escaped(self):
        # iTerm2 evaluates \( ... ) in badge text; pane metadata must stay plain text.
        text = badges.badge_text("a\\(user.secret)b", "Working")
        self.assertNotIn("\\(user", text.replace("\\\\", ""))
        self.assertTrue(text.endswith("Working"))

    def test_control_characters_are_dropped(self):
        self.assertEqual(badges.badge_text("ed\nit\x1b[31mor", "Idle"), "edit[31mor\nIdle")

    def test_name_is_cut_to_a_fixed_length(self):
        text = badges.badge_text("x" * 200, "Done")
        self.assertLessEqual(len(text.split("\n")[0]), badges.MAX_NAME)


class Plan(unittest.TestCase):
    def setUp(self):
        self.before = panes("list-before.json")
        self.after = panes("list-after.json")
        # every pane of the capture is shown in iTerm2 as a session
        self.sessions = {badges.pane_number(p.id): "s-" + p.id[1:] for p in self.before + self.after}

    def test_first_plan_styles_every_mapped_pane(self):
        tracker = badges.Tracker()
        actions = step(tracker, self.before, self.sessions)
        self.assertEqual({a.session for a in actions}, {self.sessions[badges.pane_number(p.id)] for p in self.before})
        for action in actions:
            pane = next(p for p in self.before if self.sessions[badges.pane_number(p.id)] == action.session)
            self.assertEqual(action.color, badges.style_of(pane).color)
            self.assertTrue(action.badge.endswith(badges.style_of(pane).badge))

    def test_unchanged_panes_cause_no_action(self):
        tracker = badges.Tracker()
        step(tracker, self.before, self.sessions)
        self.assertEqual(step(tracker, self.before, self.sessions), ())

    def test_a_state_change_restyles_only_that_session(self):
        tracker = badges.Tracker()
        step(tracker, self.before, self.sessions)
        changed = {p.id for p in self.after if any(b.id == p.id and b.state != p.state for b in self.before)}
        appeared = {p.id for p in self.after} - {p.id for p in self.before}
        vanished = {p.id for p in self.before} - {p.id for p in self.after}
        actions = step(tracker, self.after, self.sessions)
        touched = {a.session for a in actions}
        expected = {self.sessions[badges.pane_number(i)] for i in changed | appeared | vanished}
        self.assertEqual(touched, expected)
        self.assertTrue(changed or appeared or vanished, "fixture pair must contain a change")

    def test_a_vanished_pane_is_cleared(self):
        tracker = badges.Tracker()
        step(tracker, self.before, self.sessions)
        actions = step(tracker, (), self.sessions)
        self.assertTrue(actions)
        for action in actions:
            self.assertEqual(action.badge, "")
            self.assertIsNone(action.color)

    def test_a_pane_without_a_session_is_reported_not_guessed(self):
        tracker = badges.Tracker()
        first = self.before[0]
        sessions = {k: v for k, v in self.sessions.items() if k != badges.pane_number(first.id)}
        actions = step(tracker, self.before, sessions)
        self.assertNotIn(self.sessions[badges.pane_number(first.id)], {a.session for a in actions})
        self.assertIn(first.id, tracker.unmapped)

    def test_a_session_moving_to_another_pane_is_restyled(self):
        tracker = badges.Tracker()
        step(tracker, self.before, self.sessions)
        a, b = self.before[0], self.before[1]
        swapped = dict(self.sessions)
        na, nb = badges.pane_number(a.id), badges.pane_number(b.id)
        swapped[na], swapped[nb] = self.sessions[nb], self.sessions[na]
        actions = step(tracker, self.before, swapped)
        if a.state != b.state or a.name != b.name:
            self.assertEqual({x.session for x in actions}, {self.sessions[na], self.sessions[nb]})

    def test_a_failed_write_is_planned_again(self):
        tracker = badges.Tracker()
        first = tracker.plan(self.before, self.sessions)  # apply() raised: nothing committed
        self.assertEqual(tracker.plan(self.before, self.sessions), first)

    def test_only_written_actions_are_recorded(self):
        tracker = badges.Tracker()
        actions = tracker.plan(self.before, self.sessions)
        gone = {actions[0].session}
        tracker.commit(a for a in actions if a.session not in gone)
        again = tracker.plan(self.before, self.sessions)
        self.assertEqual({a.session for a in again}, gone)

    def test_reset_forgets_what_was_applied(self):
        tracker = badges.Tracker()
        step(tracker, self.before, self.sessions)
        tracker.reset()
        self.assertEqual(len(step(tracker, self.before, self.sessions)), len(self.before))


def one(pane, **changes):
    from dataclasses import replace
    return replace(pane, **changes)


class DeskStates(unittest.TestCase):
    """One case per state row of the KOVAN desk (docs/desk.md:108-114) and the unread mark."""

    def setUp(self):
        self.base = panes("list-before.json")[2]  # %2, a codex pane
        self.tracker = badges.Tracker()
        self.sessions = {badges.pane_number(self.base.id): "s"}

    def label(self, pane, unread=frozenset()):
        (action,) = self.tracker.plan((pane,), self.sessions, unread)
        self.tracker.reset()
        return action.badge.split("\n")[-1], action.color

    def check(self, state, text, agent="codex"):
        label, color = self.label(one(self.base, state=state, agent=agent))
        self.assertEqual(label, text)
        self.assertIsNotNone(color)
        return color

    def test_state_working_l108(self):
        self.assertEqual(self.check("working", "Working"), STYLES["working"].color)

    def test_state_idle_l109(self):
        self.assertEqual(self.check("idle", "STANDBY"), STYLES["idle"].color)

    def test_state_done_l110(self):
        self.assertEqual(self.check("done", "Done"), STYLES["done"].color)

    def test_state_blocked_l111(self):
        self.assertEqual(self.check("blocked", "APPROVAL"), STYLES["blocked"].color)

    def test_state_unknown_l112(self):
        self.assertEqual(self.check("unknown", "Unknown"), STYLES["unknown"].color)

    def test_state_shell_l113(self):
        color = self.check("unknown", "Shell", agent=None)
        self.assertNotEqual(color, STYLES["unknown"].color)
        # a recognized agent in an unknown state is never called a shell
        self.assertEqual(self.check("unknown", "Unknown", agent="claude"), STYLES["unknown"].color)

    def test_state_down_l114(self):
        self.assertEqual(self.check("down", "Down", agent=None), STYLES["down"].color)

    def test_unread_mark(self):
        pane = one(self.base, state="idle")
        plain, _ = self.label(pane)
        marked, _ = self.label(pane, frozenset({pane.id}))
        self.assertEqual(marked, plain + badges.UNREAD)
        # reading the mark away restyles the session once, then stays quiet
        tracker = badges.Tracker()
        step(tracker, (pane,), self.sessions, frozenset({pane.id}))
        self.assertEqual(len(step(tracker, (pane,), self.sessions)), 1)
        self.assertEqual(step(tracker, (pane,), self.sessions), ())


if __name__ == "__main__":
    unittest.main()
