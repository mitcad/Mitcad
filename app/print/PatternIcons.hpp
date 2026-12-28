// SPDX-License-Identifier: MIT
#pragma once

#include <QComboBox>
#include <QString>

class QPaintEvent;
class QStyleOptionComboBox;

namespace mitcad {

// Whether a print setting chooses a pattern (mitcad#7112: the infill's, a
// surface's, ironing's, the support's), by its key in the key table.
bool isPrintPatternKey(const QString& key);

// The icon (its name in app/icons) of a pattern by its value in the key
// table: the same one in every setting, "print-pattern-<value>" with "-" for
// "_" (drawn by tools/make-pattern-icons.py). Empty for a choice that is no
// pattern: none, Auto and Default.
QString printPatternIcon(const QString& value);

// A pattern setting's drop-down (mitcad#7112): each pattern's icon beside its
// name in the list and in the closed field, by the items' values, whoever
// adds them. A choice without an icon (Auto, Default, a value of a file that
// Mitcad has no drawing for) and the unset field's placeholder start where
// the other names do. Disabled, the icon is dimmed as the name is.
class PatternComboBox : public QComboBox {
public:
  explicit PatternComboBox(const QString& key, QWidget* parent = nullptr);

  // Logs "Pattern list <key>: 27 icons, without one: none" (else their names).
  void showPopup() override;

protected:
  void initStyleOption(QStyleOptionComboBox* option) const override;
  // Logs "Pattern field <key> shows: Gyroid, print-pattern-gyroid" (or "no
  // icon") whenever what it shows changes (for UI tests).
  void paintEvent(QPaintEvent* event) override;

private:
  // The icons of the items `first` to `last`, by their values.
  void showIcons(int first, int last);
  // The name of an item's icon in app/icons; empty when it has none.
  QString iconName(int index) const;

  QString m_key;
  QString m_logged;
};

} // namespace mitcad
