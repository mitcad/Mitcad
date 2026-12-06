// SPDX-License-Identifier: MIT
// What a tutorial page may make MitCad do (mitcad#2615,
// webbrowser/TutorialPageRules.hpp): a page's text in the log cut and with
// its line breaks and direction marks escaped, so that it cannot make a
// line look like MitCad's own; the bridge's calls at most 20 a second, 4
// of each in flight and none larger than 4 MB; a scripted click only for
// the key of the link MitCad asked about; only http and https links go to
// the system's browser.
#include "UnitTests.hpp"
#include "webbrowser/TutorialPageRules.hpp"

#include <cstdio>

#include <QChar>
#include <QPoint>
#include <QSize>
#include <QString>
#include <QUrl>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "tutorial_page_rules.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expression) check((expression), #expression, __LINE__)

namespace rules = mitcad::tutorialrules;

void logTextTests() {
  // A forged second line, a tab and a backslash: one line, readable.
  CHECK(rules::logSafeText(QStringLiteral("done\nGuide: step x done"), 100) == QStringLiteral("done\\nGuide: step x done"));
  CHECK(rules::logSafeText(QStringLiteral("a\tb\\c\r"), 100) == QStringLiteral("a\\tb\\\\c\\r"));
  // A direction override and an escape character as escapes.
  const QString turned = QStringLiteral("ok ") + QChar(0x202E) + QStringLiteral("txt") + QChar(0x1B);
  CHECK(rules::logSafeText(turned, 100) == QStringLiteral("ok \\u{202e}txt\\u{1b}"));
  // Plain text, accents and quotes stay as they are.
  const QString plain = QStringLiteral("done extrude {\"started\":\"solid.extrude\"} ") + QChar(0xE4);
  CHECK(rules::logSafeText(plain, 100) == plain);
  // A long text is cut, with its length.
  const QString cut = rules::logSafeText(QString(500, QLatin1Char('x')), 10);
  CHECK(cut.startsWith(QString(10, QLatin1Char('x'))));
  CHECK(cut.endsWith(QStringLiteral(" (500 characters)")));
  CHECK(cut.size() < 40);
  // Never half a character outside the Basic Multilingual Plane.
  const QString emoji = QStringLiteral("a") + QString::fromUcs4(U"\U0001F600") + QStringLiteral("b");
  CHECK(!rules::logSafeText(emoji, 2).at(1).isHighSurrogate());
}

void limiterTests() {
  rules::BridgeLimiter limiter;
  QString reason;
  // At most 4 of a call in flight (a page's Promise.all of two queries is
  // fine): the fifth state waits for an answer.
  for (int i = 0; i < 4; ++i) {
    CHECK(limiter.admit(QStringLiteral("state"), 10, 0, &reason));
  }
  CHECK(!limiter.admit(QStringLiteral("state"), 10, 1, &reason));
  CHECK(reason.contains(QStringLiteral("still being answered")));
  limiter.finished(QStringLiteral("state"));
  CHECK(limiter.admit(QStringLiteral("state"), 10, 2, &reason));
  for (int i = 0; i < 4; ++i) {
    limiter.finished(QStringLiteral("state"));
  }
  // At most 20 a second (5 counted so far), then again a second later.
  for (int i = 0; i < 15; ++i) {
    CHECK(limiter.admit(QStringLiteral("call%1").arg(i), 10, 100, &reason));
  }
  CHECK(!limiter.admit(QStringLiteral("query"), 10, 500, &reason));
  CHECK(reason.contains(QStringLiteral("20 a second")));
  CHECK(limiter.admit(QStringLiteral("query"), 10, 1100, &reason));
  // A request larger than 4 MB.
  rules::BridgeLimiter fresh;
  CHECK(!fresh.admit(QStringLiteral("demonstrate"), rules::kBridgeRequestBytes + 1, 0, &reason));
  CHECK(reason.contains(QStringLiteral("4 MB")));
  CHECK(fresh.admit(QStringLiteral("demonstrate"), rules::kBridgeRequestBytes, 0, &reason));
}

void linkTests() {
  const QString key = rules::newClickKey();
  CHECK(key.size() == 32);
  CHECK(key != rules::newClickKey());
  const QString script = rules::linkAtScript(QStringLiteral("Next'); alert(1); ('"), key);
  // The text stays a string of the script; the key is in its answer.
  CHECK(script.contains(QStringLiteral("[\"Next'); alert(1); ('\"]")));
  CHECK(script.contains(QStringLiteral("'mitcad:linkat:") + key + QStringLiteral(":'")));
  // The page says the size it is laid out for (mitcad#3423).
  CHECK(script.contains(QStringLiteral("window.innerWidth")) && script.contains(QStringLiteral("window.innerHeight")));
  int x = 0;
  int y = 0;
  QSize page;
  QString href;
  CHECK(rules::parseLinkAt(QStringLiteral("mitcad:linkat:") + key + QStringLiteral(":12,34,360,240,file:///a,b.html"),
                           key, &x, &y, &page, &href));
  CHECK(x == 12 && y == 34 && page == QSize(360, 240) && href == QStringLiteral("file:///a,b.html"));
  // A page's own line: no key, another key, or none asked for.
  CHECK(!rules::parseLinkAt(QStringLiteral("mitcad:linkat:12,34,360,240,https://example.com"), key, &x, &y, &page,
                            &href));
  CHECK(!rules::parseLinkAt(QStringLiteral("mitcad:linkat:") + rules::newClickKey() + QStringLiteral(":1,2,3,4,x"),
                            key, &x, &y, &page, &href));
  CHECK(!rules::parseLinkAt(QStringLiteral("mitcad:linkat::1,2,3,4,x"), QString(), &x, &y, &page, &href));
  CHECK(!rules::parseLinkAt(QStringLiteral("mitcad:linkat:") + key + QStringLiteral(":a,2,3,4,x"), key, &x, &y, &page,
                            &href));
  // The line of a script without the page's size.
  CHECK(!rules::parseLinkAt(QStringLiteral("mitcad:linkat:") + key + QStringLiteral(":12,34,x"), key, &x, &y, &page,
                            &href));
  CHECK(!rules::parseLinkAt(QStringLiteral("mitcad:linkat:") + key + QStringLiteral(":12,34,x,y,z"), key, &x, &y,
                            &page, &href));
}

// A clickLink waits for the page laid out for the view's present size
// (mitcad#3423): the tutorial pane's move resizes the view, and a page
// still laid out for its earlier size would get the click beside the link.
void linkClickTests() {
  using Step = rules::LinkClick::Step;
  CHECK(rules::pageFillsView(QSize(360, 240), QSize(360, 240)));
  CHECK(rules::pageFillsView(QSize(359, 242), QSize(360, 240)));
  CHECK(!rules::pageFillsView(QSize(1004, 400), QSize(360, 240)));
  CHECK(!rules::pageFillsView(QSize(360, 300), QSize(360, 240)));
  CHECK(!rules::pageFillsView(QSize(), QSize(360, 240)));

  rules::LinkClick click;
  QPoint at;
  QString detail;
  // None under way: every line is someone else's.
  CHECK(click.key().isEmpty() && click.script().isEmpty());
  CHECK(click.take(QStringLiteral("mitcad:nolink:Next"), QSize(360, 240), 0, &at, &detail) == Step::Ignored);

  const QString script = click.start(QStringLiteral("Go to the right"), true, 1000);
  const QString key = click.key();
  CHECK(key.size() == 32);
  CHECK(script == click.script() && script.contains(key) && script.contains(QStringLiteral("button")));
  const auto line = [&key](const QString& rest) { return QStringLiteral("mitcad:linkat:") + key + rest; };
  // Another key's line, a page's own one: nothing.
  CHECK(click.take(QStringLiteral("mitcad:linkat:") + rules::newClickKey() + QStringLiteral(":5,6,360,240,x"),
                   QSize(360, 240), 1000, &at, &detail) == Step::Ignored);
  // Laid out for the pane's earlier size: asked again (said once), the
  // same key, no click.
  CHECK(click.take(line(QStringLiteral(":180,120,1004,456,#")), QSize(360, 240), 1100, &at, &detail) == Step::Wait);
  CHECK(detail.contains(QStringLiteral("1004x456")) && detail.contains(QStringLiteral("360x240")));
  CHECK(click.key() == key && click.script() == script);
  CHECK(click.take(line(QStringLiteral(":180,120,1004,456,#")), QSize(360, 240), 1200, &at, &detail) == Step::Again);
  // Laid out for the view's size: the click, once.
  CHECK(click.take(line(QStringLiteral(":70,200,360,240,file:///p.html#")), QSize(360, 240), 1300, &at, &detail) ==
        Step::Click);
  CHECK(at == QPoint(70, 200) && detail == QStringLiteral("file:///p.html#"));
  CHECK(click.key().isEmpty() && click.script().isEmpty());
  CHECK(click.take(line(QStringLiteral(":70,200,360,240,file:///p.html#")), QSize(360, 240), 1400, &at, &detail) ==
        Step::Ignored);

  // A page that never takes the view's size: no click after kLinkWaitMs.
  click.start(QStringLiteral("Next"), false, 0);
  const QString late = QStringLiteral("mitcad:linkat:") + click.key() + QStringLiteral(":1,2,800,600,x");
  CHECK(click.take(late, QSize(360, 240), rules::kLinkWaitMs - 1, &at, &detail) == Step::Wait);
  CHECK(click.take(late, QSize(360, 240), rules::kLinkWaitMs, &at, &detail) == Step::Late);
  CHECK(click.key().isEmpty());

  // No such link: the click ends.
  click.start(QStringLiteral("Missing"), false, 0);
  CHECK(click.take(QStringLiteral("mitcad:nolink:Missing"), QSize(360, 240), 10, &at, &detail) == Step::NoLink);
  CHECK(detail == QStringLiteral("Missing") && click.key().isEmpty());

  // A new click replaces the one under way: the old key's line is nothing.
  click.start(QStringLiteral("One"), false, 0);
  const QString first = click.key();
  click.start(QStringLiteral("Two"), false, 0);
  CHECK(click.key() != first);
  CHECK(click.take(QStringLiteral("mitcad:linkat:") + first + QStringLiteral(":1,2,360,240,x"), QSize(360, 240), 10,
                   &at, &detail) == Step::Ignored);
}

void webLinkTests() {
  CHECK(rules::webLinkAddress(QUrl(QStringLiteral("https://example.com/page"))));
  CHECK(rules::webLinkAddress(QUrl(QStringLiteral("HTTP://example.com"))));
  CHECK(!rules::webLinkAddress(QUrl(QStringLiteral("file:///home/user/design.mitcad"))));
  CHECK(!rules::webLinkAddress(QUrl(QStringLiteral("javascript:alert(1)"))));
  CHECK(!rules::webLinkAddress(QUrl(QStringLiteral("data:text/html,hello"))));
  CHECK(!rules::webLinkAddress(QUrl(QStringLiteral("mailto:someone@example.com"))));
  CHECK(!rules::webLinkAddress(QUrl()));
}

} // namespace

int tutorialPageRulesTests() {
  logTextTests();
  limiterTests();
  linkTests();
  linkClickTests();
  webLinkTests();
  return failures;
}
MITCAD_UNIT_TEST(tutorialPageRulesTests);
