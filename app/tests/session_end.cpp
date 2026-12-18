// SPDX-License-Identifier: MIT
// The end of the user's session (mitcad#5442): the system's question writes
// the recovery copies without ending anything; the session's end (Windows'
// WM_ENDSESSION, or a quit after the session manager's save request) writes
// them to be kept and makes windows close without questions; a cancelled
// end and a plain quit ask as before.
#include "UnitTests.hpp"
#include "framework/SessionEnd.hpp"

#include <cstdio>

int sessionEndTests() {
  using namespace mitcad;
  using win::SessionMessage;
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "session end: %s\n", message);
      ++failures;
    }
  };
  int writes = 0;
  int kept = 0;
  session_end::resetForTests();
  session_end::install([&writes, &kept](bool ending) {
    ++writes;
    kept += ending ? 1 : 0;
  });
  check(!session_end::ending(), "a running session is not ending");

  session_end::quitArrived();
  check(!session_end::ending() && writes == 0, "a plain quit asks as before");

  session_end::handle(SessionMessage::Query);
  check(writes == 1 && kept == 0, "the system's question writes the copies, not kept yet");
  check(!session_end::ending(), "the system's question ends nothing");
  session_end::handle(SessionMessage::Query);
  check(writes == 2 && kept == 0, "the question to another window writes again (unchanged designs skip it)");

  session_end::handle(SessionMessage::Continues);
  check(!session_end::ending(), "a cancelled end goes on");
  session_end::quitArrived();
  check(!session_end::ending(), "a quit after a cancelled end asks as before");

  session_end::handle(SessionMessage::Query);
  session_end::quitArrived();
  check(session_end::ending(), "a quit after the session manager's save request ends the session");
  check(kept == 1, "the session's end keeps the copies");

  session_end::handle(SessionMessage::Continues);
  const int before = writes;
  session_end::handle(SessionMessage::Ends);
  check(session_end::ending() && writes == before + 1 && kept == 2, "the system's end writes the copies to keep");
  session_end::handle(SessionMessage::Ends);
  check(writes == before + 1, "the end told to another window writes nothing more");
  session_end::handle(SessionMessage::None);
  check(session_end::ending(), "other messages change nothing");

  session_end::resetForTests();
  check(!session_end::ending(), "reset for the other tests");
  return failures;
}
MITCAD_UNIT_TEST(sessionEndTests);
