// SPDX-License-Identifier: MIT
#include "AboutDialog.hpp"

#include <optional>

#include <QApplication>
#include <QMessageBox>
#include <QObject>
#include <QString>
#include <QWidget>
#include <QtGlobal>
#include <QtLogging>

#include <Standard_Version.hxx>

#include "cloud/CloudClient.hpp"
#include "cloud/CloudService.hpp"
#include "framework/AppSettings.hpp"
#include "framework/TrialIdentity.hpp"
#include "platform/MacChrome.hpp"

namespace mitcad {

void showAboutDialog(QWidget* parent) {
  // The program's name as people read it; the application name stays
  // "Mitcad", as the settings and data folders are keyed on it (mitcad#822).
  const QString name = programName();
  // OCCT's version is the one the program was built against, Qt's the one
  // it runs with.
  const QString occt = QString::fromLatin1(OCC_VERSION_COMPLETE);
  const QString qt = QString::fromLatin1(qVersion());
  // What the About box says besides the name and version.
  QString body;
  if (const std::optional<TrialIdentity>& trial = trialIdentity()) {
    // Which trial it is (mitcad#5973).
    const QString text = (trial->untested()
                              ? QObject::tr("An untested trial version of the channel %1, made from commit %2.")
                              : QObject::tr("A trial version of the channel %1, made from commit %2."))
                             .arg(trial->channel, trial->commit.left(12));
    body += QStringLiteral("<p><b>%1</b></p>").arg(text.toHtmlEscaped());
    qInfo().noquote() << QStringLiteral("About: %1").arg(text);
  }
  body +=
      QStringLiteral("<p>%1</p>")
          .arg(QObject::tr("A parametric desktop CAD application with a history-based modeling workflow.")) +
      QStringLiteral("<p>%1</p>")
          .arg(QObject::tr("Licensed under the MIT license. Copyright (c) 2026 MitCad contributors.")) +
      QStringLiteral("<p>%1</p><ul>").arg(QObject::tr("Built with:")) +
      QStringLiteral("<li>%1</li>")
          .arg(QObject::tr("Open CASCADE Technology %1 (LGPL-2.1 with the Open CASCADE exception)")
                   .arg(occt.toHtmlEscaped())) +
      QStringLiteral("<li>%1</li>").arg(QObject::tr("Qt %1 (LGPL-3.0)").arg(qt.toHtmlEscaped())) +
      QStringLiteral("<li>%1</li>").arg(QObject::tr("FreeType (FreeType License)")) +
      QStringLiteral("<li>%1</li>").arg(QObject::tr("Droid Sans fonts, Google Corporation (Apache-2.0)")) +
      QStringLiteral("<li>%1</li>")
          .arg(QObject::tr("Relief SingleLine font, The Relief SingleLine Project Authors (OFL-1.1)")) +
      // The bundled material dataset (mitcad#1213): its attribution.
      QStringLiteral("<li>%1</li>")
          .arg(QObject::tr("Material data from the material-properties dataset, its contributors (Apache-2.0)")) +
      QStringLiteral("</ul>") +
      QStringLiteral("<p>%1</p>")
          .arg(QObject::tr("Qt is used under the GNU LGPL v3 (<a href=\"https://www.gnu.org/licenses/lgpl-3.0.html\">"
                           "gnu.org/licenses/lgpl-3.0.html</a>)."));
  // MitCad Cloud's address when it is not the default (a test build talking
  // to staging, mitcad-cloud#36): seen at a glance.
  const QString cloud = cloudServiceNote(cloudServiceAddress());
  if (!cloud.isEmpty()) {
    body += QStringLiteral("<p><b>%1</b></p>").arg(cloud.toHtmlEscaped());
    qInfo().noquote() << QStringLiteral("About: %1").arg(cloud);
  }
#if defined(Q_OS_MACOS)
  body += QStringLiteral("<p>3D input device development tools and related technology are provided "
                         "under license from 3Dconnexion. © 3Dconnexion 1992 - 2018. All rights reserved.</p>");
#elif defined(Q_OS_WIN) || defined(Q_OS_LINUX)
  body += QStringLiteral("<p>3D input device development tools and related technology are provided "
                         "under license from 3Dconnexion. © 3Dconnexion 1992 - 2025. All rights reserved.</p>");
#endif
#ifdef MITCAD_MAC_UI
  // The standard About panel shows the name and version itself.
  Q_UNUSED(parent);
  mac::showAboutPanel(body);
  return;
#else
  const QString text =
      QStringLiteral("<h3>%1 %2</h3>").arg(name.toHtmlEscaped(), QApplication::applicationVersion().toHtmlEscaped()) +
      body;
  QMessageBox::about(parent, QObject::tr("About %1").arg(name), text);
#endif
}

} // namespace mitcad
