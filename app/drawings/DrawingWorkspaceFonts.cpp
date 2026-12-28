// SPDX-License-Identifier: MIT
// Shape fonts and their substitution in the Drawing workspace (mitcad#4903,
// app/COMMANDS.md "2D drafting: shape fonts and their substitution"): when
// a design's drawing opens, the user's font folders and font map
// (DraftFonts.hpp) are given to the model's font library
// (drafting_font_setup), and the drawing's drafting_fonts answer is
// reported once: a status line warning with the count of the fonts
// substituted or not found, its row in the message history opening Font
// Substitutions, each line logged for the UI tests.
#include "DrawingWorkspace.hpp"

#include <exception>

#include <QDebug>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>

#include "../browser/DocumentHost.hpp"
#include "../framework/MessageLog.hpp"
#include "../mcp/LogNames.hpp"
#include "DraftFonts.hpp"

namespace mitcad::drawings {

void DrawingWorkspace::reportDraftFonts() {
  if (!isOpen()) {
    return;
  }
  // Once per design and drawing: opened again, it says nothing new.
  const QString key = m_host.designId() + QLatin1Char('/') + m_drawing;
  if (key == m_draftFontsReported) {
    return;
  }
  m_draftFontsReported = key;

  // The font folders and the font map, read again for each design (the
  // user may have changed them).
  QJsonArray folders;
  for (const QString& folder : draftFontFolders()) {
    folders.append(folder);
  }
  const QString mapPath = draftFontMapPath();
  QString map;
  QFile file(mapPath);
  if (file.open(QIODevice::ReadOnly | QIODevice::Text)) {
    map = QString::fromUtf8(file.readAll());
  }
  const QJsonObject setup{{QStringLiteral("cmd"), QStringLiteral("drafting_font_setup")},
                          {QStringLiteral("folders"), folders},
                          {QStringLiteral("map"), map}};
  QJsonObject configured;
  if (m_host.runModelCommand(setup, &configured)) {
    for (const QJsonValue& problem : configured.value(QStringLiteral("problems")).toArray()) {
      qDebug().noquote() << QStringLiteral("Drafting font map %1: %2")
                                .arg(QDir::toNativeSeparators(mapPath), logname::text(problem.toString()));
    }
  } else {
    qDebug().noquote() << QStringLiteral("Drafting fonts not set up: %1").arg(logname::text(m_host.lastError()));
  }

  QJsonObject answer;
  try {
    answer = readModel().queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_fonts")},
                                                    {QStringLiteral("drawing"), m_drawing}});
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Drafting fonts not read: %1")
                              .arg(logname::text(QString::fromUtf8(error.what())));
    return;
  }
  const DraftFontReport report = draftFontReport(answer);
  qDebug().noquote() << QStringLiteral("Drafting fonts: %1 of %2 substituted, %3 missing")
                            .arg(answer.value(QStringLiteral("substituted")).toInt())
                            .arg(answer.value(QStringLiteral("fonts")).toArray().size())
                            .arg(answer.value(QStringLiteral("missing")).toInt());
  for (const QString& line : report.logLines) {
    qDebug().noquote() << line;
  }
  if (!report.message.isEmpty()) {
    m_host.showDetailedStatus(report.message, NoticeLevel::Warning, report.details);
  }
}

} // namespace mitcad::drawings
