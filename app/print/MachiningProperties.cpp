// SPDX-License-Identifier: MIT
#include "MachiningProperties.hpp"

#include <algorithm>
#include <array>
#include <exception>

#include <QComboBox>
#include <QFont>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonValue>
#include <QLabel>
#include <QLatin1String>
#include <QLineEdit>
#include <QRect>
#include <QSignalBlocker>
#include <QWheelEvent>
#include <QtLogging>

#include "../cam/CuttingGroups.hpp"
#include "../framework/Numbers.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// A choice on a page that scrolls: the wheel over it scrolls the page and
// never changes what a material cuts like.
class PageChoice : public QComboBox {
public:
  using QComboBox::QComboBox;

protected:
  void wheelEvent(QWheelEvent* event) override { event->ignore(); }
};

struct Named {
  const char* key; // of the material's `machining.numbers`
  bool speed;
  const char* name;
  const char* tooltip;
};

constexpr std::array<Named, 9> kFields{{
    {"carbide_vc", true, QT_TRANSLATE_NOOP("mitcad::MachiningBox", "Carbide mill speed"),
     QT_TRANSLATE_NOOP("mitcad::MachiningBox", "A carbide end mill's cutting speed")},
    {"carbide_fz10", false, QT_TRANSLATE_NOOP("mitcad::MachiningBox", "Carbide mill chip load"),
     QT_TRANSLATE_NOOP("mitcad::MachiningBox",
                       "The feed per tooth of a 10 mm carbide end mill; other sizes are scaled from it")},
    {"hss_vc", true, QT_TRANSLATE_NOOP("mitcad::MachiningBox", "HSS mill speed"),
     QT_TRANSLATE_NOOP("mitcad::MachiningBox", "An HSS end mill's cutting speed")},
    {"hss_fz10", false, QT_TRANSLATE_NOOP("mitcad::MachiningBox", "HSS mill chip load"),
     QT_TRANSLATE_NOOP("mitcad::MachiningBox",
                       "The feed per tooth of a 10 mm HSS end mill; other sizes are scaled from it")},
    {"carbide_drill_vc", true, QT_TRANSLATE_NOOP("mitcad::MachiningBox", "Carbide drill speed"),
     QT_TRANSLATE_NOOP("mitcad::MachiningBox", "A carbide drill's cutting speed")},
    {"carbide_drill_f10", false, QT_TRANSLATE_NOOP("mitcad::MachiningBox", "Carbide drill feed"),
     QT_TRANSLATE_NOOP("mitcad::MachiningBox",
                       "The feed per revolution of a 10 mm carbide drill; other sizes are scaled from it")},
    {"hss_drill_vc", true, QT_TRANSLATE_NOOP("mitcad::MachiningBox", "HSS drill speed"),
     QT_TRANSLATE_NOOP("mitcad::MachiningBox", "An HSS drill's cutting speed")},
    {"hss_drill_f10", false, QT_TRANSLATE_NOOP("mitcad::MachiningBox", "HSS drill feed"),
     QT_TRANSLATE_NOOP("mitcad::MachiningBox",
                       "The feed per revolution of a 10 mm HSS drill; other sizes are scaled from it")},
    {"tap_vc", true, QT_TRANSLATE_NOOP("mitcad::MachiningBox", "Tap speed"),
     QT_TRANSLATE_NOOP("mitcad::MachiningBox", "An HSS tap's cutting speed; its feed is its pitch")},
}};

QString textOf(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

} // namespace

MachiningBox::MachiningBox(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("materialMachining"));
  m_form = new QFormLayout(this);
  m_form->setContentsMargins(0, 8, 0, 0);
  auto* heading = new QLabel(tr("Machining"));
  QFont bold = heading->font();
  bold.setBold(true);
  heading->setFont(bold);
  m_form->addRow(heading);

  m_group = new PageChoice;
  m_group->setObjectName(QStringLiteral("machiningGroup"));
  m_group->addItem(tr("Not Set"), QString());
  for (const auto& [word, name] : cam::cuttingGroups()) {
    m_group->addItem(name, word);
  }
  m_groupLabel = new QLabel(tr("Cuts Like"));
  m_group->setAccessibleName(m_groupLabel->text());
  m_group->setToolTip(tr("Whose speeds and feeds it takes in CAM; Not Set: it has no cutting values"));
  m_group->setFixedWidth(236);
  m_form->addRow(m_groupLabel, m_group);
  connect(m_group, &QComboBox::activated, this, [this] {
    const QString word = m_group->currentData().toString();
    if (!m_editable || word == textOf(m_machining, "group")) {
      return;
    }
    emit changeRequested(
        {{QStringLiteral("machining"),
          QJsonObject{{QStringLiteral("group"), word.isEmpty() ? QJsonValue() : QJsonValue(word)}}}},
        QStringLiteral("cuts like = %1").arg(word.isEmpty() ? QStringLiteral("not set") : word));
  });

  for (const Named& named : kFields) {
    Field field;
    field.key = QString::fromLatin1(named.key);
    field.name = tr(named.name);
    field.speed = named.speed;
    field.row = new QWidget;
    auto* row = new QHBoxLayout(field.row);
    row->setContentsMargins(0, 0, 0, 0);
    // The same widths as the fields of the groups above.
    field.edit = new QLineEdit;
    field.edit->setObjectName(QStringLiteral("machining_") + field.key);
    field.edit->setAccessibleName(field.name);
    field.edit->setToolTip(tr(named.tooltip));
    field.edit->setFixedWidth(150);
    row->addWidget(field.edit);
    field.unit = new QLabel;
    field.unit->setFixedWidth(80);
    row->addWidget(field.unit);
    row->addStretch(1);
    m_form->addRow(field.name, field.row);
    const int index = static_cast<int>(m_fields.size());
    connect(field.edit, &QLineEdit::editingFinished, this, [this, index] { finish(index); });
    m_fields.append(field);
  }
}

MaterialUnit MachiningBox::unitOf(const Field& field) const {
  if (field.speed) {
    return m_inch ? MaterialUnit{QStringLiteral("ft/min"), 1.0 / 0.3048, 0.0}
                  : MaterialUnit{QStringLiteral("m/min"), 1.0, 0.0};
  }
  return m_inch ? MaterialUnit{QStringLiteral("in"), 1.0 / 25.4, 0.0} : MaterialUnit{QStringLiteral("mm"), 1.0, 0.0};
}

void MachiningBox::setMachining(const QJsonObject& machining, bool editable) {
  m_machining = machining;
  m_editable = editable;
  const QString word = textOf(machining, "group");
  const QJsonObject own = machining.value(QStringLiteral("numbers")).toObject();
  {
    const QSignalBlocker quiet(m_group);
    // A group a newer MitCad knows is shown by its word.
    if (!word.isEmpty() && m_group->findData(word) < 0) {
      m_group->addItem(word, word);
    }
    m_group->setCurrentIndex(std::max(0, m_group->findData(word)));
    m_group->setEnabled(editable);
  }
  // What applies while a value of its own is not given: the shop's for the
  // group, else MitCad's.
  QJsonObject shop;
  QJsonObject defaults;
  if (!word.isEmpty() && m_query) {
    try {
      const QJsonObject data = m_query({{QStringLiteral("query"), QStringLiteral("cam_cutting_data")}});
      shop = data.value(QStringLiteral("shop")).toObject().value(word).toObject();
      for (const QJsonValue& value : data.value(QStringLiteral("materials")).toArray()) {
        if (textOf(value.toObject(), "material") == word) {
          defaults = value.toObject().value(QStringLiteral("defaults")).toObject();
        }
      }
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Material machining: cutting data not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
  // The values with a group, or while it has some.
  const bool rows = !word.isEmpty() || !own.isEmpty();
  bool changed = false;
  QStringList said;
  for (Field& field : m_fields) {
    const MaterialUnit unit = unitOf(field);
    const QJsonValue value = own.value(field.key);
    field.shown = value.isDouble() ? materialValueText(unit.shown(value.toDouble())) : QString();
    if (!field.edit->hasFocus() || !field.edit->isModified()) {
      field.edit->setText(field.shown);
      field.edit->setModified(false);
    }
    const bool shops = shop.value(field.key).isDouble();
    const QJsonValue applies = shops ? shop.value(field.key) : defaults.value(field.key);
    const QString number = applies.isDouble() ? materialValueText(unit.shown(applies.toDouble())) : QString();
    field.edit->setPlaceholderText(number.isEmpty() ? tr("Not given")
                                   : shops          ? tr("%1 from your shop").arg(number)
                                                    : tr("%1 from MitCad").arg(number));
    field.edit->setReadOnly(!editable);
    field.unit->setText(unit.symbol);
    if (m_form->isRowVisible(field.row) != rows) {
      m_form->setRowVisible(field.row, rows);
      changed = true;
    }
    if (rows) {
      said << QStringLiteral("%1 %2 %3").arg(
          field.key, field.shown.isEmpty() ? QStringLiteral("(%1)").arg(field.edit->placeholderText()) : field.shown,
          unit.symbol);
    }
  }
  const QString line = QStringLiteral("Material machining: %1%2")
                           .arg(m_group->currentText(),
                                said.isEmpty() ? QString() : QStringLiteral(": ") + said.join(QStringLiteral(" | ")));
  if (line != m_logged) {
    m_logged = line;
    qDebug().noquote() << line;
  }
  if (changed) {
    emit fieldsChanged();
  }
}

bool MachiningBox::matches(const QString& search) {
  if (tr("Machining").contains(search, Qt::CaseInsensitive) || tr("Cuts Like").contains(search, Qt::CaseInsensitive)) {
    return true;
  }
  return std::any_of(kFields.begin(), kFields.end(), [&search](const Named& named) {
    return tr(named.name).contains(search, Qt::CaseInsensitive);
  });
}

void MachiningBox::setLabelWidth(int width) { m_groupLabel->setMinimumWidth(width); }

QStringList MachiningBox::places(const QString& prefix,
                                 const std::function<QString(QWidget*, const QPoint&)>& at) const {
  QStringList lines;
  const auto add = [&](const QString& name, QWidget* widget) {
    if (widget->isVisibleTo(this)) {
      lines << QStringLiteral("%1 machining %2 at %3").arg(prefix, name, at(widget, widget->rect().center()));
    }
  };
  add(QStringLiteral("group"), m_group);
  for (const Field& field : m_fields) {
    add(field.key, field.edit);
  }
  return lines;
}

void MachiningBox::finish(int index) {
  if (index < 0 || index >= m_fields.size() || !m_editable) {
    return;
  }
  const Field& field = m_fields.at(index);
  const QString typed = field.edit->text().trimmed();
  if (typed == field.shown) {
    return;
  }
  const auto change = [&field](const QJsonValue& value) {
    return QJsonObject{{QStringLiteral("machining"),
                        QJsonObject{{QStringLiteral("numbers"), QJsonObject{{field.key, value}}}}}};
  };
  if (typed.isEmpty()) {
    field.edit->setModified(false);
    emit changeRequested(change(QJsonValue()), QStringLiteral("%1 = not given").arg(field.key));
    return;
  }
  const std::optional<double> number = parsePlainNumber(typed);
  if (!number || *number <= 0.0) {
    field.edit->setText(field.shown);
    emit refused(tr("%1: use a number above zero, or leave it empty for the one shown.").arg(field.name));
    return;
  }
  field.edit->setModified(false);
  const MaterialUnit unit = unitOf(field);
  const QString what = QStringLiteral("%1 = %2 %3").arg(field.key, materialValueText(*number), unit.symbol);
  emit changeRequested(change(unit.model(*number)), what);
}

} // namespace mitcad
