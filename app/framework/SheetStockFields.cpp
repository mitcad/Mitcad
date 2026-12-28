// SPDX-License-Identifier: MIT
#include "SheetStockFields.hpp"

#include <QComboBox>
#include <QCoreApplication>
#include <QHBoxLayout>
#include <QLabel>
#include <QSettings>
#include <QSpinBox>

#include <cmath>

#include "LengthField.hpp"
#include "ModelMessages.hpp"
#include "Theme.hpp"
#include "UserText.hpp"

namespace mitcad::sheetstock {
namespace {

// The file's texts in the context SheetStock, where lupdate records them
// too.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(SheetStock)
};

// The largest sheet and clearance, mm.
constexpr double kMaxSize = 100000.0;
constexpr double kMaxRoom = 1000.0;
constexpr double kMaxKerf = 9.99;

// The kerf last typed, offered to the next cut sheet.
const char* const kKerfKey = "drawings/nestKerf";

QComboBox* choices(const QString& name, const QString& label, const QString& tooltip) {
  auto* box = new QComboBox;
  box->setObjectName(name);
  box->setAccessibleName(label);
  box->setToolTip(tooltip);
  return box;
}

} // namespace

QString widthWords() { return Text::tr("Width"); }
QString heightWords() { return Text::tr("Height"); }
QString sheetsWords() { return Text::tr("Sheets"); }
QString spacingWords() { return Text::tr("Spacing"); }
QString edgeWords() { return Text::tr("Edge clearance"); }
QString grainWords() { return Text::tr("Grain"); }
QString offcutWords() { return Text::tr("Offcut"); }
QString kerfWords() { return Text::tr("Kerf"); }

LengthField* widthField(const QString& name, const QString& unit) {
  return new LengthField(name, 1.0, kMaxSize, unit, widthWords(), Text::tr("The sheet's width, along X"));
}

LengthField* heightField(const QString& name, const QString& unit) {
  return new LengthField(name, 1.0, kMaxSize, unit, heightWords(), Text::tr("The sheet's height, along Y"));
}

LengthField* spacingField(const QString& name, const QString& unit, bool cutter) {
  return new LengthField(name, 0.0, kMaxRoom, unit, spacingWords(),
                         cutter ? Text::tr("The room between components: at least the cutter's diameter")
                                : Text::tr("The material left between two cuts"));
}

LengthField* edgeField(const QString& name, const QString& unit) {
  return new LengthField(name, 0.0, kMaxRoom, unit, edgeWords(), Text::tr("The room from the sheet's edges"));
}

QSpinBox* sheetsBox(const QString& name) {
  auto* box = new QSpinBox;
  box->setObjectName(name);
  box->setAccessibleName(sheetsWords());
  box->setRange(0, 10000);
  box->setSpecialValueText(Text::tr("As needed"));
  box->setToolTip(Text::tr("How many sheets of this size there are"));
  return box;
}

QComboBox* sheetGrainBox(const QString& name) {
  QComboBox* box = choices(name, grainWords(), Text::tr("Which way the sheet's grain runs"));
  box->addItem(Text::tr("Along the width"), QStringLiteral("width"));
  box->addItem(Text::tr("Along the height"), QStringLiteral("height"));
  return box;
}

QComboBox* partGrainBox(const QString& name) {
  QComboBox* box = choices(name, grainWords(),
                           Text::tr("Which way the component's grain runs: a panel's own, or free to turn when "
                                    "none is set"));
  box->addItem(Text::tr("As set on the component"), QString());
  box->addItem(Text::tr("Along its length"), QStringLiteral("length"));
  box->addItem(Text::tr("Along its width"), QStringLiteral("width"));
  box->addItem(Text::tr("None: free to turn"), QStringLiteral("free"));
  return box;
}

QList<Offcut> offcutsOf(const QJsonArray& profiles) {
  QList<Offcut> offcuts;
  int number = 0;
  for (const QJsonValue& value : profiles) {
    const QJsonObject profile = value.toObject();
    const QString sketch = profile.value(QStringLiteral("sketch")).toString();
    const QString name = profile.value(QStringLiteral("sketch_name")).toString(sketch);
    offcuts.append({sketch, profile.value(QStringLiteral("region")).toString(),
                    Text::tr("%1, profile %2").arg(name).arg(++number)});
  }
  return offcuts;
}

QComboBox* offcutBox(const QString& name, const QList<Offcut>& offcuts) {
  QComboBox* box = choices(name, offcutWords(),
                           Text::tr("A closed sketch profile drawn round an offcut: it is filled before new sheets"));
  box->addItem(Text::tr("None"), -1);
  for (int i = 0; i < offcuts.size(); ++i) {
    box->addItem(offcuts.at(i).label, i);
  }
  return box;
}

QJsonObject offcutOf(const QComboBox* box, const QList<Offcut>& offcuts) {
  const int chosen = box->currentData().toInt();
  if (chosen < 0 || chosen >= offcuts.size()) {
    return {};
  }
  return {{QStringLiteral("sketch"), offcuts.at(chosen).sketch}, {QStringLiteral("region"), offcuts.at(chosen).region}};
}

void chooseOffcut(QComboBox* box, const QList<Offcut>& offcuts, const QJsonObject& offcut) {
  int chosen = -1;
  for (int i = 0; i < offcuts.size(); ++i) {
    if (offcuts.at(i).sketch == offcut.value(QStringLiteral("sketch")).toString() &&
        offcuts.at(i).region == offcut.value(QStringLiteral("region")).toString()) {
      chosen = i;
    }
  }
  box->setCurrentIndex(chosen + 1);
}

KerfField::KerfField(const QString& name, const QString& unit, QWidget* parent) : QWidget(parent) {
  auto* row = new QHBoxLayout(this);
  row->setContentsMargins(0, 0, 0, 0);
  m_source = choices(name + QStringLiteral("Source"), kerfWords(),
                     Text::tr("The kerf of each component's own Sheet Rules, or one value for every component"));
  m_source->addItem(Text::tr("From Rules"), true);
  m_source->addItem(Text::tr("Own Value"), false);
  m_value = new LengthField(name, 0.0, kMaxKerf, unit, kerfWords(),
                            Text::tr("The width the cut takes away: the paths are moved half of it off the components"));
  m_value->setMillimetres(QSettings().value(QString::fromLatin1(kKerfKey), 1.5).toDouble());
  m_value->setEnabled(false);
  row->addWidget(m_source);
  row->addWidget(m_value, 1);
  setFocusProxy(m_source);
  connect(m_source, &QComboBox::currentIndexChanged, this, [this] {
    m_value->setEnabled(!fromRules());
    emit kerfChanged();
  });
  connect(m_value, &LengthField::lengthChanged, this, &KerfField::kerfChanged);
}

void KerfField::setKerf(const QJsonValue& kerf) {
  if (!kerf.isNull() && !kerf.isUndefined()) {
    m_value->setLength(kerf);
  }
  m_source->setCurrentIndex(kerf.isNull() || kerf.isUndefined() ? 0 : 1);
}

bool KerfField::fromRules() const { return m_source->currentData().toBool(); }

QJsonValue KerfField::kerf() const { return fromRules() ? QJsonValue(QJsonValue::Null) : m_value->length(); }

QString KerfField::problem() const { return fromRules() ? QString() : m_value->problem(); }

void KerfField::remember() const {
  const std::optional<double> own = m_value->millimetres();
  if (!fromRules() && own && *own > 0.0) {
    QSettings().setValue(QString::fromLatin1(kKerfKey), *own);
  }
}

QJsonValue storedLength(const QJsonObject& cutSheet, const QString& key) {
  const QJsonValue expression = cutSheet.value(QStringLiteral("expressions")).toObject().value(key);
  if (expression.isString()) {
    return expression;
  }
  const QJsonValue number = cutSheet.value(key);
  return number.isDouble() ? number : QJsonValue(QJsonValue::Null);
}

QJsonValue storedKerf(const QJsonObject& cutSheet) {
  if (cutSheet.value(QStringLiteral("kerf_from_rules")).toBool()) {
    return QJsonValue::Null;
  }
  // A sheet saved without a kerf has none, which is a value of its own.
  const QJsonValue own = storedLength(cutSheet, QStringLiteral("kerf"));
  return own.isNull() ? QJsonValue(0.0) : own;
}

QJsonValue storedSize(const QJsonObject& cutSheet, bool height) {
  const QString key = height ? QStringLiteral("height") : QStringLiteral("width");
  const QJsonArray sheet = cutSheet.value(QStringLiteral("sheet_size")).toArray();
  if (sheet.size() == 2 && !cutSheet.value(QStringLiteral("expressions")).toObject().contains(key)) {
    return sheet.at(height ? 1 : 0);
  }
  return storedLength(cutSheet, key);
}

QStringList kerfNotes(const QJsonObject& cutSheet) {
  QStringList notes;
  for (const QJsonValue& note : cutSheet.value(QStringLiteral("kerf_notes")).toArray()) {
    notes << modelMessage(userText(note.toObject().value(QStringLiteral("message")).toString()));
  }
  return notes;
}

QString sheetsUsed(const QJsonArray& sheets) {
  QStringList used;
  for (const QJsonValue& value : sheets) {
    const QJsonObject sheet = value.toObject();
    const int percent = static_cast<int>(std::lround(100.0 * sheet.value(QStringLiteral("used")).toDouble()));
    used << Text::tr("%1 %2 % used").arg(sheet.value(QStringLiteral("name")).toString()).arg(percent);
  }
  return used.join(QStringLiteral(", "));
}

QLabel* problemLabel(const QString& name) {
  auto* label = new QLabel;
  label->setObjectName(name);
  label->setWordWrap(true);
  setErrorStyleSheet(label);
  label->hide();
  return label;
}

bool showProblem(QLabel* label, const QString& problem) {
  label->setText(problem);
  label->setVisible(!problem.isEmpty());
  return problem.isEmpty();
}

} // namespace mitcad::sheetstock
