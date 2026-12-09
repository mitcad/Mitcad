// SPDX-License-Identifier: MIT
// What a tutorial page may make MitCad do (mitcad#2615): see
// TutorialPageRules.hpp.
#include "TutorialPageRules.hpp"

#include <chrono>
#include <cstdlib>

#include <QJsonArray>
#include <QJsonDocument>
#include <QRandomGenerator>
#include <QStringList>

namespace mitcad::tutorialrules {
namespace {

// Characters that turn the text's direction around or mark it.
bool bidiControl(char16_t c) {
  return c == 0x061C || c == 0x200E || c == 0x200F || (c >= 0x202A && c <= 0x202E) || (c >= 0x2066 && c <= 0x2069);
}

} // namespace

QString logSafeText(const QString& text, int maximum) {
  const int limit = maximum < 1 ? 1 : maximum;
  QString cut = text;
  bool shortened = false;
  if (cut.size() > limit) {
    cut.truncate(limit);
    // Not half of a character outside the Basic Multilingual Plane.
    if (!cut.isEmpty() && cut.back().isHighSurrogate()) {
      cut.chop(1);
    }
    shortened = true;
  }
  QString safe;
  safe.reserve(cut.size() + 16);
  for (const QChar character : cut) {
    const char16_t c = character.unicode();
    switch (c) {
    case u'\\': safe += QStringLiteral("\\\\"); continue;
    case u'\n': safe += QStringLiteral("\\n"); continue;
    case u'\r': safe += QStringLiteral("\\r"); continue;
    case u'\t': safe += QStringLiteral("\\t"); continue;
    default: break;
    }
    if (c < 0x20 || (c >= 0x7F && c <= 0x9F) || c == 0x2028 || c == 0x2029 || bidiControl(c)) {
      safe += QStringLiteral("\\u{%1}").arg(static_cast<unsigned>(c), 0, 16);
      continue;
    }
    safe += character;
  }
  if (shortened) {
    safe += QStringLiteral("%1 (%2 characters)").arg(QChar(0x2026)).arg(text.size());
  }
  return safe;
}

bool BridgeLimiter::admit(const QString& name, qint64 bytes, qint64 nowMs, QString* reason) {
  if (bytes > kBridgeRequestBytes) {
    *reason = QStringLiteral("The call is larger than %1 MB").arg(kBridgeRequestBytes / (1024 * 1024));
    return false;
  }
  while (!m_recent.empty() && nowMs - m_recent.front() >= 1000) {
    m_recent.pop_front();
  }
  if (static_cast<int>(m_recent.size()) >= kBridgeCallsPerSecond) {
    *reason = QStringLiteral("Too many calls: at most %1 a second").arg(kBridgeCallsPerSecond);
    return false;
  }
  if (m_flying[name] >= kBridgeCallsWaiting) {
    *reason = QStringLiteral("%1 calls of the same kind are still being answered; call again once they are")
                  .arg(kBridgeCallsWaiting);
    return false;
  }
  m_recent.push_back(nowMs);
  ++m_flying[name];
  return true;
}

void BridgeLimiter::finished(const QString& name) {
  const auto it = m_flying.find(name);
  if (it == m_flying.end()) {
    return;
  }
  if (--it->second <= 0) {
    m_flying.erase(it);
  }
}

bool scriptedClicksAllowed() { return !qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT"); }

QString newClickKey() {
  QRandomGenerator* random = QRandomGenerator::system();
  return QStringLiteral("%1%2")
      .arg(random->generate64(), 16, 16, QLatin1Char('0'))
      .arg(random->generate64(), 16, 16, QLatin1Char('0'));
}

QString linkAtScript(const QString& text, const QString& key, bool buttons) {
  // The text as a JSON string inside an array, so that any character in it
  // stays a string; the answer comes back through the page's log. The point
  // is the middle of the link's first line box: a link wrapped over two
  // lines in a narrow pane (Docked) has the middle of its bounding box on
  // the line between them, beside the short second line's text, and a click
  // there misses the link.
  const QString quoted = QString::fromUtf8(QJsonDocument(QJsonArray{text}).toJson(QJsonDocument::Compact));
  const QString found = buttons ? QStringLiteral("document.querySelectorAll('a[href],button')")
                                : QStringLiteral("document.links");
  return QStringLiteral("(function(t){var a=Array.prototype.find.call(%3,function(l){"
                        "return l.textContent.indexOf(t)>=0||(l.href||'').indexOf(t)>=0;});"
                        "if(!a){console.log('mitcad:nolink:'+t);return;}"
                        "a.scrollIntoView({block:'center'});var r=Array.prototype.find.call(a.getClientRects(),"
                        "function(b){return b.width>0&&b.height>0;})||a.getBoundingClientRect();"
                        "console.log('mitcad:linkat:%2:'+Math.round(r.left+r.width/2)+','+"
                        "Math.round(r.top+r.height/2)+','+window.innerWidth+','+window.innerHeight+','+"
                        "(a.href||a.textContent));})(%1[0])")
      .arg(quoted, key, found);
}

bool parseLinkAt(const QString& message, const QString& key, int* x, int* y, QSize* page, QString* href) {
  if (key.isEmpty()) {
    return false;
  }
  const QString prefix = QStringLiteral("mitcad:linkat:") + key + QLatin1Char(':');
  if (!message.startsWith(prefix)) {
    return false;
  }
  const QStringList parts = message.mid(prefix.size()).split(QLatin1Char(','));
  if (parts.size() < 5) {
    return false;
  }
  bool xOk = false;
  bool yOk = false;
  bool widthOk = false;
  bool heightOk = false;
  *x = parts.at(0).toInt(&xOk);
  *y = parts.at(1).toInt(&yOk);
  const int width = parts.at(2).toInt(&widthOk);
  const int height = parts.at(3).toInt(&heightOk);
  *page = QSize(width, height);
  *href = parts.mid(4).join(QLatin1Char(','));
  return xOk && yOk && widthOk && heightOk;
}

bool pageFillsView(const QSize& page, const QSize& view) {
  return page.isValid() && view.isValid() && std::abs(page.width() - view.width()) <= kLinkSizeSlack &&
         std::abs(page.height() - view.height()) <= kLinkSizeSlack;
}

qint64 monotonicMs() {
  return static_cast<qint64>(
      std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now().time_since_epoch())
          .count());
}

QString LinkClick::start(const QString& text, bool buttons, qint64 nowMs) {
  m_key = newClickKey();
  m_text = text;
  m_buttons = buttons;
  m_startMs = nowMs;
  m_waited = false;
  return script();
}

QString LinkClick::script() const { return m_key.isEmpty() ? QString() : linkAtScript(m_text, m_key, m_buttons); }

LinkClick::Step LinkClick::take(const QString& message, const QSize& view, qint64 nowMs, QPoint* at,
                                QString* detail) {
  if (m_key.isEmpty()) {
    return Step::Ignored;
  }
  static const QString noLink = QStringLiteral("mitcad:nolink:");
  if (message.startsWith(noLink)) {
    *detail = message.mid(noLink.size());
    m_key.clear();
    return Step::NoLink;
  }
  int x = 0;
  int y = 0;
  QSize page;
  QString href;
  if (!parseLinkAt(message, m_key, &x, &y, &page, &href)) {
    return Step::Ignored;
  }
  if (pageFillsView(page, view)) {
    *at = QPoint(x, y);
    *detail = href;
    m_key.clear();
    return Step::Click;
  }
  *detail = QStringLiteral("the page is laid out for %1x%2, the view is %3x%4")
                .arg(page.width())
                .arg(page.height())
                .arg(view.width())
                .arg(view.height());
  if (nowMs - m_startMs >= kLinkWaitMs) {
    m_key.clear();
    return Step::Late;
  }
  if (!m_waited) {
    m_waited = true;
    return Step::Wait;
  }
  return Step::Again;
}

bool webLinkAddress(const QUrl& url) {
  const QString scheme = url.scheme().toLower();
  return url.isValid() && (scheme == QLatin1String("http") || scheme == QLatin1String("https")) &&
         !url.host().isEmpty();
}

int isolationToInt(const BrowserIsolation& isolation) {
  return static_cast<int>(isolation.sandbox) + (isolation.softwareWebgl ? kSoftwareWebglFlag : 0);
}

BrowserIsolation isolationFromInt(int value) {
  BrowserIsolation isolation;
  if (value < 0 || (value & ~(kSoftwareWebglFlag | 0xff)) != 0) {
    return isolation;
  }
  const int sandbox = value & 0xff;
  if (sandbox > static_cast<int>(BrowserSandbox::Unavailable)) {
    return isolation;
  }
  isolation.sandbox = static_cast<BrowserSandbox>(sandbox);
  isolation.softwareWebgl = (value & kSoftwareWebglFlag) != 0;
  return isolation;
}

TutorialOpening tutorialOpening(TutorialTrust trust, const BrowserIsolation& isolation, bool testAllowsUnsandboxed) {
  if (trust == TutorialTrust::PublicRepository) {
    return TutorialOpening::Allowed;
  }
  // Refusals that trust does not lift: an old component, WebGL in software.
  if (isolation.sandbox == BrowserSandbox::Unknown) {
    return TutorialOpening::RefusedOldModule;
  }
  if (isolation.softwareWebgl) {
    return TutorialOpening::RefusedSoftwareWebgl;
  }
  if (isolation.sandbox == BrowserSandbox::On) {
    return TutorialOpening::Allowed;
  }
  if (trust == TutorialTrust::TrustedByUser) {
    return TutorialOpening::AllowedTrusted;
  }
  return testAllowsUnsandboxed ? TutorialOpening::AllowedForTest : TutorialOpening::RefusedNotTrusted;
}

bool unsandboxedTutorialsAllowedForTest() {
  return scriptedClicksAllowed() && qEnvironmentVariable("MITCAD_TEST_UNSANDBOXED_TUTORIALS") == QLatin1String("1");
}

QString tutorialOpeningWords(TutorialOpening opening) {
  switch (opening) {
  case TutorialOpening::Allowed:
    return QStringLiteral("allowed");
  case TutorialOpening::AllowedTrusted:
    return QStringLiteral("allowed without the sandbox: the user trusts its source");
  case TutorialOpening::AllowedForTest:
    return QStringLiteral("allowed without the sandbox for a test (MITCAD_TEST_UNSANDBOXED_TUTORIALS)");
  case TutorialOpening::RefusedOldModule:
    return QStringLiteral("refused: the web browser component is too old to tell its sandbox");
  case TutorialOpening::RefusedNotTrusted:
    return QStringLiteral("refused: the web browser runs without its sandbox here and the source is not trusted");
  case TutorialOpening::RefusedSoftwareWebgl:
    return QStringLiteral("refused: the web browser runs with WebGL in software in this run");
  }
  return QString();
}

} // namespace mitcad::tutorialrules
