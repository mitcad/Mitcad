# SPDX-License-Identifier: MIT
"""The time scale of a slower machine for the cli tests in Python (mitcad#2683).

MITCAD_TEST_TIME_SCALE, a whole number from 1 to 100 (1 when unset or
empty), says how many times longer than on the usual machines the tests may
take on the machine that runs them. The ctests' timeouts take it when the
build is configured (cmake/TestTimeScale.cmake); a test's own limits inside
its ctest's take it here, so that a slower machine's full check does not
fail on a time limit alone while its ctest's timeout is already that many
times as long:

    import test_time_scale

    TIMEOUT = test_time_scale.limit(600)  # a run's subprocess timeout
    check(test_time_scale.within(took, 1.0, "the pick asked again"), ...)

`within` prints, when the time is over its limit, "the pick asked again took
1.512 s, over its limit of 1 s (1 s times the time scale 1 of
MITCAD_TEST_TIME_SCALE)", as the C++ helper (tools/test-bundle/
test_time_scale.hpp) and the Rust crate (core/test-time) do; the value is
parsed as they parse it. A limit that must stay below a fixed time the test
or the product sets up (a watchdog's 5 s, a connect timeout) keeps its plain
comparison, with a comment that starts "Not times MITCAD_TEST_TIME_SCALE"
(docs/development.md, "A slower machine").

The tests run it beside them (`import test_time_scale`, the script's own
folder is on the path); `test-time-scale-test.py` checks it with the
variable unset and set (cli.test_time_scale, cli.test_time_scale_set).
"""

import os
import re
import sys

VARIABLE = "MITCAD_TEST_TIME_SCALE"
MAX = 100
_WHOLE = re.compile(r"[1-9][0-9]*")


def parse(value):
    """The factor a value of the variable gives: 1 for None or an empty one;
    ValueError for anything but a whole number from 1 to MAX written
    without a sign, spaces or leading zeros."""
    if value is None or value == "":
        return 1
    if _WHOLE.fullmatch(value) is None or int(value) > MAX:
        raise ValueError(f'{VARIABLE} must be a whole number from 1 to {MAX}, not "{value}"')
    return int(value)


_factor = None


def factor():
    """The factor of this process's environment, read once; a value parse
    does not take stops the test with the reason."""
    global _factor
    if _factor is None:
        try:
            _factor = parse(os.environ.get(VARIABLE))
        except ValueError as error:
            sys.exit(str(error))
    return _factor


def limit(written):
    """A limit as written in a test, in seconds, times the factor (an int
    stays an int, so that a message prints "1800 s")."""
    return written * factor()


def seconds_text(seconds):
    """Seconds as a short number: 8, 0.25, 1.5 (as C's %g)."""
    return f"{seconds:g}"


def over_limit(seconds, written, scale, what):
    """None when `seconds` is under the limit as written times `scale`,
    else the message that names what took how long and which limit
    applied."""
    applied = written * scale
    if seconds < applied:
        return None
    return (f"{what} took {seconds:.3f} s, over its limit of {seconds_text(applied)} s "
            f"({seconds_text(written)} s times the time scale {scale} of {VARIABLE})")


def within(seconds, written, what):
    """Whether `seconds` is under the limit as written times the factor of
    the environment; when not, prints which limit applied."""
    message = over_limit(seconds, written, factor(), what)
    if message is not None:
        print(message, flush=True)
    return message is None
