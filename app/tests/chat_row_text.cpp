// SPDX-License-Identifier: MIT
// The text of a chat row of the user's own (mitcad#4958,
// agent/ChatRowText.hpp): a message sent with a picture reads on its own
// lines, the message, the pictures line after an empty line and Sent, with
// real line breaks and no backslash; each delivery state on a line of its
// own; a message without pictures or a state shown as it was written.
#include "UnitTests.hpp"
#include "agent/ChatRowText.hpp"

#include <cstdio>

#include <QChar>
#include <QString>
#include <QStringList>

namespace {

using namespace mitcad::agent;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "chat_row_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int chatRowTextTests() {
  failures = 0;
  // The reported case: a message sent with one picture.
  const QString sent = userRowText(QStringLiteral("make this"), 1, QStringLiteral("sent"));
  CHECK(!sent.contains(QLatin1Char('\\')));
  const QStringList lines = sent.split(QLatin1Char('\n'));
  CHECK(lines.size() == 4);
  if (lines.size() == 4) {
    CHECK(lines[0] == QStringLiteral("make this"));
    CHECK(lines[1].isEmpty());
    CHECK(lines[2].contains(QStringLiteral("went with this message")));
    CHECK(lines[2].startsWith(QStringLiteral("1 ")));
    CHECK(lines[3] == QStringLiteral("Sent"));
  }
  // Each delivery state on a line of its own.
  CHECK(userRowText(QStringLiteral("a"), 0, QStringLiteral("uncertain")) == QStringLiteral("a\nDelivery uncertain"));
  CHECK(userRowText(QStringLiteral("a"), 0, QStringLiteral("accepted")) == QStringLiteral("a\nCorrection accepted"));
  CHECK(userRowText(QStringLiteral("a"), 0, QStringLiteral("sent")) == QStringLiteral("a\nSent"));
  // Pictures without a state: the message and the pictures line.
  const QString pictures = userRowText(QStringLiteral("two"), 2, QString());
  CHECK(pictures.startsWith(QStringLiteral("two\n\n2 ")));
  CHECK(!pictures.contains(QLatin1Char('\\')));
  CHECK(pictures.count(QLatin1Char('\n')) == 2);
  // Nothing added: the message as written, its own line breaks kept.
  CHECK(userRowText(QStringLiteral("line one\nline two"), 0, QString()) == QStringLiteral("line one\nline two"));
  CHECK(userRowText(QStringLiteral("plain"), 0, QStringLiteral("unknown")) == QStringLiteral("plain"));
  return failures;
}
MITCAD_UNIT_TEST(chatRowTextTests);
