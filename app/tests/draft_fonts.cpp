// SPDX-License-Identifier: MIT
// A drawing's shape font substitutions as one report (mitcad#4903): the
// status line's message counts the fonts substituted or not found and
// says nothing when there are none; Font Substitutions lists each font
// once with what it is drawn with and why, the fonts not drawn apart, and
// the font folders; each line is logged. The font folders and the font
// map file from the environment. The model's side is tested in
// core/model-tests/api/src/drafting_fonts_4903_tests.rs.
#include "UnitTests.hpp"
#include "drawings/DraftFonts.hpp"

#include <QDir>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

#include <cstdio>

namespace {

QJsonObject probeFont(const QString& font, const QString& role, const QString& by, const QString& used,
                      const QStringList& styles) {
  QJsonObject entry{{QStringLiteral("font"), font},
                    {QStringLiteral("role"), role},
                    {QStringLiteral("by"), by},
                    {QStringLiteral("substituted"), by != QStringLiteral("found")},
                    {QStringLiteral("styles"), QJsonArray::fromStringList(styles)}};
  if (!used.isEmpty()) {
    entry.insert(QStringLiteral("used"), used);
  }
  return entry;
}

} // namespace

int draftFontsTests() {
  using namespace mitcad::drawings;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_fonts: %s\n", message);
      ++failures;
    }
  };

  // Nothing substituted: no message.
  const QJsonArray found{probeFont(QStringLiteral("romans.shx"), QStringLiteral("text"), QStringLiteral("found"),
                                   QStringLiteral("romans.shx"), {QStringLiteral("Notes")})};
  const DraftFontReport quiet = draftFontReport(QJsonObject{{QStringLiteral("substituted"), 0},
                                                            {QStringLiteral("missing"), 0},
                                                            {QStringLiteral("fonts"), found},
                                                            {QStringLiteral("substitutions"), QJsonArray()}});
  check(quiet.message.isEmpty() && quiet.details.isEmpty() && quiet.logLines.isEmpty(),
        "no font substituted: nothing is said");

  // Three substituted, one of them a big font not found.
  const QJsonArray substitutions{
      probeFont(QStringLiteral("simplex"), QStringLiteral("text"), QStringLiteral("table"),
                QStringLiteral("romans.shx"), {QStringLiteral("Title"), QStringLiteral("Notes")}),
      probeFont(QStringLiteral("nofont.shx"), QStringLiteral("text"), QStringLiteral("default"),
                QStringLiteral("MitCad Lines"), {QStringLiteral("Odd")}),
      probeFont(QStringLiteral("gbcbig.shx"), QStringLiteral("big"), QStringLiteral("missing"), QString(),
                {QStringLiteral("Asian")})};
  const DraftFontReport report =
      draftFontReport(QJsonObject{{QStringLiteral("substituted"), 3},
                                  {QStringLiteral("missing"), 1},
                                  {QStringLiteral("folders"), QJsonArray{QStringLiteral("/fonts")}},
                                  {QStringLiteral("substitutions"), substitutions}});
  check(report.message.startsWith(QStringLiteral("3 font")) && report.message.contains(QStringLiteral("not found")),
        "the message counts the fonts substituted or not found");
  check(report.details.window == QStringLiteral("Font Substitutions") && report.details.title == report.message,
        "the details are Font Substitutions under the message");
  check(report.details.sections.size() == 3, "drawn with other fonts, not drawn and the font folders");
  if (report.details.sections.size() == 3) {
    const QStringList drawn = report.details.sections[0].second;
    check(report.details.sections[0].first == QStringLiteral("Drawn with other fonts") && drawn.size() == 2,
          "the fonts drawn with others");
    check(drawn.value(0) == QStringLiteral("simplex (text styles Title, Notes): drawn with romans.shx, a font of its "
                                           "family."),
          "an alternative of its family, with the styles naming it");
    check(drawn.value(1) == QStringLiteral("nofont.shx (text style Odd): drawn with MitCad Lines, the default font."),
          "the default font, MitCad's own by its name");
    const QStringList notDrawn = report.details.sections[1].second;
    check(report.details.sections[1].first == QStringLiteral("Not drawn") && notDrawn.size() == 1 &&
              notDrawn.value(0).startsWith(QStringLiteral("gbcbig.shx (text style Asian): not found")),
          "a big font not found is not drawn");
    check(report.details.sections[2].first == QStringLiteral("Font folders") &&
              report.details.sections[2].second == QStringList{QDir::toNativeSeparators(QStringLiteral("/fonts"))},
          "the font folders");
  }
  check(report.logLines.size() == 3 &&
            report.logLines.value(0).startsWith(QStringLiteral("Drafting font substituted: simplex")),
        "each substitution logged");

  // A shape file, and no font folder.
  const DraftFontReport shapes = draftFontReport(QJsonObject{
      {QStringLiteral("substituted"), 1},
      {QStringLiteral("missing"), 1},
      {QStringLiteral("substitutions"),
       QJsonArray{probeFont(QStringLiteral("ltypeshp.shx"), QStringLiteral("shapes"), QStringLiteral("missing"),
                            QString(), {})}}});
  check(shapes.details.sections.size() == 2 &&
            shapes.details.sections[0].second.value(0).contains(QStringLiteral("shapes of its line types")) &&
            shapes.details.sections[1].second == QStringList{QStringLiteral("None")},
        "a shape file's line, and no font folder");

  // The font folders: the settings folder's, then the environment's.
  qputenv("MITCAD_DRAFTING_FONTS", QDir::listSeparator() == QLatin1Char(';') ? "C:/a;;C:/b" : "/a::/b");
  const QStringList folders = draftFontFolders();
  check(folders.size() == 3 && folders.first().endsWith(QStringLiteral("fonts")), "the settings folder's fonts first");
  qunsetenv("MITCAD_DRAFTING_FONTS");
  check(draftFontFolders().size() == 1, "without the variable, the settings folder's alone");
  qputenv("MITCAD_DRAFTING_FONT_MAP", "/tmp-not-used/map.txt");
  check(draftFontMapPath() == QStringLiteral("/tmp-not-used/map.txt"), "the font map from the environment");
  qunsetenv("MITCAD_DRAFTING_FONT_MAP");
  check(draftFontMapPath().endsWith(QStringLiteral("drafting-fonts.txt")), "else in the settings folder");
  return failures;
}
MITCAD_UNIT_TEST(draftFontsTests);
