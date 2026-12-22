// SPDX-License-Identifier: MIT
// A command panel's Help button (mitcad#4943, GitHub mitcad/Mitcad#1648):
// the last button of the panel's title row, in the Docked and the Floating
// layout alike, opens the User Guide in the web browser at the command's
// section (commands/GuideSections.cpp: the guide's heading for the
// command's id, its anchor in the English guide's chapter file that has it,
// mitcad#5699), or at the
// guide's start in the interface language, as Help › User Guide does, for
// a command the guide has no section of its own for. A click logs
// "Panel <command> help opened: <address>"; the button's place is logged
// as "Panel <command> help at x,y" (CommandPanel::addHeaderAction).
#include "MainWindow.hpp"

#include <QAction>
#include <QString>
#include <QStringList>
#include <QUrl>
#include <QtLogging>

#include "commands/GuideSections.hpp"
#include "framework/Command.hpp"
#include "framework/CommandPanel.hpp"
#include "framework/Icons.hpp"
#include "framework/Language.hpp"
#include "framework/UserGuide.hpp"
#include "report/ReportCenter.hpp"

namespace mitcad {
namespace {

// The panel's Help action, owned by `owner` (the panel): its tooltip names
// what it opens, the section's heading where the guide has one.
QAction* guideAction(QObject* owner, const CommandDef& def) {
  const QString heading = guideSection(def.id);
  auto* help = new QAction(themeIcon(QStringLiteral("help-mark")), MainWindow::tr("Help"), owner);
  // "command_panel.help": its button is "commandHeader_help", logged as
  // "Panel <command> help at x,y".
  help->setObjectName(QStringLiteral("command_panel.help"));
  help->setToolTip(heading.isEmpty()
                       ? MainWindow::tr("Opens the User Guide in the web browser")
                       : MainWindow::tr("Opens the User Guide at %1 in the web browser").arg(heading));
  QObject::connect(help, &QAction::triggered, owner, [heading, name = def.name] {
    const QStringList translated =
        QStringLiteral(MITCAD_GUIDE_LANGUAGES).split(QLatin1Char(','), Qt::SkipEmptyParts);
    const QString url = guideSectionUrl(QStringLiteral(MITCAD_GUIDE_URL), translated, interfaceLanguage(), heading,
                                        guideChapter(heading));
    qDebug().noquote() << QStringLiteral("Panel %1 help opened: %2").arg(name, url);
    openExternalUrl(QUrl(url));
  });
  return help;
}

} // namespace

// (The paused AppKit frontend's command form, MITCAD_MACOS_NATIVE_UI, has
// no Help button yet: macOS shows the shared Qt panel.)
void MainWindow::addGuideButton(CommandPanel& panel, const CommandDef& def) {
  panel.addHeaderAction(guideAction(&panel, def));
}

} // namespace mitcad
