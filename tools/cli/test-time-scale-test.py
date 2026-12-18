# SPDX-License-Identifier: MIT
"""Checks the cli tests' time scale helper, test_time_scale.py (mitcad#2683).

Run as `test-time-scale-test.py EXPECTED`: the factor of this process's
environment must be EXPECTED (1 with MITCAD_TEST_TIME_SCALE unset,
cli.test_time_scale; 3 with it set to 3, cli.test_time_scale_set), and
parse, limit, over_limit and within must give what the C++ helper and the
Rust crate give for the same values.
"""

import contextlib
import io
import sys

import test_time_scale as tt

failures = []


def check(condition, message):
    if not condition:
        failures.append(message)


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: test-time-scale-test.py EXPECTED_FACTOR")
    expected = int(sys.argv[1])

    # The environment's factor and the limits it gives.
    check(tt.factor() == expected, f"the factor is {tt.factor()}, not {expected}")
    check(tt.limit(600) == 600 * expected, f"limit(600) is {tt.limit(600)}")
    check(isinstance(tt.limit(600), int), "a whole limit is no longer an int")
    check(tt.limit(0.5) == 0.5 * expected, f"limit(0.5) is {tt.limit(0.5)}")

    # Parsing: none or empty is 1, a whole number from 1 to 100 is itself,
    # anything else is refused with the reason.
    check(tt.parse(None) == 1 and tt.parse("") == 1, "unset or empty is not 1")
    for text, value in (("1", 1), ("3", 3), ("100", 100)):
        check(tt.parse(text) == value, f'"{text}" does not parse as {value}')
    for text in ("0", "101", "03", "-3", "+3", " 3", "3 ", "1.5", "three", "1000"):
        try:
            tt.parse(text)
            failures.append(f'"{text}" was taken')
        except ValueError as error:
            check(str(error) == f'MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not "{text}"',
                  f'"{text}" refused with "{error}"')

    # The failure message names what took how long and which limit applied.
    check(tt.over_limit(7.9, 8.0, 1, "the check") is None, "7.9 s is over 8 s")
    check(tt.over_limit(8.0, 8.0, 1, "the check")
          == "the check took 8.000 s, over its limit of 8 s (8 s times the time scale 1 of MITCAD_TEST_TIME_SCALE)",
          f"the message at 8 s of 8: {tt.over_limit(8.0, 8.0, 1, 'the check')}")
    check(tt.over_limit(20.0, 8.0, 3, "the check") is None, "20 s is over 8 s times 3")
    check(tt.over_limit(1.5121, 0.5, 3, "the pick")
          == "the pick took 1.512 s, over its limit of 1.5 s (0.5 s times the time scale 3 of MITCAD_TEST_TIME_SCALE)",
          f"the message at 1.5121 s of 0.5 times 3: {tt.over_limit(1.5121, 0.5, 3, 'the pick')}")

    # within: the environment's factor, and the message printed only over it.
    printed = io.StringIO()
    with contextlib.redirect_stdout(printed):
        under = tt.within(8.0 * expected - 0.5, 8.0, "the run")
    check(under and printed.getvalue() == "", f"under the limit: {under}, printed {printed.getvalue()!r}")
    printed = io.StringIO()
    with contextlib.redirect_stdout(printed):
        over = tt.within(8.0 * expected, 8.0, "the run")
    wanted = (f"the run took {8.0 * expected:.3f} s, over its limit of {8 * expected} s "
              f"(8 s times the time scale {expected} of MITCAD_TEST_TIME_SCALE)\n")
    check(not over and printed.getvalue() == wanted, f"at the limit: {over}, printed {printed.getvalue()!r}")

    for failure in failures:
        print(f"FAIL {failure}")
    if failures:
        return 1
    print(f"test time scale: ok (factor {expected})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
