// SPDX-License-Identifier: MIT
#include "VersionComparison.hpp"

#include <QCoreApplication>
#include <QRegularExpression>
#include <QStringList>

namespace mitcad {
namespace {

// The comparison's own words in the context VersionComparison, where
// lupdate records them too.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(VersionComparison)
};

// A section's title line ("Timeline:"); null for another line.
QString sectionTitle(const QString& line) {
  if (line == QLatin1String("Document:")) {
    return Text::tr("Document:");
  }
  if (line == QLatin1String("Parameters:")) {
    return Text::tr("Parameters:");
  }
  if (line == QLatin1String("Timeline:")) {
    return Text::tr("Timeline:");
  }
  if (line == QLatin1String("Components:")) {
    return Text::tr("Components:");
  }
  if (line == QLatin1String("Occurrences:")) {
    return Text::tr("Occurrences:");
  }
  if (line == QLatin1String("Bodies:")) {
    return Text::tr("Bodies:");
  }
  if (line == QLatin1String("Timeline groups:")) {
    return Text::tr("Timeline groups:");
  }
  if (line == QLatin1String("Named views:")) {
    return Text::tr("Named views:");
  }
  if (line == QLatin1String("Analyses:")) {
    return Text::tr("Analyses:");
  }
  if (line == QLatin1String("Appearances:")) {
    return Text::tr("Appearances:");
  }
  if (line == QLatin1String("Flat Patterns:")) {
    return Text::tr("Flat Patterns:");
  }
  if (line == QLatin1String("Materials:")) {
    return Text::tr("Materials:");
  }
  if (line == QLatin1String("Print profiles:")) {
    return Text::tr("Print profiles:");
  }
  if (line == QLatin1String("Annotations:")) {
    return Text::tr("Annotations:");
  }
  if (line == QLatin1String("Drawings:")) {
    return Text::tr("Drawings:");
  }
  if (line == QLatin1String("Tables:")) {
    return Text::tr("Tables:");
  }
  if (line == QLatin1String("Geometry:")) {
    return Text::tr("Geometry:");
  }
  return QString();
}

// The diff's fixed words of a part (core/model-diff/src/text.rs: a field's
// state, a parameter's kind, a feature's place); null for another part.
QString fixedWord(const QString& part) {
  struct Word {
    const char* english;
    QString shown;
  };
  const Word words[] = {
      {"added", Text::tr("added")},
      {"deleted", Text::tr("deleted")},
      {"changed", Text::tr("changed")},
      {"suppressed", Text::tr("suppressed")},
      {"unsuppressed", Text::tr("unsuppressed")},
      {"hidden", Text::tr("hidden")},
      {"shown", Text::tr("shown")},
      {"shown as the application decides", Text::tr("shown as the application decides")},
      {"grounded", Text::tr("grounded")},
      {"no longer grounded", Text::tr("no longer grounded")},
      {"transparent", Text::tr("transparent")},
      {"opaque", Text::tr("opaque")},
      {"added at the start", Text::tr("added at the start")},
      {"moved to the start", Text::tr("moved to the start")},
      {"now a model parameter", Text::tr("now a model parameter")},
      {"now a user parameter", Text::tr("now a user parameter")},
      {"published on the form", Text::tr("published on the form")},
      {"no longer published on the form", Text::tr("no longer published on the form")},
      {"its form properties changed", Text::tr("its form properties changed")},
      {"placement changed", Text::tr("placement changed")},
      {"no changes", Text::tr("no changes")},
  };
  for (const Word& word : words) {
    if (part == QLatin1String(word.english)) {
      return word.shown;
    }
  }
  return QString();
}

// A measured value as shown: "(not measured)" in the application's words.
QString measured(QString value) {
  return value.replace(QStringLiteral("(not measured)"), Text::tr("(not measured)"));
}

// The diff's fixed forms with values (the values as they are); null for
// another part. `suffixes`: also "%1 changed", "%1 added", "%1 deleted",
// tried after the model's templates.
QString fixedForm(const QString& part, bool suffixes) {
  if (!suffixes) {
    static const QRegularExpression same(QStringLiteral("^volume (.+), area (.+) \\(the same\\)$"));
    static const QRegularExpression movedTurned(QStringLiteral("^placement moved by (.+) mm and turned (.+)°$"));
    static const QRegularExpression moved(QStringLiteral("^placement moved by (.+) mm$"));
    static const QRegularExpression turned(QStringLiteral("^placement turned (.+)°$"));
    if (const QRegularExpressionMatch m = same.match(part); m.hasMatch()) {
      return Text::tr("volume %1, area %2 (the same)").arg(measured(m.captured(1)), measured(m.captured(2)));
    }
    if (const QRegularExpressionMatch m = movedTurned.match(part); m.hasMatch()) {
      return Text::tr("placement moved by %1 mm and turned %2°").arg(m.captured(1), m.captured(2));
    }
    if (const QRegularExpressionMatch m = moved.match(part); m.hasMatch()) {
      return Text::tr("placement moved by %1 mm").arg(m.captured(1));
    }
    if (const QRegularExpressionMatch m = turned.match(part); m.hasMatch()) {
      return Text::tr("placement turned %1°").arg(m.captured(1));
    }
    struct Prefix {
      const char* english;
      QString shown;
    };
    const Prefix prefixes[] = {
        {"added after ", Text::tr("added after %1")},
        {"moved after ", Text::tr("moved after %1")},
        {"renamed from ", Text::tr("renamed from %1")},
        {"now a dimension of ", Text::tr("now a dimension of %1")},
        {"in the group ", Text::tr("in the group %1")},
        {"out of the group ", Text::tr("out of the group %1")},
        {"unit ", Text::tr("unit %1")},
        {"comment ", Text::tr("comment %1")},
        {"owner ", Text::tr("owner %1")},
        {"type ", Text::tr("type %1")},
        {"volume ", Text::tr("volume %1")},
        {"area ", Text::tr("area %1")},
    };
    for (const Prefix& prefix : prefixes) {
      const QLatin1String start(prefix.english);
      if (part.startsWith(start) && part.size() > start.size()) {
        return QString(prefix.shown).arg(measured(part.mid(start.size())));
      }
    }
    return QString();
  }
  struct Suffix {
    const char* english;
    QString shown;
  };
  const Suffix ends[] = {
      {" changed", Text::tr("%1 changed")},
      {" added", Text::tr("%1 added")},
      {" deleted", Text::tr("%1 deleted")},
  };
  for (const Suffix& end : ends) {
    const QLatin1String tail(end.english);
    if (part.endsWith(tail) && part.size() > tail.size()) {
      return QString(end.shown).arg(part.chopped(tail.size()));
    }
  }
  return QString();
}

// A part or a piece of one, without splitting it further.
QString shownPiece(const QString& part, const ModelText& model, bool* found) {
  *found = true;
  if (const QString word = fixedWord(part); !word.isNull()) {
    return word;
  }
  if (const QString form = fixedForm(part, false); !form.isNull()) {
    return form;
  }
  if (const QString shown = model(part); shown != part) {
    return shown;
  }
  if (const QString form = fixedForm(part, true); !form.isNull()) {
    return form;
  }
  *found = false;
  return part;
}

// A line's parts joined by "; ", each shown.
QString shownParts(const QString& text, const ModelText& model) {
  QStringList parts = text.split(QStringLiteral("; "));
  for (QString& part : parts) {
    part = shownComparisonPart(part, model);
  }
  return parts.join(QStringLiteral("; "));
}

// An indented line of a section, without its indent.
QString shownEntry(const QString& entry, const ModelText& model) {
  const QLatin1String total("Total: ");
  const QLatin1String warning("warning: ");
  if (entry.startsWith(total)) {
    return Text::tr("Total: %1").arg(shownParts(entry.mid(total.size()), model));
  }
  if (entry.startsWith(warning)) {
    return Text::tr("warning: %1").arg(model(entry.mid(warning.size())));
  }
  // "<name>: <parts>": the name (a feature's, a body's, a parameter's
  // with its value) as it is.
  const qsizetype colon = entry.indexOf(QStringLiteral(": "));
  if (colon <= 0) {
    return shownParts(entry, model);
  }
  return entry.left(colon + 2) + shownParts(entry.mid(colon + 2), model);
}

QString shownLine(const QString& line, const ModelText& model) {
  if (line.isEmpty()) {
    return line;
  }
  if (line == QLatin1String("No differences")) {
    return Text::tr("No differences");
  }
  const QLatin1String summary("Summary: ");
  if (line.startsWith(summary)) {
    return Text::tr("Summary: %1").arg(shownVersionChanges(line.mid(summary.size()), model));
  }
  if (line.startsWith(QLatin1String("  "))) {
    return QStringLiteral("  ") + shownEntry(line.mid(2), model);
  }
  if (const QString title = sectionTitle(line); !title.isNull()) {
    return title;
  }
  return model(line);
}

} // namespace

QString shownComparisonPart(const QString& english, const ModelText& model) {
  if (english.isEmpty()) {
    return english;
  }
  bool found = false;
  const QString whole = shownPiece(english, model, &found);
  if (found || !english.contains(QStringLiteral(", "))) {
    return whole;
  }
  // Its pieces (a body's "added, volume …, area …", a sketch's counts);
  // pieces that stay as they are join back to the same text.
  QStringList pieces = english.split(QStringLiteral(", "));
  for (QString& piece : pieces) {
    bool own = false;
    piece = shownPiece(piece, model, &own);
  }
  return pieces.join(QStringLiteral(", "));
}

QString shownVersionChanges(const QString& english, const ModelText& model) {
  QStringList parts = english.split(QStringLiteral(", "));
  for (QString& part : parts) {
    bool found = false;
    part = shownPiece(part, model, &found);
  }
  return parts.join(QStringLiteral(", "));
}

QString shownVersionComparison(const QString& english, const ModelText& model) {
  QStringList lines = english.split(QLatin1Char('\n'));
  for (QString& line : lines) {
    line = shownLine(line, model);
  }
  return lines.join(QLatin1Char('\n'));
}

} // namespace mitcad
