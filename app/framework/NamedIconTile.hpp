// SPDX-License-Identifier: MIT
#pragma once

// A choice's option as a tile: its icon with its name under it (mitcad#7161,
// InputDef::choiceNames; docs/ui-conventions.md, "Icon tiles"): Piping's
// Joint and Shape. The tiles of a row are all as wide as the longest name of
// the row needs, so that they stand in columns when the row wraps. The
// chosen one has the accent's outline, never a filled accent; one that
// cannot be chosen now is dimmed, and its tooltip says why.
//
// The row is one stop of Tab, at the chosen tile, and the arrow keys choose
// among the tiles that can be chosen (`step`, by -1 or 1); Enter stays the
// panel's.

#include <functional>

#include <QString>
#include <QStringList>
#include <QToolButton>

namespace mitcad {

class NamedIconTile : public QToolButton {
public:
  // `icon` the icon's name in app/icons, `names` every name of the row.
  NamedIconTile(const QString& icon, const QString& name, const QStringList& names, std::function<void(int by)> step,
                QWidget* parent = nullptr);

  QSize sizeHint() const override;
  QSize minimumSizeHint() const override { return sizeHint(); }

protected:
  void paintEvent(QPaintEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  bool event(QEvent* event) override;

private:
  QString m_icon;
  QStringList m_names;
  std::function<void(int by)> m_step;
};

} // namespace mitcad
