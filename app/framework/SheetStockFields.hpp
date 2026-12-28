// SPDX-License-Identifier: MIT
// The words and the controls that Nest Flat Patterns, Nest Parts and the
// cut sheet's own dialogs share (mitcad#7222): a sheet's size, how many
// sheets there are, the grain of the sheet and of a part, an offcut, the
// spacing, the edge clearance and the kerf. Each dialog names its own
// widgets, for its UI tests.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QString>
#include <QStringList>
#include <QWidget>

class QComboBox;
class QLabel;
class QSpinBox;

namespace mitcad {

class LengthField;

namespace sheetstock {

// --- The words ---------------------------------------------------------------

QString widthWords();
QString heightWords();
QString sheetsWords();
QString spacingWords();
QString edgeWords();
QString grainWords();
QString offcutWords();
QString kerfWords();

// --- The controls ------------------------------------------------------------

LengthField* widthField(const QString& name, const QString& unit);
LengthField* heightField(const QString& name, const QString& unit);
// The spacing between parts; `cutter`: for a router, whose cutter it has to
// let through, else what is left between two cuts.
LengthField* spacingField(const QString& name, const QString& unit, bool cutter);
LengthField* edgeField(const QString& name, const QString& unit);
// How many sheets there are; 0 is As needed.
QSpinBox* sheetsBox(const QString& name);
// Which way a sheet's grain runs: "width" or "height".
QComboBox* sheetGrainBox(const QString& name);
// A part's grain: "" as set on the part, "length", "width" or "free".
QComboBox* partGrainBox(const QString& name);

// A closed sketch profile that may be an offcut.
struct Offcut {
  QString sketch;
  QString region;
  QString label;
};
// The offcuts a design offers: its closed sketch profiles, from the
// `profiles` query's answer.
QList<Offcut> offcutsOf(const QJsonArray& profiles);
// None or one of `offcuts`, by its index (-1 none).
QComboBox* offcutBox(const QString& name, const QList<Offcut>& offcuts);
// The chosen one as a command takes it (`sketch` and `region`); empty for
// none.
QJsonObject offcutOf(const QComboBox* box, const QList<Offcut>& offcuts);
void chooseOffcut(QComboBox* box, const QList<Offcut>& offcuts, const QJsonObject& offcut);

// A cut sheet's kerf: From Rules, or its own value. The value last typed is
// offered in the field and taken only when Own Value is chosen.
class KerfField : public QWidget {
  Q_OBJECT

public:
  // The choice is `name`Source, the value `name`.
  KerfField(const QString& name, const QString& unit, QWidget* parent = nullptr);
  // Null: From Rules, else a number of mm or an expression.
  void setKerf(const QJsonValue& kerf);
  QJsonValue kerf() const;
  bool fromRules() const;
  QString problem() const;
  LengthField* value() const { return m_value; }
  QComboBox* source() const { return m_source; }
  // The value typed is offered the next time.
  void remember() const;

signals:
  void kerfChanged();

private:
  QComboBox* m_source = nullptr;
  LengthField* m_value = nullptr;
};

// A cut sheet's length `key` as a command took it: the expression in the
// query's `expressions`, else the number; null when there is none.
QJsonValue storedLength(const QJsonObject& cutSheet, const QString& key);
// Its kerf the same way: null for From Rules, 0 for none.
QJsonValue storedKerf(const QJsonObject& cutSheet);
// The sheet's own width or height: with an offcut the further sheets'.
QJsonValue storedSize(const QJsonObject& cutSheet, bool height);
// What there is to know about its kerf, in words.
QStringList kerfNotes(const QJsonObject& cutSheet);
// The sheets a nesting laid out (`sheets` of its answer) with how much of
// each its parts cover: "CutSheet1 62 % used, CutSheet2 20 % used".
QString sheetsUsed(const QJsonArray& sheets);

// The first thing wrong with the fields shown in `label` as an error, which
// is hidden when nothing is; whether nothing is.
bool showProblem(QLabel* label, const QString& problem);
QLabel* problemLabel(const QString& name);

} // namespace sheetstock
} // namespace mitcad
