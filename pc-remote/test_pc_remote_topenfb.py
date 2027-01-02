# -*- coding: utf-8 -*-
"""管理者の権限のサーバーから Windows Terminal が普段の権限で起きない（deelev）時は、PowerShell のウィンドウで開き直す試験（本物のウィンドウは出さない）。"""
import unittest
from unittest import mock

import pc_remote as pr


class FakeApi:
    def __init__(self, fail_wt=True, fail_all=False):
        self.calls = []
        self.fail_wt, self.fail_all = fail_wt, fail_all

    def open_window(self, cmd, cwd, env, console):
        self.calls.append((cmd, console))
        if self.fail_all or (self.fail_wt and not console):
            raise pr.TermSpawnError("deelev", "integrity")
        return 1234


class TopenFallbackTest(unittest.TestCase):
    def run_with(self, api, wt="C:/x/WindowsApps/wt.exe"):
        with mock.patch.object(pr, "IS_WIN", True), mock.patch.dict(pr._TERM_API, {"api": api}), \
                mock.patch.object(pr, "topen_wt", lambda *a, **k: wt), \
                mock.patch.object(pr, "term_pwsh", lambda *a, **k: "C:/Program Files/PowerShell/7/pwsh.exe"), \
                mock.patch.object(pr, "agent_env", lambda: {}):
            return pr.topen_spawn(["claude", "--resume", "x"], "C:/Users/u")

    def test_wt_that_wakes_up_elevated_falls_back_to_a_powershell_window(self):
        api = FakeApi()
        self.assertEqual(self.run_with(api), "pwsh")
        self.assertEqual([c for _, c in api.calls], [False, True], "Windows Terminal → PowerShell の窓の順")

    def test_wt_that_works_is_used_as_before(self):
        api = FakeApi(fail_wt=False)
        self.assertEqual(self.run_with(api), "wt")
        self.assertEqual(len(api.calls), 1)

    def test_no_wt_opens_powershell_directly_and_a_failure_there_is_raised(self):
        api = FakeApi(fail_all=True)
        with self.assertRaises(pr.TermSpawnError):
            self.run_with(api, wt=None)
        self.assertEqual(len(api.calls), 1, "PowerShell で落ちたら開き直さない")

    def test_both_failing_raises_deelev(self):
        api = FakeApi(fail_all=True)
        with self.assertRaises(pr.TermSpawnError) as cm:
            self.run_with(api)
        self.assertEqual(cm.exception.word, "deelev")
        self.assertEqual(len(api.calls), 2)


if __name__ == "__main__":
    unittest.main()
