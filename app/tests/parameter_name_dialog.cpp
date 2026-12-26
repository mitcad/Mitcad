// SPDX-License-Identifier: MIT
// Make Parameter…'s name dialog (mitcad#6560, GitHub mitcad/Mitcad#1916):
// the proposed name can be accepted; a name with a space, a unit, a name
// that starts with a digit and a taken one each say why under the field
// with OK disabled, and Return leaves the dialog open; a good name takes
// the reason away; `name = value` gives the name.
#include "UnitTests.hpp"
#include "framework/ParameterNameDialog.hpp"

#include <cstdio>

#include <QApplication>
#include <QDialog>
#include <QEvent>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QPoint>
#include <QPushButton>
#include <QSet>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "parameter_name_dialog.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int parameterNameDialogTests() {
  failures = 0;
  const QSet<QString> taken{QStringLiteral("PatternExtent")};
  mitcad::ParameterNameDialog dialog(QStringLiteral("Make Parameter"), QStringLiteral("distance1"), taken, nullptr);
  auto* field = dialog.findChild<QLineEdit*>(QStringLiteral("parameterNameField"));
  auto* message = dialog.findChild<QLabel*>(QStringLiteral("parameterNameMessage"));
  auto* ok = dialog.findChild<QPushButton*>(QStringLiteral("parameterNameOk"));
  CHECK(field != nullptr && message != nullptr && ok != nullptr);
  if (field == nullptr || message == nullptr || ok == nullptr) {
    return failures;
  }
  dialog.show();
  QApplication::processEvents();
  CHECK(field->text() == QStringLiteral("distance1") && field->selectedText() == field->text());
  CHECK(ok->isEnabled() && message->text().isEmpty());

  const auto pressReturn = [field] {
    QKeyEvent press(QEvent::KeyPress, Qt::Key_Return, Qt::NoModifier, QStringLiteral("\r"));
    QApplication::sendEvent(field, &press);
    QApplication::processEvents();
  };
  const int buttonsAt = ok->mapTo(&dialog, QPoint()).y();
  struct Refused {
    const char* name;
    const char* reason;
  };
  for (const Refused& bad :
       {Refused{"Pattern Extent",
                "Pattern Extent is not a parameter name: a name has no spaces, use letters, digits and _"},
        Refused{"mm", "mm is a unit, not a parameter name"},
        Refused{"1a", "1a is not a parameter name: a name starts with a letter or _"},
        Refused{"PatternExtent", "PatternExtent is taken: give another name"}}) {
    field->setText(QString::fromUtf8(bad.name));
    QApplication::processEvents();
    CHECK(message->text() == QString::fromUtf8(bad.reason));
    CHECK(!ok->isEnabled());
    CHECK(ok->mapTo(&dialog, QPoint()).y() == buttonsAt); // nothing moves while a name is typed
    pressReturn();
    CHECK(dialog.isVisible() && dialog.result() != QDialog::Accepted);
    CHECK(field->text() == QString::fromUtf8(bad.name));
  }

  // An empty field asks for a name; it is no error, and no name either.
  field->clear();
  CHECK(!ok->isEnabled() && !message->text().isEmpty());

  field->setText(QStringLiteral("gap = 12 mm"));
  CHECK(ok->isEnabled() && message->text().isEmpty());
  CHECK(dialog.name() == QStringLiteral("gap"));
  pressReturn();
  CHECK(!dialog.isVisible() && dialog.result() == QDialog::Accepted);
  return failures;
}
MITCAD_UNIT_TEST(parameterNameDialogTests);
