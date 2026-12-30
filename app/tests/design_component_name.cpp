// SPDX-License-Identifier: MIT
// The Component name of Design Properties (mitcad#7917): what the dialog
// gives to set_design_summary, the file's name shown while there is none, a
// name another component has kept in the dialog with its reason, and one
// that follows a formula read-only. The dialog in the app, with a linked
// design named by it: tools/ui-linked-component-name-test.sh.
#include "UnitTests.hpp"

#include <cstdio>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QString>

#include "browser/DesignPropertiesDialog.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "design_component_name.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::DesignPropertiesDialog;

// A design whose root is called `name`, by `formula` when it has one, with
// another component Shaft.
DesignPropertiesDialog::Query design(const QString& name, const QString& formula = QString()) {
  return [name, formula](const QJsonObject& query) {
    if (query.value(QStringLiteral("query")).toString() == QStringLiteral("components")) {
      return QJsonObject{
          {QStringLiteral("components"),
           QJsonArray{QJsonObject{{QStringLiteral("uid"), QStringLiteral("C0")}, {QStringLiteral("name"), name}},
                      QJsonObject{{QStringLiteral("uid"), QStringLiteral("C1")},
                                  {QStringLiteral("name"), QStringLiteral("Shaft")}}}}};
    }
    return QJsonObject{
        {QStringLiteral("summary"), QJsonObject{{QStringLiteral("title"), QStringLiteral("Housing")}}},
        {QStringLiteral("component_name"),
         QJsonObject{{QStringLiteral("name"), name},
                     {QStringLiteral("formula"), formula.isEmpty() ? QJsonValue() : QJsonValue(formula)},
                     {QStringLiteral("file_name"), QStringLiteral("gearbox-04")}}}};
  };
}

QLineEdit* field(const DesignPropertiesDialog& dialog) {
  return dialog.findChild<QLineEdit*>(QStringLiteral("designProperties_componentName"));
}

bool refused(const DesignPropertiesDialog& dialog) {
  const auto* problem = dialog.findChild<QLabel*>(QStringLiteral("designProperties_nameProblem"));
  return problem != nullptr && !problem->isHidden() && !problem->text().isEmpty();
}

void nameGiven() {
  DesignPropertiesDialog dialog(design(QString()), {});
  QLineEdit* name = field(dialog);
  CHECK(name != nullptr);
  if (name == nullptr) {
    return;
  }
  CHECK(name->text().isEmpty());
  CHECK(name->placeholderText().contains(QStringLiteral("gearbox-04")));
  CHECK(dialog.changes().isEmpty());
  name->setText(QStringLiteral(" Gearbox "));
  const QJsonObject expected{{QStringLiteral("component_name"), QStringLiteral("Gearbox")}};
  CHECK(dialog.changes() == expected);

  // Taken by another component: the dialog stays, with the reason.
  name->setText(QStringLiteral("Shaft"));
  dialog.accept();
  CHECK(dialog.result() != QDialog::Accepted);
  CHECK(refused(dialog));
  name->setText(QStringLiteral("Gearbox"));
  dialog.accept();
  CHECK(dialog.result() == QDialog::Accepted);
}

void nameTakenAway() {
  DesignPropertiesDialog dialog(design(QStringLiteral("Gearbox")), {});
  if (QLineEdit* name = field(dialog); name != nullptr) {
    CHECK(name->text() == QStringLiteral("Gearbox"));
    name->clear();
  }
  const QJsonObject expected{{QStringLiteral("component_name"), QString()}};
  CHECK(dialog.changes() == expected);
}

void nameByFormula() {
  const DesignPropertiesDialog dialog(design(QStringLiteral("Gearbox"), QStringLiteral("'Gear' & 'box'")), {});
  const QLineEdit* name = field(dialog);
  CHECK(name != nullptr && name->isReadOnly() && name->text() == QStringLiteral("Gearbox"));
  CHECK(dialog.changes().isEmpty());
}

} // namespace

int designComponentNameTests() {
  nameGiven();
  nameTakenAway();
  nameByFormula();
  return failures;
}

MITCAD_UNIT_TEST(designComponentNameTests);
