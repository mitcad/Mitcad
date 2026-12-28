// SPDX-License-Identifier: MIT
// A component's Color ▸ submenu in the Browser (mitcad#3134, GitHub
// mitcad/Mitcad#1072 and #263; app/COMMANDS.md "Component color palettes"):
// the component palette's eight colors as swatches, the one chosen for the
// component checked, and Reset back to the automatic color. A pick stores the
// color with the component in the design (`set_component_color`, one undo
// step): the Browser's bars, the timeline's bands, the History list, the
// timeline's search, View › Component Colors and the section caps all take
// it, and a variants' family keeps one color (its first component's).
#include <QAction>
#include <QActionGroup>
#include <QJsonObject>
#include <QJsonValue>
#include <QMenu>
#include <QtLogging>

#include "../framework/Icons.hpp"
#include "../framework/Theme.hpp"
#include "BrowserController.hpp"
#include "ComponentColors.hpp"
#include "DocumentHost.hpp"

namespace mitcad {

QMenu* BrowserController::colorMenu(QWidget* owner, const QString& component) {
  auto* submenu = new QMenu(tr("Color"), owner);
  submenu->menuAction()->setIcon(themeIcon(QStringLiteral("appearance")));
  // A variant's colour is its family's (ComponentColors.hpp).
  const QString target = componentColorOwner(m_snapshot.components, component);
  const DocumentSnapshot::Component* stored = m_snapshot.component(target);
  const QString name = stored != nullptr ? stored->name : target;
  const int chosen = componentChosenColor(m_snapshot.components, component);
  const int automatic = [this, &target] {
    for (int i = 1; i < m_snapshot.components.size(); ++i) {
      if (m_snapshot.components.at(i).uid == target) {
        return (i - 1) % kComponentPaletteSize;
      }
    }
    return -1;
  }();
  const auto choose = [this, target, name](int color) {
    if (!canChange()) {
      return;
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_component_color")},
                        {QStringLiteral("component"), target},
                        {QStringLiteral("color"), color >= 0 ? QJsonValue(color) : QJsonValue()}};
    if (m_host.runModelCommand(command)) {
      qDebug().noquote() << (color >= 0 ? QStringLiteral("Component color chosen: %1 color %2").arg(name).arg(color + 1)
                                        : QStringLiteral("Component color reset: %1").arg(name));
    }
  };
  // The palette in effect, in the menu's theme's values.
  const bool dark = isDarkPalette(submenu->palette());
  auto* swatches = new QActionGroup(submenu);
  swatches->setExclusive(true);
  for (int i = 0; i < kComponentPaletteSize; ++i) {
    // The automatic one says so, so that Reset's colour is known.
    const QString text = i == automatic ? tr("Color %1 (automatic)").arg(i + 1) : tr("Color %1").arg(i + 1);
    QAction* swatch = submenu->addAction(swatchIcon(componentColor(i, dark)), text);
    swatch->setCheckable(true);
    swatch->setChecked(i == chosen);
    swatch->setActionGroup(swatches);
    connect(swatch, &QAction::triggered, submenu, [choose, i] { choose(i); });
  }
  submenu->addSeparator();
  QAction* reset = submenu->addAction(tr("Reset"));
  reset->setEnabled(chosen >= 0);
  reset->setToolTip(tr("Back to the color the component has automatically"));
  submenu->setToolTipsVisible(true);
  connect(reset, &QAction::triggered, submenu, [choose] { choose(-1); });
  return submenu;
}

} // namespace mitcad
