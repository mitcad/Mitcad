// SPDX-License-Identifier: MIT
#include "PaletteSections.hpp"

#include <QFont>
#include <QObject>
#include <QSettings>
#include <QSize>
#include <QToolButton>
#include <QWidget>
#include <QtLogging>

#include "../framework/Theme.hpp"

namespace mitcad::sketch {

QString paletteSectionSetting(const QString& section) { return QStringLiteral("sketchPalette/folded/") + section; }

bool paletteSectionFolded(const QString& section) {
  return QSettings().value(paletteSectionSetting(section), false).toBool();
}

void setPaletteSectionFolded(const QString& section, bool folded) {
  QSettings settings;
  if (folded) {
    settings.setValue(paletteSectionSetting(section), true);
  } else {
    settings.remove(paletteSectionSetting(section)); // open, as at first
  }
}

QToolButton* makeFoldingHeading(const QString& title, const QString& section, QWidget* body) {
  auto* heading = new QToolButton;
  heading->setObjectName(QStringLiteral("paletteSection_") + section);
  heading->setText(title);
  heading->setAccessibleName(title);
  heading->setToolTip(QObject::tr("Shows or hides %1").arg(title));
  heading->setCheckable(true);
  heading->setAutoRaise(true);
  heading->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  heading->setIconSize(QSize(9, 9));
  heading->setFocusPolicy(Qt::TabFocus);
  QFont font = heading->font();
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * 0.92); // as the palette's captions were
  }
  font.setWeight(QFont::DemiBold);
  heading->setFont(font);
  setRoleStyleSheet(heading, ColorRole::TextSecondary,
                    QStringLiteral("QToolButton { color: %1; border: none; background: transparent; padding: 2px 0px; }"));
  const bool open = !paletteSectionFolded(section);
  heading->setChecked(open);
  heading->setArrowType(open ? Qt::DownArrow : Qt::RightArrow);
  if (!open) {
    body->hide();
  }
  QObject::connect(heading, &QToolButton::toggled, body, [heading, body, title, section](bool shown) {
    heading->setArrowType(shown ? Qt::DownArrow : Qt::RightArrow);
    body->setVisible(shown);
    setPaletteSectionFolded(section, !shown);
    qInfo().noquote() << QStringLiteral("Palette section %1 %2").arg(title, shown ? "shown" : "folded");
  });
  return heading;
}

} // namespace mitcad::sketch
