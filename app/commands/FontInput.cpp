// SPDX-License-Identifier: MIT
#include "FontInput.hpp"

#include <utility>

#include <QDir>
#include <QFileInfo>
#include <QObject>
#include <QPair>
#include <QVector>
#include <QWidget>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/Dialogs.hpp"
#include "../sketch/FontFiles.hpp"

namespace mitcad::cmd {
namespace {

// The font families: the bundled ones first (Droid Sans and the single-line
// font for engraving), then the system's, then the
// files of Preferences' font folders (mitcad#473) and a file `chosen` now
// that is in none of them.
QVector<QPair<QString, QString>> fontChoices(const QString& chosen) {
  QVector<QPair<QString, QString>> choices = {{defaultFontFamily(), defaultFontFamily()},
                                              {sketch::singleLineFontFamily(), sketch::singleLineFontFamily()}};
  for (const QString& family : sketch::installedFontFamilies()) {
    if (family != defaultFontFamily() && family != sketch::singleLineFontFamily()) {
      choices.append({family, family});
    }
  }
  bool listed = sketch::fontFileOfChoice(chosen).isEmpty();
  for (const sketch::FolderFont& font : sketch::savedFolderFonts()) {
    const QString value = sketch::fontFileChoice(font.path);
    choices.append({value, QStringLiteral("%1 (%2)").arg(font.family, QFileInfo(font.path).fileName())});
    listed = listed || value == chosen;
  }
  if (!listed) {
    choices.append({chosen, sketch::fontFileLabel(sketch::fontFileOfChoice(chosen))});
  }
  return choices;
}

} // namespace

QString defaultFontFamily() { return QStringLiteral("Droid Sans"); }

InputDef fontInput(const QString& command, const QString& logName, const QString& id,
                   std::function<DocumentHost*()> host, const QString& first) {
  InputDef input = choiceInput(id, QObject::tr("Font"), {}, first.isEmpty() ? defaultFontFamily() : first);
  input.tooltip = QObject::tr("The text's font; Relief SingleLine CAD is a font of single lines, for engraving");
  input.choicesFor = [id](const CommandState& s) { return fontChoices(s.choice(id)); };
  input.choiceImage = [](const QString& value) { return sketch::fontPreview(value); };
  // The sample in the text's colour on either theme, a line high, and the
  // family's name readable beside it and File… (mitcad#2758, GitHub
  // mitcad/Mitcad#821: a 48 px sample left one letter of the name).
  input.choiceImageMask = true;
  input.choiceImageSize = 24;
  input.choiceShownLength = 12;
  input.buttonText = QObject::tr("File…");
  input.buttonTooltip = QObject::tr("Chooses a font file (.ttf, .otf, .woff, .woff2); its outlines are kept in the "
                                    "design");
  input.onButton = [command, logName, id, host = std::move(host)](const CommandState& s, const CommandContext&) {
    DocumentHost* window = host();
    const QString current = sketch::fontFileOfChoice(s.choice(id));
    const QString path = dialogOpenFileName(
        dynamic_cast<QWidget*>(window), QObject::tr("Font File"),
        current.isEmpty() ? QString() : QFileInfo(current).absolutePath(),
        QObject::tr("Fonts (*.ttf *.otf *.ttc *.woff *.woff2);;All files (*)"));
    if (path.isEmpty()) {
      return;
    }
    qDebug().noquote() << QStringLiteral("%1 font file %2").arg(logName, path);
    if (window == nullptr || !window->chooseInCommand(command, id, sketch::fontFileChoice(QDir::cleanPath(path)))) {
      qInfo().noquote() << QStringLiteral("%1: the font file was not chosen").arg(logName);
    }
  };
  return input;
}

QString fontChoice(const QString& family, const QString& file) {
  if (!file.isEmpty()) {
    return sketch::fontFileChoice(sketch::findFontFile(file, sketch::savedFontFolders()));
  }
  return family.isEmpty() ? defaultFontFamily() : family;
}

} // namespace mitcad::cmd
