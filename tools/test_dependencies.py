from datetime import date
import unittest

from check_dependencies import check_policy


class CalendarPolicy(unittest.TestCase):
    def test_last_permitted_day_and_first_expired_day(self):
        advisory = "RUSTSEC-2026-0543"
        for entry in (advisory, {"id": advisory, "reason": "Calendar compatibility"}):
            with self.subTest(entry=entry):
                policy = {"advisories": {"ignore": [entry]}}
                check_policy(policy, date(2027, 1, 31))
                with self.assertRaisesRegex(ValueError, "expired on 2027-02-01 UTC"):
                    check_policy(policy, date(2027, 2, 1))

    def test_exception_stays_expired_until_removed(self):
        policy = {"advisories": {"yanked": "deny", "ignore": ["RUSTSEC-2026-0543"]}}
        with self.assertRaisesRegex(ValueError, "RUSTSEC-2026-0543"):
            check_policy(policy, date(2028, 2, 29))
        del policy["advisories"]["ignore"]
        check_policy(policy, date(2028, 2, 29))
