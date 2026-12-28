// SPDX-License-Identifier: MIT
#include "PatternIcons.hpp"

#include <QAbstractItemModel>
#include <QIcon>
#include <QList>
#include <QModelIndex>
#include <QStringList>
#include <QStyleOptionComboBox>
#include <QtLogging>

#include "../framework/Icons.hpp"
#include "../framework/UiSizes.hpp"

namespace mitcad {
namespace {

// The icons' size in rows (docs/ui-reference/icons.md).
constexpr int kPatternIcon = 16;

// A line between the items (QComboBox::insertSeparator).
bool isSeparator(const QComboBox& combo, int index) {
  return combo.itemData(index, Qt::AccessibleDescriptionRole).toString() == QLatin1String("separator");
}

} // namespace

bool isPrintPatternKey(const QString& key) { return key.endsWith(QLatin1String("_pattern")); }

QString printPatternIcon(const QString& value) {
  if (value.isEmpty() || value == QLatin1String("auto") || value == QLatin1String("default")) {
    return QString();
  }
  QString name = value;
  name.replace(QLatin1Char('_'), QLatin1Char('-'));
  return QStringLiteral("print-pattern-") + name;
}

PatternComboBox::PatternComboBox(const QString& key, QWidget* parent) : QComboBox(parent), m_key(key) {
  setIconSize(uiIconSize(kPatternIcon, kPatternIcon));
  connect(model(), &QAbstractItemModel::rowsInserted, this,
          [this](const QModelIndex&, int first, int last) { showIcons(first, last); });
  // insertSeparator adds an item and only then marks it as a line: the
  // placeholder icon it got meanwhile goes.
  connect(model(), &QAbstractItemModel::dataChanged, this,
          [this](const QModelIndex& first, const QModelIndex& last, const QList<int>& roles) {
            if (!roles.contains(Qt::AccessibleDescriptionRole)) {
              return;
            }
            for (int index = first.row(); index <= last.row(); ++index) {
              if (isSeparator(*this, index)) {
                setItemIcon(index, QIcon());
              }
            }
          });
}

QString PatternComboBox::iconName(int index) const {
  const QString name = index < 0 ? QString() : printPatternIcon(itemData(index).toString());
  return themeIcon(name).isNull() ? QString() : name;
}

void PatternComboBox::showIcons(int first, int last) {
  for (int index = first; index <= last; ++index) {
    if (!isSeparator(*this, index)) {
      const QString name = iconName(index);
      setItemIcon(index, name.isEmpty() ? blankIcon(iconSize()) : themeIcon(name));
    }
  }
}

void PatternComboBox::showPopup() {
  int icons = 0;
  QStringList without;
  for (int index = 0; index < count(); ++index) {
    if (isSeparator(*this, index)) {
      continue;
    }
    if (iconName(index).isEmpty()) {
      without << itemText(index);
    } else {
      ++icons;
    }
  }
  qDebug().noquote() << QStringLiteral("Pattern list %1: %2 icons, without one: %3")
                            .arg(m_key)
                            .arg(icons)
                            .arg(without.isEmpty() ? QStringLiteral("none") : without.join(QStringLiteral(", ")));
  QComboBox::showPopup();
}

void PatternComboBox::initStyleOption(QStyleOptionComboBox* option) const {
  QComboBox::initStyleOption(option);
  if (option->currentIcon.isNull()) {
    option->currentIcon = blankIcon(iconSize()); // unset: the placeholder in line with the names
  }
}

void PatternComboBox::paintEvent(QPaintEvent* event) {
  QComboBox::paintEvent(event);
  const QString name = iconName(currentIndex());
  const QString shown = QStringLiteral("Pattern field %1 shows: %2, %3")
                            .arg(m_key, currentIndex() < 0 ? placeholderText() : currentText(),
                                 name.isEmpty() ? QStringLiteral("no icon") : name);
  if (shown != m_logged) {
    m_logged = shown;
    qDebug().noquote() << shown;
  }
}

} // namespace mitcad
