// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad {

// Manufacturing Check (mitcad#7292; app/command-notes/manufacturing-check.md):
// what the panel, the query's answer (`manufacturing_check`) and the
// property say of each other, in words. Qt Core only, for the unit test
// manufacturing_check.

// The Manufacturing Methods as the property's choices, Automatic first.
const QStringList& manufacturingMethods();
// A method as the interface language names it.
QString manufacturingMethodLabel(const QString& method);
// A component's Automatic in the panel's list: "Milling (automatic)" with
// what is worked out, "Automatic" when nothing is.
QString manufacturingAutomaticLabel(const QJsonObject& component);
// The command that gives a component a method: the property's, one undo
// step, as Properties and the Bill of Materials set it.
QJsonObject manufacturingMethodCommand(const QString& component, const QString& method);

// A limit the panel has a field for.
struct ManufacturingLimit {
  enum class Unit { Length, Angle, Number };
  const char* key;     // the query's
  const char* method;  // the method it is for
  const char* label;   // translated in the context QObject
  const char* tooltip; // likewise
  Unit unit;
};
// In the order shown, a method's limits together.
const std::vector<ManufacturingLimit>& manufacturingLimits();

// A limit's default over the components that have it: its value and where
// it comes from, both in words; `shown` false when no component has it.
struct ManufacturingDefault {
  bool shown = false;
  QString value;  // "4 mm"; "Not checked"; "by component" where they differ
  QString source; // "Sheet Rules Steel", "Default"
};
ManufacturingDefault manufacturingDefault(const QJsonObject& answer, const ManufacturingLimit& limit,
                                          const QString& unit);

// Findings of one kind of one component.
struct ManufacturingKind {
  QString kind;
  QString title; // "Holes near a bend"
  QString level; // problem, warning or info
  std::vector<QJsonObject> findings;
};
// A component's, problems first, then warnings, then facts.
std::vector<ManufacturingKind> manufacturingKinds(const QJsonObject& component);
// A finding's sentences, in the interface language.
QString manufacturingMessage(const QJsonObject& finding);
// A component's result: "No problems", "2 problems, 1 warning", "Choose a
// method", "Not checked: …".
QString manufacturingResult(const QJsonObject& component);
// The same as the log has it.
QString manufacturingResultLog(const QJsonObject& component);
// A finding's places for the view's hover (NoticePlace.hpp).
QJsonArray manufacturingPlaces(const QJsonObject& finding);

// An answer with a component checked in place of the one listed, those with
// findings first, and the sums again.
QJsonObject withManufacturingResult(const QJsonObject& answer, const QJsonObject& component);
QJsonObject sortedManufacturingAnswer(const QJsonObject& answer);
// The components whose check waits, with this status instead (the check
// cancelled).
QJsonObject withManufacturingWaiting(const QJsonObject& answer, const QString& status);
// The whole answer in a sentence, for the panel and for the log.
QString manufacturingSummary(const QJsonObject& answer);
QString manufacturingLog(const QJsonObject& answer);

} // namespace mitcad
