// SPDX-License-Identifier: MIT
// The Parameters window's message line after the empty row's draft is typed
// in again (mitcad#3049, GitHub mitcad/Mitcad#1070,
// browser/ParameterDraftMessage.hpp): the draft's own refusal goes once the
// draft changes, so a corrected name leaves no obsolete reason behind; a
// line of another row's, a newer one and a problem shown while the
// expression is typed stay; with no message of the draft's nothing changes.
#include "UnitTests.hpp"
#include "browser/ParameterDraftMessage.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "parameter_draft_message.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::messageAfterDraftEdit;

int parameterDraftMessageTests() {
  const QString refused = QStringLiteral("New parameter my width: the name is not valid");

  // The reported case: a two-word name refused, the name corrected and the
  // cell left with Tab; the line still says the draft's refusal, so it goes.
  CHECK(messageAfterDraftEdit(refused, refused).isEmpty());

  // A cancel of the draft's command is the draft's message too.
  const QString cancelled = QStringLiteral("width: the change was canceled.");
  CHECK(messageAfterDraftEdit(cancelled, cancelled).isEmpty());

  // A message of another row's (a refused rename of a saved parameter) put
  // there after the draft's refusal stays.
  const QString otherRow = QStringLiteral("depth: the name is taken");
  CHECK(messageAfterDraftEdit(otherRow, refused) == otherRow);

  // A problem shown while the draft's expression is typed describes the
  // draft as it is now: it stays.
  const QString typing = QStringLiteral("The expression ends too early");
  CHECK(messageAfterDraftEdit(typing, refused) == typing);

  // An empty line stays empty.
  CHECK(messageAfterDraftEdit(QString(), refused).isEmpty());

  // A draft with no message of its own (never refused) leaves the line as
  // it is, even an empty one.
  CHECK(messageAfterDraftEdit(otherRow, QString()) == otherRow);
  CHECK(messageAfterDraftEdit(QString(), QString()).isEmpty());

  // Only the whole line is the draft's: a longer line that starts with it
  // is another message.
  const QString longer = refused + QStringLiteral(" (and more)");
  CHECK(messageAfterDraftEdit(longer, refused) == longer);

  return failures;
}

} // namespace

MITCAD_UNIT_TEST(parameterDraftMessageTests);
