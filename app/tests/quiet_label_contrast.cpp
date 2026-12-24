// SPDX-License-Identifier: MIT
// The quiet texts outside Preferences can be read in the light and the dark
// theme (mitcad#6415; docs/ui/window.md: text at least 4.5:1). A disabled
// label's text is far below that:
//   1. the message history's text of an empty list, as the widget shows it;
//   2. every label in the sources of the chat, the community picker, the
//      policy dialog, the drawing workspace, the message band and the Make
//      card (most need the application's windows, which this test does not
//      have): none is disabled but the ones of disabledOnPurpose, the
//      quiet ones are in a theme color, and a label in a theme color has at
//      least 4.5:1 on what it is shown on, the see-through Floating card
//      over every view background included. In the chat and the Make card,
//      which such a card can hold, the quiet ones take the layout's role
//      (quietTextRole, measured in both layouts), no fixed one (mitcad#6455);
//   3. the check of the sources finds each of those faults in a sample.
// The notes of Preferences are mitcad#6413's.
#include "UnitTests.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/MessageBand.hpp"
#include "framework/Theme.hpp"

#include <cstdio>
#include <initializer_list>
#include <vector>

#include <QApplication>
#include <QColor>
#include <QFile>
#include <QIODevice>
#include <QLabel>
#include <QList>
#include <QPalette>
#include <QRect>
#include <QRegularExpression>
#include <QRegularExpressionMatch>
#include <QRegularExpressionMatchIterator>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QWidget>
#include <QtGlobal>

namespace {

int failures = 0;

void check(bool condition, const QString& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "quiet_label_contrast.cpp:%d: check failed: %s\n", line, qPrintable(what));
    ++failures;
  }
}

using namespace mitcad;

constexpr double kTextContrast = 4.5;

// What a source's labels are shown on.
enum class Shown {
  Solid,      // a window, a panel or a list
  SeeThrough, // these, or a Floating card over the view
};

struct Source {
  const char* path; // under app/
  Shown shown;
  QStringList quiet; // its quiet labels (mitcad#6415)
};

const std::vector<Source>& sources() {
  static const std::vector<Source> all = {
      {"agent/ChatPanel.cpp",
       Shown::SeeThrough,
       {QStringLiteral("m_model"), QStringLiteral("m_effort"), QStringLiteral("label")}},
      {"cloud/CommunityPicker.cpp", Shown::Solid, {QStringLiteral("m_status"), QStringLiteral("m_line")}},
      {"browser/PolicyDialog.cpp",
       Shown::Solid,
       {QStringLiteral("explanation"), QStringLiteral("m_movementExplanation")}},
      {"drawings/DrawingWorkspace.cpp", Shown::Solid, {QStringLiteral("label")}},
      {"framework/MessageBand.cpp", Shown::Solid, {QStringLiteral("none")}},
      {"print/MakeBodyCard.cpp", Shown::SeeThrough, {QStringLiteral("none")}},
  };
  return all;
}

// A label left disabled on purpose: the label of a control that is off, not
// a text to be read.
struct DisabledOnPurpose {
  QString path;
  QString label;
  QString reason;
};

// None today. A new one is a line here, with its reason.
const std::vector<DisabledOnPurpose>& disabledOnPurpose() {
  static const std::vector<DisabledOnPurpose> all = {};
  return all;
}

QColor over(const QColor& top, const QColor& below) {
  const double a = top.alphaF();
  const auto mix = [a](int above, int under) { return qRound(a * above + (1.0 - a) * under); };
  return QColor(mix(top.red(), below.red()), mix(top.green(), below.green()), mix(top.blue(), below.blue()));
}

std::vector<QColor> surfaces(Shown shown, bool dark) {
  std::vector<QColor> all = {themeColor(ColorRole::Window, dark), themeColor(ColorRole::Surface, dark),
                             themeColor(ColorRole::Raised, dark)};
  if (shown == Shown::SeeThrough) {
    // The card's material over the view's backgrounds: white, the presets'
    // extremes and black.
    const QColor card = cardFillColor(themePalette(dark));
    for (const QColor& view : {QColor(0xff, 0xff, 0xff), QColor(0xf7, 0xf8, 0xfa), QColor(0x3b, 0x42, 0x4d),
                               QColor(0x1c, 0x20, 0x27), QColor(0x00, 0x00, 0x00)}) {
      all.push_back(over(card, view));
    }
  }
  return all;
}

QString themeName(bool dark) { return dark ? QStringLiteral("dark theme") : QStringLiteral("light theme"); }

// Item 1.
void historyTests(bool dark) {
  const QPalette before = QApplication::palette();
  QApplication::setPalette(themePalette(dark));
  for (const MessageHistory::Scope scope : {MessageHistory::Scope::All, MessageHistory::Scope::Warnings}) {
    QWidget window;
    window.resize(800, 600);
    const MessageCenter center;
    MessageHistory history(center, &window, scope);
    history.open(QRect(300, 560, 100, 20), nullptr);
    const auto* rows = history.findChild<QWidget*>(QStringLiteral("messageHistoryRows"));
    const QList<QLabel*> labels = rows != nullptr ? rows->findChildren<QLabel*>() : QList<QLabel*>();
    check(labels.size() == 1, QStringLiteral("an empty list has one text, not %1").arg(labels.size()), __LINE__);
    for (const QLabel* label : labels) {
      const QString what = QStringLiteral("\"%1\", %2").arg(label->text(), themeName(dark));
      check(label->isEnabled(), what + QStringLiteral(": is not a disabled label"), __LINE__);
      static const QRegularExpression color(QStringLiteral("color:\\s*(#[0-9a-fA-F]{6})"));
      const QRegularExpressionMatch match = color.match(label->styleSheet());
      check(match.hasMatch(), what + QStringLiteral(": has a theme color"), __LINE__);
      const QColor ink(match.captured(1));
      const QColor surface = history.palette().color(QPalette::Active, history.backgroundRole());
      const double ratio = match.hasMatch() ? contrastRatio(ink, surface) : 0.0;
      check(ratio >= kTextContrast,
            QStringLiteral("%1: %2 on %3 has %4:1").arg(what, ink.name(), surface.name()).arg(ratio, 0, 'f', 2),
            __LINE__);
    }
    history.dismiss();
  }
  QApplication::setPalette(before);
}

struct LabelCheck {
  QSet<QString> disabled; // the disabled labels
  QSet<QString> colored;  // the labels in a theme color
  QSet<QString> fixed;    // the see-through card's labels in one quiet role for both layouts
  QStringList faint;      // a line for each color under 4.5:1
};

// A role a label is in, and what it is shown on then.
struct RoleUse {
  ColorRole role;
  Shown shown;
};

// The roles of quietTextRole(): the Floating layout's on what the source
// says, the Docked one's on its solid panels.
std::vector<RoleUse> quietRoles(Shown shown) {
  const ChromeStyle before = chromeStyle();
  setChromeStyle(ChromeStyle::Floating);
  const ColorRole floating = quietTextRole();
  setChromeStyle(ChromeStyle::Docked);
  const ColorRole docked = quietTextRole();
  setChromeStyle(before);
  return {{floating, shown}, {docked, Shown::Solid}};
}

// The labels of `source` (a file with its header).
LabelCheck checkLabels(const QString& source, Shown shown) {
  LabelCheck result;
  // Declared as one, or made as one: a member's declaration is in the
  // header, and a helper may make the label.
  static const QRegularExpression made(QStringLiteral("\\bQLabel\\s*\\*\\s*(\\w+)|\\b(\\w+)\\s*=\\s*new\\s+QLabel\\b"));
  QSet<QString> labels;
  for (QRegularExpressionMatchIterator it = made.globalMatch(source); it.hasNext();) {
    const QRegularExpressionMatch match = it.next();
    labels.insert(match.captured(1).isEmpty() ? match.captured(2) : match.captured(1));
  }
  static const QRegularExpression disabled(
      QStringLiteral("\\b(\\w+)->(?:setEnabled\\(\\s*false\\s*\\)|setDisabled\\(\\s*true\\s*\\))"));
  for (QRegularExpressionMatchIterator it = disabled.globalMatch(source); it.hasNext();) {
    const QString name = it.next().captured(1);
    if (labels.contains(name)) {
      result.disabled.insert(name);
    }
  }
  static const QRegularExpression inRole(
      QStringLiteral("\\bsetRoleStyleSheet\\(\\s*(?:\\w+(?:\\.|->))*(\\w+)\\s*,"
                     "\\s*(?:ColorRole::(\\w+)|quietTextRole\\(\\))"));
  for (QRegularExpressionMatchIterator it = inRole.globalMatch(source); it.hasNext();) {
    const QRegularExpressionMatch match = it.next();
    const QString name = match.captured(1);
    if (!labels.contains(name)) {
      continue;
    }
    result.colored.insert(name);
    const QString roleName = match.captured(2); // empty for quietTextRole()
    if (shown == Shown::SeeThrough &&
        (roleName == QLatin1String("TextHidden") || roleName == QLatin1String("TextSecondary"))) {
      result.fixed.insert(name);
    }
    std::vector<RoleUse> uses;
    if (roleName.isEmpty()) {
      uses = quietRoles(shown);
    } else {
      for (const ColorRole role : allColorRoles()) {
        if (colorRoleName(role) == roleName) {
          uses.push_back({role, shown});
        }
      }
    }
    for (const RoleUse& use : uses) {
      for (const bool dark : {false, true}) {
        const QColor ink = themeColor(use.role, dark);
        for (const QColor& surface : surfaces(use.shown, dark)) {
          const double ratio = contrastRatio(ink, surface);
          if (ratio < kTextContrast) {
            result.faint << QStringLiteral("%1 in %2 has %3:1 on %4, %5")
                                .arg(name, colorRoleName(use.role))
                                .arg(ratio, 0, 'f', 2)
                                .arg(surface.name(), themeName(dark));
          }
        }
      }
    }
  }
  return result;
}

QString readSource(const QString& path) {
  QFile file(QStringLiteral(MITCAD_TEST_APP_SOURCES) + QLatin1Char('/') + path);
  const bool opened = file.open(QIODevice::ReadOnly | QIODevice::Text);
  check(opened, QStringLiteral("%1 is read").arg(path), __LINE__);
  return opened ? QString::fromUtf8(file.readAll()) : QString();
}

// Item 2.
void sourceTests() {
  QSet<QString> excused;
  for (const Source& source : sources()) {
    const QString path = QString::fromLatin1(source.path);
    QString header = path;
    header.replace(QStringLiteral(".cpp"), QStringLiteral(".hpp"));
    const LabelCheck found = checkLabels(readSource(header) + readSource(path), source.shown);
    for (const QString& name : found.disabled) {
      bool onPurpose = false;
      for (const DisabledOnPurpose& entry : disabledOnPurpose()) {
        if (entry.path == path && entry.label == name) {
          onPurpose = true;
          excused.insert(path + QLatin1Char(' ') + name);
        }
      }
      check(onPurpose, QStringLiteral("%1: %2 is a disabled label").arg(path, name), __LINE__);
    }
    for (const QString& name : found.fixed) {
      check(false, QStringLiteral("%1: %2 is in one role for both layouts, not in quietTextRole()").arg(path, name),
            __LINE__);
    }
    for (const QString& fault : found.faint) {
      check(false, QStringLiteral("%1: %2").arg(path, fault), __LINE__);
    }
    for (const QString& name : source.quiet) {
      check(found.colored.contains(name), QStringLiteral("%1: %2 is in a theme color").arg(path, name), __LINE__);
    }
  }
  for (const DisabledOnPurpose& entry : disabledOnPurpose()) {
    check(!entry.reason.isEmpty(), QStringLiteral("%1: %2 has a reason").arg(entry.path, entry.label), __LINE__);
    check(excused.contains(entry.path + QLatin1Char(' ') + entry.label),
          QStringLiteral("%1: %2 is still disabled, else its line goes").arg(entry.path, entry.label), __LINE__);
  }
}

// Item 3.
void sampleTests() {
  const auto with = [](const char* line, Shown shown = Shown::Solid) {
    return checkLabels(QStringLiteral("QLabel* m_note = nullptr;\nrow.text = new QLabel(tr(\"Text\"), this);\n") +
                           QLatin1String(line),
                       shown);
  };
  const LabelCheck right = with("setRoleStyleSheet(row.text, ColorRole::TextSecondary);");
  check(right.disabled.isEmpty() && right.faint.isEmpty() && right.colored.contains(QStringLiteral("text")),
        QStringLiteral("a label in the secondary text's color is right"), __LINE__);
  check(with("row.text->setEnabled(false);").disabled.contains(QStringLiteral("text")),
        QStringLiteral("a disabled label is found"), __LINE__);
  check(with("m_note->setDisabled(true);").disabled.contains(QStringLiteral("m_note")),
        QStringLiteral("a member disabled the other way is found"), __LINE__);
  check(with("button->setEnabled(false);").disabled.isEmpty(), QStringLiteral("a disabled button is no label"),
        __LINE__);
  check(!with("setRoleStyleSheet(m_note, ColorRole::Surface);").faint.isEmpty(),
        QStringLiteral("a label too faint is found"), __LINE__);
  // The chat's and the Make card's labels: the layout's role is right, a
  // fixed one is found, whichever it is (mitcad#6455).
  const LabelCheck quiet = with("setRoleStyleSheet(row.text, quietTextRole());", Shown::SeeThrough);
  check(quiet.colored.contains(QStringLiteral("text")) && quiet.fixed.isEmpty() && quiet.faint.isEmpty(),
        QStringLiteral("a label in the layout's quiet role is right"), __LINE__);
  check(with("row.text->setEnabled(false);\nsetRoleStyleSheet(row.text, quietTextRole());", Shown::SeeThrough)
            .disabled.contains(QStringLiteral("text")),
        QStringLiteral("a disabled label in the layout's quiet role is found"), __LINE__);
  for (const char* line : {"setRoleStyleSheet(m_note, ColorRole::TextHidden);",
                           "setRoleStyleSheet(m_note, ColorRole::TextSecondary);"}) {
    check(with(line, Shown::SeeThrough).fixed.contains(QStringLiteral("m_note")),
          QStringLiteral("one role for both layouts is found: %1").arg(QLatin1String(line)), __LINE__);
    check(with(line).fixed.isEmpty(),
          QStringLiteral("a window or a panel takes a fixed role: %1").arg(QLatin1String(line)), __LINE__);
  }
  // Why the Floating layout's role is TextHidden: TextSecondary has about
  // 4.3:1 on the dark theme's card over a white view.
  check(!with("setRoleStyleSheet(m_note, ColorRole::TextSecondary);", Shown::SeeThrough).faint.isEmpty(),
        QStringLiteral("the secondary text is too faint on a see-through card"), __LINE__);
  check(with("setRoleStyleSheet(m_note, ColorRole::TextHidden);", Shown::SeeThrough).faint.isEmpty(),
        QStringLiteral("TextHidden can be read on a see-through card"), __LINE__);
}

} // namespace

int quietLabelContrastTests() {
  failures = 0;
  historyTests(false);
  historyTests(true);
  sourceTests();
  sampleTests();
  return failures;
}
MITCAD_UNIT_TEST(quietLabelContrastTests);
