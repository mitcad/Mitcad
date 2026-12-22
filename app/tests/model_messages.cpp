// SPDX-License-Identifier: MIT
// The model's messages in the interface language (mitcad#1284): a message
// matched to its template and its values, the values put into the
// translated template, a value that is a message translated in turn, the
// English fallback; and the catalogues the build made: every template of
// core/ (ModelMessageTemplates.cpp) translated in Finnish and marked in the
// pseudo-language, so that no model message is left English.
#include "UnitTests.hpp"
#include "framework/ModelMessages.hpp"

#include <cstdio>
#include <cstring>
#include <vector>

#include <QDir>
#include <QFileInfo>
#include <QHash>
#include <QRegularExpression>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

// The second sentence of a found-again notice (mitcad#5895), part of each
// whole template: for one reference ("a face", "an edge", "a vertex", "a
// region"), several ("faces", ...) or one found as several ("split
// regions", ...).
QString foundAgainWhy(const char* kind) {
  const QString form = QString::fromLatin1(kind);
  const QString fix = QStringLiteral(" Auto Fix in the feature's context menu writes %1 into the feature and clears "
                                     "this warning");
  if (form.startsWith(QStringLiteral("split "))) {
    const QString verb = form.endsWith(QStringLiteral("regions")) ? QStringLiteral("built from") : QStringLiteral("used");
    return QStringLiteral(". MitCad %1 all of them;").arg(verb) + fix.arg(QStringLiteral("them"));
  }
  const bool region = form.contains(QStringLiteral("region"));
  const QString verb = region ? QStringLiteral("built from") : QStringLiteral("used");
  if (form.startsWith(QStringLiteral("a ")) || form.startsWith(QStringLiteral("an "))) {
    const QString noun = region ? QStringLiteral("profile") : form.section(QLatin1Char(' '), 1);
    return QStringLiteral(". MitCad %1 the %2 it found in its place;").arg(verb, noun) +
           fix.arg(QStringLiteral("that ") + noun);
  }
  const QString nouns = region ? QStringLiteral("profiles") : form;
  return QStringLiteral(". MitCad %1 the %2 it found in their place;").arg(verb, nouns) + fix.arg(QStringLiteral("them"));
}
int failures = 0;
void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "model_messages.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expr) check((expr), #expr, __LINE__)

const char* const kTemplates[] = {
    "feature %1 does not exist",
    "%1: parameter %2 does not exist",
    "%1: %2",
    "the geometry kernel does not support %1",
    "patterns of faces",
    "the radius must be positive, got %1",
    "%1 is used by %2; delete them too, or change them first",
    "no translation for this one",
};

// A catalogue of the test's own, a language in capitals: every template
// but the last translated.
QString planted(const char* source) {
  static const QHash<QString, QString> capitals{
      {QStringLiteral("feature %1 does not exist"), QStringLiteral("NO FEATURE %1")},
      {QStringLiteral("%1: parameter %2 does not exist"), QStringLiteral("%1: NO PARAMETER %2")},
      {QStringLiteral("%1: %2"), QStringLiteral("%1: %2")},
      {QStringLiteral("the geometry kernel does not support %1"), QStringLiteral("THE KERNEL CANNOT DO %1")},
      {QStringLiteral("patterns of faces"), QStringLiteral("FACE PATTERNS")},
      {QStringLiteral("the radius must be positive, got %1"), QStringLiteral("RADIUS NOT POSITIVE: %1")},
      {QStringLiteral("%1 is used by %2; delete them too, or change them first"), QStringLiteral("%2 USES %1")},
  };
  const QString english = QString::fromUtf8(source);
  return capitals.value(english, english);
}

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
// The model's messages of mitcad#1626 as a person reads them: each was a
// template with an English word put in as a value ("the curve is a %1, not a
// line" with "spline"), or pieces that matched only "%1 is not %2", and is
// now whole messages in core/ (its own tests pin the English). Translated
// through the catalogue `translator` loaded, none may keep an English word.
void wholeMessagesHaveNoEnglishWord(const mitcad::ModelMessageCatalogue& all, const QTranslator& translator) {
  const char* const messages[] = {
      // GeomRef::error: "%1 is not a plane" and the like, the words a value
      // translated in turn.
      "the face is not a plane",
      "the edge is not a plane",
      "the vertex is not an axis",
      "the sketch curve is not a point",
      "the body is not a face",
      "the face is not an edge",
      "the face is no planar face or frame",
      // A missing edge or face, the feature's name the value.
      "an edge no longer exists after Extrude2",
      "an edge does not exist because Extrude3 failed",
      "a face no longer exists after DeleteFace1",
      "a face does not exist because Extrude3 failed",
      "a face does not exist because Extrude3 is suppressed",
      "a face does not exist because Extrude3 is rolled back",
      // The rotation's notes, a count the value.
      "the rotation turned a constraint off the sketch's axes: its line held parallel or perpendicular to the first "
      "line instead",
      "the rotation turned 4 constraints off the sketch's axes: their lines held parallel or perpendicular to the "
      "first line instead",
      "the rotation turned a dimension off the sketch's axes: now an aligned distance",
      "the rotation turned 2 dimensions off the sketch's axes: now an aligned distance",
      "a constraint deactivated: turned off the sketch's axes by a rotation",
      "3 constraints deactivated: turned off the sketch's axes by a rotation",
      // Equal spacing's axis.
      "equal spacing: two items are at the same place along the x axis; give their order (keep the listed order) or "
      "measure another way",
      "equal spacing: two items are at the same place along the y axis; give their order (keep the listed order) or "
      "measure another way",
      "equal spacing: two items are at the same place along the direction; give their order (keep the listed order) "
      "or measure another way",
      // The chain's ends, at one place or a distance apart.
      "the curves are not one connected chain: a curve ends at another curve's end but on a point of its own; a "
      "Coincident constraint joins them",
      "the curves are not one connected chain: a curve ends 0.005 mm from another curve's end but on a point of its "
      "own; a Coincident constraint joins them",
      // A curve's kind.
      "the curve is a point, not a line",
      "the curve is a circle, not a line",
      "the curve is an arc, not a line",
      "the curve is an ellipse, not a line",
      "the curve is an elliptical arc, not a line",
      "the curve is a spline, not a line",
      "the curve is a fitted spline, not a line",
      "the curve is a point, not a circle or an arc",
      "the curve is a line, not a circle or an arc",
      "the curve is an ellipse, not a circle or an arc",
      "the curve is an elliptical arc, not a circle or an arc",
      "the curve is a spline, not a circle or an arc",
      "the curve is a fitted spline, not a circle or an arc",
      // mitcad#1674: a cut that meets no component (the panel's error), and
      // references a change renamed, each kind and count a whole message
      // (no kind's word put in as a value).
      "No eligible components intersect the cut",
      "No components selected",
      "a face found again after a change in Extrude3. MitCad used the face it found in its place; Auto Fix in the feature's context menu writes that face into the feature and clears this warning",
      "an edge found again after a change in Extrude3. MitCad used the edge it found in its place; Auto Fix in the feature's context menu writes that edge into the feature and clears this warning",
      "a vertex found again after a change in Extrude3. MitCad used the vertex it found in its place; Auto Fix in the feature's context menu writes that vertex into the feature and clears this warning",
      "a region found again after a change in Extrude3. MitCad built from the profile it found in its place; Auto Fix in the feature's context menu writes that profile into the feature and clears this warning",
      "2 faces found again after a change in Extrude3. MitCad used the faces it found in their place; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "2 edges found again after a change in Extrude3. MitCad used the edges it found in their place; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "2 vertices found again after a change in Extrude3. MitCad used the vertices it found in their place; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "2 regions found again after a change in Extrude3. MitCad built from the profiles it found in their place; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "a face found as 2 faces after a change in Extrude3. MitCad used all of them; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "an edge found as 3 edges after a change in Extrude3. MitCad used all of them; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "a vertex found as 2 vertices after a change in Extrude3. MitCad used all of them; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "a region found as 2 regions after a change in Extrude3. MitCad built from all of them; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      // mitcad#1688: a loft's section before the reference, a whole message
      // with it ("section 2" was left English by "%1: %2").
      "section 2: a face found again after a change in Extrude3. MitCad used the face it found in its place; Auto Fix in the feature's context menu writes that face into the feature and clears this warning",
      "section 2: an edge found again after a change in Extrude3. MitCad used the edge it found in its place; Auto Fix in the feature's context menu writes that edge into the feature and clears this warning",
      "section 2: a vertex found again after a change in Extrude3. MitCad used the vertex it found in its place; Auto Fix in the feature's context menu writes that vertex into the feature and clears this warning",
      "section 2: a region found again after a change in Extrude3. MitCad built from the profile it found in its place; Auto Fix in the feature's context menu writes that profile into the feature and clears this warning",
      "section 2: 2 faces found again after a change in Extrude3. MitCad used the faces it found in their place; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "section 2: 2 edges found again after a change in Extrude3. MitCad used the edges it found in their place; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "section 2: 2 vertices found again after a change in Extrude3. MitCad used the vertices it found in their place; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "section 2: 2 regions found again after a change in Extrude3. MitCad built from the profiles it found in their place; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "section 2: a face found as 2 faces after a change in Extrude3. MitCad used all of them; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "section 2: an edge found as 3 edges after a change in Extrude3. MitCad used all of them; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "section 2: a vertex found as 2 vertices after a change in Extrude3. MitCad used all of them; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
      "section 2: a region found as 2 regions after a change in Extrude3. MitCad built from all of them; Auto Fix in the feature's context menu writes them into the feature and clears this warning",
  };
  // The English words of these messages (the values kept as they are,
  // Extrude2 and 0.005, are no words of these).
  static const QStringList kEnglish{
      QStringLiteral("a"),          QStringLiteral("after"),        QStringLiteral("aligned"),
      QStringLiteral("along"),      QStringLiteral("an"),           QStringLiteral("another"),
      QStringLiteral("arc"),        QStringLiteral("at"),           QStringLiteral("axes"),
      QStringLiteral("axis"),       QStringLiteral("back"),         QStringLiteral("because"),
      QStringLiteral("body"),       QStringLiteral("but"),          QStringLiteral("by"),
      QStringLiteral("chain"),      QStringLiteral("circle"),       QStringLiteral("connected"),
      QStringLiteral("constraint"), QStringLiteral("constraints"),  QStringLiteral("curve"),
      QStringLiteral("curves"),     QStringLiteral("deactivated"),  QStringLiteral("dimension"),
      QStringLiteral("dimensions"), QStringLiteral("direction"),    QStringLiteral("distance"),
      QStringLiteral("does"),       QStringLiteral("edge"),         QStringLiteral("ellipse"),
      QStringLiteral("elliptical"), QStringLiteral("end"),          QStringLiteral("ends"),
      QStringLiteral("equal"),      QStringLiteral("exist"),        QStringLiteral("exists"),
      QStringLiteral("face"),       QStringLiteral("failed"),       QStringLiteral("first"),
      QStringLiteral("fitted"),     QStringLiteral("frame"),        QStringLiteral("from"),
      QStringLiteral("held"),       QStringLiteral("instead"),      QStringLiteral("is"),
      QStringLiteral("items"),      QStringLiteral("its"),          QStringLiteral("line"),
      QStringLiteral("lines"),      QStringLiteral("longer"),       QStringLiteral("no"),
      QStringLiteral("not"),        QStringLiteral("now"),          QStringLiteral("of"),
      QStringLiteral("off"),        QStringLiteral("or"),           QStringLiteral("own"),
      QStringLiteral("parallel"),   QStringLiteral("perpendicular"), QStringLiteral("place"),
      QStringLiteral("planar"),     QStringLiteral("plane"),        QStringLiteral("point"),
      QStringLiteral("rolled"),     QStringLiteral("rotation"),     QStringLiteral("same"),
      QStringLiteral("sketch"),     QStringLiteral("spacing"),      QStringLiteral("spline"),
      QStringLiteral("suppressed"), QStringLiteral("the"),          QStringLiteral("their"),
      QStringLiteral("turned"),     QStringLiteral("two"),          QStringLiteral("vertex"),
      // mitcad#1674.
      QStringLiteral("again"),      QStringLiteral("change"),       QStringLiteral("components"),
      QStringLiteral("cut"),        QStringLiteral("edges"),        QStringLiteral("eligible"),
      QStringLiteral("faces"),      QStringLiteral("found"),        QStringLiteral("intersect"),
      QStringLiteral("region"),     QStringLiteral("regions"),      QStringLiteral("selected"),
      QStringLiteral("vertices"),
      // mitcad#1688.
      QStringLiteral("section"),
  };
  const QRegularExpression notLetters(QStringLiteral("[^\\p{L}]+"));
  for (const char* message : messages) {
    const QString shown = all.translate(QString::fromUtf8(message),
                                        [&translator](const char* s) { return translator.translate("ModelMessage", s); });
    const QStringList words = shown.split(notLetters, Qt::SkipEmptyParts);
    for (const QString& word : words) {
      if (kEnglish.contains(word.toLower())) {
        std::fprintf(stderr, "model_messages.cpp: \"%s\" is shown as \"%s\": the English word \"%s\"\n", message,
                     shown.toUtf8().constData(), word.toUtf8().constData());
        ++failures;
        break;
      }
    }
  }
}
#endif
} // namespace

int modelMessageTests() {
  using mitcad::fillTemplate;
  using mitcad::ModelMessageCatalogue;
  const ModelMessageCatalogue catalogue(kTemplates, static_cast<int>(sizeof kTemplates / sizeof kTemplates[0]));
  CHECK(catalogue.size() == 8);

  // The id and the values.
  auto found = catalogue.match(QStringLiteral("feature F12 does not exist"));
  CHECK(found.found() && std::strcmp(catalogue.source(found.index), "feature %1 does not exist") == 0);
  CHECK(found.values == QStringList{QStringLiteral("F12")});
  // The template with the most fixed text wins over "%1: %2".
  found = catalogue.match(QStringLiteral("Fillet1.radius: parameter r2 does not exist"));
  CHECK(found.found() && std::strcmp(catalogue.source(found.index), "%1: parameter %2 does not exist") == 0);
  CHECK(found.values == (QStringList{QStringLiteral("Fillet1.radius"), QStringLiteral("r2")}));
  CHECK(!catalogue.match(QStringLiteral("something the model never says")).found());
  CHECK(!catalogue.match(QString()).found());
  // The whole message, not a part of it.
  CHECK(!catalogue.match(QStringLiteral("the feature F1 does not exist yet")).found());

  // Translated, the values as they are (and in their own order).
  bool untranslated = false;
  CHECK(catalogue.translate(QStringLiteral("feature F12 does not exist"), planted, &untranslated) ==
        QStringLiteral("NO FEATURE F12"));
  CHECK(!untranslated);
  CHECK(catalogue.translate(QStringLiteral("the radius must be positive, got -2.5 mm"), planted) ==
        QStringLiteral("RADIUS NOT POSITIVE: -2.5 mm"));
  // A value that is a message of its own is translated too.
  CHECK(catalogue.translate(QStringLiteral("the geometry kernel does not support patterns of faces"), planted) ==
        QStringLiteral("THE KERNEL CANNOT DO FACE PATTERNS"));
  CHECK(catalogue.translate(QStringLiteral("Extrude2: the radius must be positive, got 0"), planted) ==
        QStringLiteral("Extrude2: RADIUS NOT POSITIVE: 0"));
  // Values with spaces that are no message stay.
  CHECK(catalogue.translate(
            QStringLiteral("Top Plate is used by Hole 1, Hole 2; delete them too, or change them first"), planted) ==
        QStringLiteral("Hole 1, Hole 2 USES Top Plate"));

  // The English fallback: a template without its translation keeps the
  // whole message English, and a text that is no template stays as it is.
  untranslated = false;
  CHECK(catalogue.translate(QStringLiteral("no translation for this one"), planted, &untranslated) ==
        QStringLiteral("no translation for this one"));
  CHECK(untranslated);
  untranslated = false;
  CHECK(catalogue.translate(QStringLiteral("a text of no template"), planted, &untranslated) ==
        QStringLiteral("a text of no template"));
  CHECK(untranslated);
  // Lines, and a lead-in of the application's before ": ".
  CHECK(catalogue.translate(QStringLiteral("feature F1 does not exist\nfeature F2 does not exist"), planted) ==
        QStringLiteral("NO FEATURE F1\nNO FEATURE F2"));
  CHECK(catalogue.translate(QStringLiteral("Export failed: feature F3 does not exist"), planted) ==
        QStringLiteral("Export failed: NO FEATURE F3"));

  // mitcad#3005: a template with a count (%n, a Rust message's
  // {plural_count}). The count is matched as a number and is no value of
  // %1, %2; the language's form for it is asked with the count, as
  // QCoreApplication::translate does, so that a language of three forms
  // (Polish: 2 krawędzie, 5 krawędzi) says each. A translator that gives no
  // count gets one form, its %n filled.
  {
    // The generated list has each such template also as it is with its count
    // numbered ("%1 edges of %2 …"); that one is not matched, so it takes
    // neither a count (the plural form does) nor a lead-in with the count
    // ("Hole1: 12" below: "%1: %2" with the plural form for its value), nor
    // a word in place of the count ("some edges").
    const char* const counted[] = {"%1 edges of %2 were left out", "%n edges of %1 were left out",
                                   "the %1 has %n faces", "%1: %2", "the %1 has %2 faces"};
    const ModelMessageCatalogue plural(counted, 5);
    found = plural.match(QStringLiteral("23 edges of Fillet2 were left out"));
    CHECK(found.found() && std::strcmp(plural.source(found.index), "%n edges of %1 were left out") == 0);
    CHECK(found.count == 23 && found.values == QStringList{QStringLiteral("Fillet2")});
    found = plural.match(QStringLiteral("the box has 6 faces"));
    CHECK(found.found() && found.count == 6 && found.values == QStringList{QStringLiteral("box")});
    // A count is a number: other words make it no match of the template.
    CHECK(!plural.match(QStringLiteral("some edges of Fillet2 were left out")).found());
    CHECK(plural.match(QStringLiteral("feature F12 does not exist")).count == -1);
    const auto forms = [](const char* source, int count) {
      if (std::strcmp(source, "%n edges of %1 were left out") != 0) {
        return QString::fromUtf8(source);
      }
      const int tens = count % 100;
      if (count % 10 >= 2 && count % 10 <= 4 && (tens < 12 || tens > 14)) {
        return QStringLiteral("POMINIĘTO %n KRAWĘDZIE %1");
      }
      return count == 1 ? QStringLiteral("POMINIĘTO %n KRAWĘDŹ %1") : QStringLiteral("POMINIĘTO %n KRAWĘDZI %1");
    };
    // The form for the count, the value put back; %n of a form that kept it
    // is the number.
    CHECK(plural.translate(QStringLiteral("23 edges of Fillet2 were left out"), forms) ==
          QStringLiteral("POMINIĘTO 23 KRAWĘDZIE Fillet2"));
    CHECK(plural.translate(QStringLiteral("5 edges of Fillet2 were left out"), forms) ==
          QStringLiteral("POMINIĘTO 5 KRAWĘDZI Fillet2"));
    CHECK(plural.translate(QStringLiteral("Hole1: 12 edges of Fillet2 were left out"), forms) ==
          QStringLiteral("Hole1: POMINIĘTO 12 KRAWĘDZI Fillet2"));
    // An untranslated plural template (the English back, its number in it)
    // keeps the message English.
    bool english = false;
    CHECK(plural.translate(QStringLiteral("the box has 6 faces"), forms, &english) ==
              QStringLiteral("the box has 6 faces") &&
          english);
    // Without the count: one form, %n the number.
    CHECK(plural.translate(QStringLiteral("2 edges of Fillet2 were left out"),
                           [](const char*) { return QStringLiteral("POMINIĘTO KRAWĘDZIE (%n) %1"); }) ==
          QStringLiteral("POMINIĘTO KRAWĘDZIE (2) Fillet2"));
  }

  // The placeholders.
  CHECK(fillTemplate(QStringLiteral("%2 and %1"), {QStringLiteral("a"), QStringLiteral("b")}) ==
        QStringLiteral("b and a"));
  CHECK(fillTemplate(QStringLiteral("%n of %1"), {QStringLiteral("a")}) == QStringLiteral("%n of a"));
  CHECK(fillTemplate(QStringLiteral("%10 %1"), {QStringLiteral("x")}) == QStringLiteral("x0 x"));
  CHECK(fillTemplate(QStringLiteral("100% %3"), {QStringLiteral("x")}) == QStringLiteral("100% %3"));

  // English shows the model's text as it is.
  CHECK(mitcad::modelMessage(QStringLiteral("feature F12 does not exist")) ==
        QStringLiteral("feature F12 does not exist"));

  // The generated list: templates, each once.
  CHECK(mitcad::kModelMessageTemplateCount > 1000);
  {
    QHash<QString, int> seen;
    for (int i = 0; i < mitcad::kModelMessageTemplateCount; ++i) {
      ++seen[QString::fromUtf8(mitcad::kModelMessageTemplates[i])];
    }
    CHECK(seen.size() == mitcad::kModelMessageTemplateCount);
    CHECK(seen.contains(QStringLiteral("feature %1 does not exist")));
    // A message is shown cleaned of names and ids (mitcad#1327, #1612):
    // the cleaned forms are templates too (mitcad#1635).
    CHECK(seen.contains(QStringLiteral("line c%1 does not exist")));
    CHECK(seen.contains(QStringLiteral("a line does not exist")));
    CHECK(seen.contains(QStringLiteral("a body (from %1) belongs to %2; a feature works on the bodies of its own "
                                       "component (activate that component)")));
    // No second article in a noun phrase that has one (mitcad#1638).
    CHECK(seen.contains(QStringLiteral(
        "the driven dimension (%1) measures nothing, so the dimensions that use it have no value")));
    CHECK(!seen.contains(QStringLiteral(
        "the driven a dimension (%1) measures nothing, so the dimensions that use it have no value")));
    CHECK(seen.contains(QStringLiteral("the mirror line is not a line")));
    CHECK(!seen.contains(QStringLiteral("the mirror a line is not a line")));
    CHECK(!seen.contains(QStringLiteral("a new a body has no participant bodies")));
    // A name where no word of a kind is before it is shown as its kind
    // ("plane F2:top: ...", "plane a face: ..."): that form is a template
    // too (mitcad#1638).
    CHECK(seen.contains(QStringLiteral("plane %1: the face is on several bodies; name the body")));
    CHECK(seen.contains(QStringLiteral("plane a face: the face is on several bodies; name the body")));
    // mitcad#1650: a value named by its kind where it was a positional one
    // ("of the pieces of {region}"), a list of names ("into {region_names}") and
    // a name of any kind ("the projection of {topo}", a form for each kind).
    CHECK(seen.contains(QStringLiteral("a loft section is one region; of the pieces of a region the first is used")));
    CHECK(seen.contains(
        QStringLiteral("a region is split into regions after a change in %1; select the profiles again")));
    for (const char* kind : {"a face", "an edge", "a vertex"}) {
      CHECK(seen.contains(QStringLiteral("the projection of %1 follows its source: nothing to project again")
                              .arg(QLatin1String(kind))));
    }
    // mitcad#1651: the entities a projection does not follow with, after
    // the word of their kind, one sentence for each kind and count; shown
    // as the kinds ("with a curve", "with curves and a point").
    for (const char* entities : {"curve %2", "curves %2", "point %2", "points %2", "curve %2 and point %3",
                                 "curves %2 and point %3", "curve %2 and points %3", "curves %2 and points %3"}) {
      const bool one = std::strcmp(entities, "curve %2") == 0 || std::strcmp(entities, "point %2") == 0;
      const QString tail = one ? QStringLiteral(": nothing like it is in it now, so it keeps its last geometry")
                               : QStringLiteral(": nothing like them is in it now, so they keep their last geometry");
      CHECK(seen.contains(QStringLiteral("the projection of %1 does not follow it with ") +
                          QString::fromLatin1(entities) + tail));
    }
    for (const char* kind : {"a face", "an edge", "a vertex"}) {
      CHECK(seen.contains(QStringLiteral("the projection of %1 does not follow it with a curve: nothing like it is in "
                                         "it now, so it keeps its last geometry")
                              .arg(QLatin1String(kind))));
      CHECK(seen.contains(QStringLiteral("the projection of %1 does not follow it with curves and a point: nothing "
                                         "like them is in it now, so they keep their last geometry")
                              .arg(QLatin1String(kind))));
    }
    // Not the ids as one value, shown with English kind words in it.
    CHECK(!seen.contains(QStringLiteral(
        "the projection of a face does not follow it with %1: nothing like it is in it now, so it keeps its last "
        "geometry")));
    // mitcad#1674: a reference a change renamed, one whole message per kind
    // and count, not the kind's word as a value ("2 regions" was "%1 %2").
    for (const char* kind : {"faces", "edges", "vertices", "regions"}) {
      CHECK(seen.contains(QStringLiteral("%1 %2 found again after a change in %3%4")
                              .arg(QStringLiteral("%1"), QLatin1String(kind), QStringLiteral("%2"),
                                   foundAgainWhy(kind))));
    }
    for (const char* one : {"a face", "an edge", "a vertex", "a region"}) {
      CHECK(seen.contains(QStringLiteral("%1 found again after a change in %2%3")
                              .arg(QLatin1String(one), QStringLiteral("%1"), foundAgainWhy(one))));
    }
    CHECK(seen.contains(QStringLiteral("a region found as %1 regions after a change in %2") +
                        foundAgainWhy("split regions")));
    CHECK(!seen.contains(QStringLiteral("%1 %2 found again after a change in %3")));
    CHECK(!seen.contains(QStringLiteral("%1%2 %3 found again after a change in %4")));
    CHECK(!seen.contains(QStringLiteral("%1 %2 found as %3 %4 after a change in %5")));
    // mitcad#1688: the same with a loft's section before it, the prefix part
    // of each whole message.
    for (const char* kind : {"faces", "edges", "vertices", "regions"}) {
      CHECK(seen.contains(QStringLiteral("section %1: %2 %3 found again after a change in %4%5")
                              .arg(QStringLiteral("%1"), QStringLiteral("%2"), QLatin1String(kind),
                                   QStringLiteral("%3"), foundAgainWhy(kind))));
    }
    for (const char* one : {"a face", "an edge", "a vertex", "a region"}) {
      CHECK(seen.contains(QStringLiteral("section %1: %2 found again after a change in %3%4")
                              .arg(QStringLiteral("%1"), QLatin1String(one), QStringLiteral("%2"),
                                   foundAgainWhy(one))));
    }
    CHECK(seen.contains(QStringLiteral("section %1: a face found as %2 faces after a change in %3") +
                        foundAgainWhy("split faces")));
    CHECK(seen.contains(QStringLiteral("section %1: an edge found as %2 edges after a change in %3") +
                        foundAgainWhy("split edges")));
    CHECK(seen.contains(QStringLiteral("section %1: a vertex found as %2 vertices after a change in %3") +
                        foundAgainWhy("split vertices")));
    CHECK(seen.contains(QStringLiteral("section %1: a region found as %2 regions after a change in %3") +
                        foundAgainWhy("split regions")));
  }
  {
    // A cleaned message is matched to its cleaned template, not to a
    // shorter one whose values would take its words.
    const ModelMessageCatalogue all(mitcad::kModelMessageTemplates, mitcad::kModelMessageTemplateCount);
    found = all.match(QStringLiteral("a line does not exist"));
    CHECK(found.found() && std::strcmp(all.source(found.index), "a line does not exist") == 0);
    found = all.match(QStringLiteral("a body (from Extrude1) belongs to Bracket; a feature works on the bodies of its "
                                     "own component (activate that component)"));
    CHECK(found.found() && std::strcmp(all.source(found.index),
                                       "a body (from %1) belongs to %2; a feature works on the bodies of its own "
                                       "component (activate that component)") == 0);
    CHECK(found.values == (QStringList{QStringLiteral("Extrude1"), QStringLiteral("Bracket")}));
    // mitcad#1638: a phrase with its own article, a kind put in for a name.
    found = all.match(
        QStringLiteral("the driven dimension (d3) measures nothing, so the dimensions that use it have no value"));
    CHECK(found.found() &&
          std::strcmp(all.source(found.index),
                      "the driven dimension (%1) measures nothing, so the dimensions that use it have no value") == 0);
    CHECK(found.values == QStringList{QStringLiteral("d3")});
    found = all.match(QStringLiteral("plane a face: the face is on several bodies; name the body"));
    CHECK(found.found() &&
          std::strcmp(all.source(found.index), "plane a face: the face is on several bodies; name the body") == 0);
    CHECK(found.values.isEmpty());
    // mitcad#1650: a kind put in for a value that was positional, matched to
    // its form with the kind, not to the template with English words as
    // its value.
    found = all.match(QStringLiteral("the projection of an edge follows its source: nothing to project again"));
    CHECK(found.found() && std::strcmp(all.source(found.index),
                                       "the projection of an edge follows its source: nothing to project again") == 0);
    CHECK(found.values.isEmpty());
    found = all.match(
        QStringLiteral("a region is split into regions after a change in Sketch1; select the profiles again"));
    CHECK(found.found() &&
          std::strcmp(all.source(found.index),
                      "a region is split into regions after a change in %1; select the profiles again") == 0);
    CHECK(found.values == QStringList{QStringLiteral("Sketch1")});
    // mitcad#1651: the follow warning as shown, matched to its whole form.
    const char* const unfollowed = "the projection of an edge does not follow it with curves and a point: nothing like "
                                   "them is in it now, so they keep their last geometry";
    found = all.match(QString::fromLatin1(unfollowed));
    CHECK(found.found() && std::strcmp(all.source(found.index), unfollowed) == 0);
    CHECK(found.values.isEmpty());
    // mitcad#1674: the warning of regions a sketch change renamed, matched
    // to its kind's whole message; only the count and the sketch are values.
    found = all.match(QStringLiteral("2 regions found again after a change in Sketch4") + foundAgainWhy("regions"));
    CHECK(found.found() && QString::fromUtf8(all.source(found.index)) ==
                               QStringLiteral("%1 regions found again after a change in %2") + foundAgainWhy("regions"));
    CHECK(found.values == (QStringList{QStringLiteral("2"), QStringLiteral("Sketch4")}));
    found = all.match(QStringLiteral("No eligible components intersect the cut"));
    CHECK(found.found() && std::strcmp(all.source(found.index), "No eligible components intersect the cut") == 0);
    // mitcad#1688: a loft's prefixed notice matched to its own template,
    // not to "%1: %2" with "section 2" as an English value.
    found = all.match(QStringLiteral("section 2: an edge found again after a change in Sketch4") +
                      foundAgainWhy("an edge"));
    CHECK(found.found() &&
          QString::fromUtf8(all.source(found.index)) ==
              QStringLiteral("section %1: an edge found again after a change in %2") + foundAgainWhy("an edge"));
    CHECK(found.values == (QStringList{QStringLiteral("2"), QStringLiteral("Sketch4")}));
    found = all.match(QStringLiteral("section 3: 2 regions found again after a change in Sketch4") +
                      foundAgainWhy("regions"));
    CHECK(found.found() && QString::fromUtf8(all.source(found.index)) ==
                               QStringLiteral("section %1: %2 regions found again after a change in %3") +
                                   foundAgainWhy("regions"));
    CHECK(found.values == (QStringList{QStringLiteral("3"), QStringLiteral("2"), QStringLiteral("Sketch4")}));
    found = all.match(QStringLiteral("section 2: a region found as 2 regions after a change in Sketch4") +
                      foundAgainWhy("split regions"));
    CHECK(found.found() && QString::fromUtf8(all.source(found.index)) ==
                               QStringLiteral("section %1: a region found as %2 regions after a change in %3") +
                                   foundAgainWhy("split regions"));
  }

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  // Every tested catalogue translates every model template.
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const ModelMessageCatalogue all(mitcad::kModelMessageTemplates, mitcad::kModelMessageTemplateCount);
  const struct {
    const char* file;
    bool marked;
    // Italian, Portuguese and Spanish share ordinary words, such
    // as "a", "file", "do", "no", "Spline" and "error", with English;
    // German shares "an", "Spline", "Name"; French "a", "face", "point",
    // "distance", "direction". Korean, as Japanese and Chinese, writes
    // none (mitcad#4011: the errors and warnings Message History lists are
    // its explanations in Korean).
    bool noEnglishWords;
  } languages[] = {{"mitcad_fi.qm", false, true}, {"mitcad_it.qm", false, false},
                   {"mitcad_ja.qm", false, true}, {"mitcad_zh_CN.qm", false, true},
                   {"mitcad_uk.qm", false, true}, {"mitcad_pt_BR.qm", false, false},
                   {"mitcad_es.qm", false, false}, {"mitcad_de.qm", false, false},
                   {"mitcad_fr.qm", false, false}, {"mitcad_pl.qm", false, false},
                   {"mitcad_hu.qm", false, false}, {"mitcad_cs.qm", false, false},
                   {"mitcad_ko.qm", false, true}, {"mitcad_pt_PT.qm", false, false},
                   {"mitcad_bg.qm", false, false}, {"mitcad_ro.qm", false, false},
                   {"mitcad_hr.qm", false, false}, {"mitcad_el.qm", false, false},
                   {"mitcad_nl.qm", false, false},
                   {"mitcad_ga.qm", false, false},
                   {"mitcad_lv.qm", false, false},
                   {"mitcad_mt.qm", false, false},
                   {"mitcad_lt.qm", false, false},
                   {"mitcad_sv.qm", false, false},
                   {"mitcad_sk.qm", false, false},
                   {"mitcad_sl.qm", false, false},
                   {"mitcad_da.qm", false, false},
                   {"mitcad_et.qm", false, false},
                   {"mitcad_tr.qm", false, false},
                   {"mitcad_xx.qm", true, false}};
  for (const auto& language : languages) {
    QTranslator translator;
    const QString file = folder.filePath(QString::fromLatin1(language.file));
    CHECK(QFileInfo::exists(file) && translator.load(file));
    int missing = 0;
    // The generated list and its plural forms (mitcad#3005).
    const std::vector<const char*> sources = mitcad::modelMessageTemplates();
    for (const char* source : sources) {
      const QString text = translator.translate("ModelMessage", source);
      const bool ok = !text.isEmpty() && (!language.marked || text.trimmed().startsWith(QLatin1Char('[')));
      if (!ok && ++missing <= 10) {
        std::fprintf(stderr, "model_messages.cpp: %s has no translation of \"%s\"\n", language.file, source);
      }
    }
    if (missing > 0) {
      // An integration line's check (MITCAD_UNTRANSLATED_ALLOWED=1, set by the
      // check for simulation and features) carries untranslated texts until its
      // merge into dev, where they are translated: there they are notes. The
      // generated pseudo-language still has to be complete.
      const bool allowed =
          !language.marked && qEnvironmentVariable("MITCAD_UNTRANSLATED_ALLOWED") == QLatin1String("1");
      std::fprintf(stderr, "model_messages.cpp: %s: %d of %d model message templates untranslated%s\n", language.file,
                   missing, static_cast<int>(sources.size()), allowed ? " (allowed on an integration line)" : "");
      if (!allowed) {
        ++failures;
      }
    }
    // A model message in the catalogue's language, through the matching:
    // translated, its value kept.
    const QString english = QStringLiteral("feature F12 does not exist");
    const QString shown =
        all.translate(english, [&translator](const char* s) { return translator.translate("ModelMessage", s); });
    CHECK(shown != english && shown.contains(QStringLiteral("F12")));
    CHECK(shown.startsWith(QLatin1Char('[')) == language.marked);
    // Messages as they are shown, cleaned of names and ids (mitcad#1635): a
    // line that does not exist, a body of another component. Whole, in the
    // catalogue's language.
    const auto translated = [&](const QString& message) {
      bool fallback = false;
      const QString text = all.translate(
          message, [&translator](const char* s) { return translator.translate("ModelMessage", s); }, &fallback);
      CHECK(!fallback && text != message);
      CHECK(text.startsWith(QLatin1Char('[')) == language.marked);
      return text;
    };
    const QString line = translated(QStringLiteral("a line does not exist"));
    const QString body = translated(QStringLiteral("a body (from Extrude1) belongs to Bracket; a feature works on "
                                                   "the bodies of its own component (activate that component)"));
    CHECK(body.contains(QStringLiteral("Extrude1")) && body.contains(QStringLiteral("Bracket")));
    // Each as its cleaned template's translation, the values put back.
    CHECK(line == translator.translate("ModelMessage", "a line does not exist"));
    CHECK(body == mitcad::fillTemplate(translator.translate("ModelMessage",
                                                            "a body (from %1) belongs to %2; a feature works on the "
                                                            "bodies of its own component (activate that component)"),
                                       {QStringLiteral("Extrude1"), QStringLiteral("Bracket")}));
    // mitcad#1638: a noun phrase with its article ("the driven dimension",
    // not "the driven a dimension") and a kind put in for a name ("plane a
    // face"), each translated whole: in Finnish no English word is left.
    const QString driven = translated(
        QStringLiteral("the driven dimension (d3) measures nothing, so the dimensions that use it have no value"));
    const QString plane = translated(QStringLiteral("plane a face: the face is on several bodies; name the body"));
    CHECK(driven.contains(QStringLiteral("(d3)")));
    if (language.noEnglishWords) {
      wholeMessagesHaveNoEnglishWord(all, translator);
      const QStringList englishWords{QStringLiteral("a"),         QStringLiteral("an"),       QStringLiteral("the"),
                                     QStringLiteral("driven"),    QStringLiteral("dimension"), QStringLiteral("face"),
                                     QStringLiteral("plane"),     QStringLiteral("measures"), QStringLiteral("body"),
                                     QStringLiteral("bodies"),    QStringLiteral("several"),  QStringLiteral("name"),
                                     QStringLiteral("nothing"),   QStringLiteral("value")};
      for (const QString& finnish : {driven, plane}) {
        const QStringList words = finnish.toLower().split(QRegularExpression(QStringLiteral("[^\\p{L}]+")),
                                                       Qt::SkipEmptyParts);
        for (const QString& word : words) {
          if (englishWords.contains(word)) {
            std::fprintf(stderr, "model_messages.cpp: an English word \"%s\" left in \"%s\"\n",
                         word.toUtf8().constData(), finnish.toUtf8().constData());
            ++failures;
          }
        }
      }
    }
    // mitcad#1650: messages whose topological name was a positional value,
    // its kind put in ("of the pieces of a region", "the projection of an
    // edge"), each translated whole: in Finnish no English word is left.
    const QString pieces =
        translated(QStringLiteral("a loft section is one region; of the pieces of a region the first is used"));
    const QString projection =
        translated(QStringLiteral("the projection of an edge follows its source: nothing to project again"));
    if (language.noEnglishWords) {
      const QStringList englishWords{
          QStringLiteral("a"),      QStringLiteral("an"),      QStringLiteral("the"),     QStringLiteral("of"),
          QStringLiteral("loft"),   QStringLiteral("section"), QStringLiteral("is"),      QStringLiteral("one"),
          QStringLiteral("region"), QStringLiteral("pieces"),  QStringLiteral("first"),   QStringLiteral("used"),
          QStringLiteral("projection"), QStringLiteral("edge"), QStringLiteral("follows"), QStringLiteral("its"),
          QStringLiteral("source"), QStringLiteral("nothing"), QStringLiteral("to"),      QStringLiteral("project"),
          QStringLiteral("again")};
      for (const QString& finnish : {pieces, projection}) {
        const QStringList words = finnish.toLower().split(QRegularExpression(QStringLiteral("[^\\p{L}]+")),
                                                       Qt::SkipEmptyParts);
        for (const QString& word : words) {
          if (englishWords.contains(word)) {
            std::fprintf(stderr, "model_messages.cpp: an English word \"%s\" left in \"%s\"\n",
                         word.toUtf8().constData(), finnish.toUtf8().constData());
            ++failures;
          }
        }
      }
    }
    // mitcad#1651: the warning about the entities a projection does not
    // follow with, for one curve and for several entities of both kinds,
    // and a projection message that names Clean Up Stale Projections
    // (the command's name in the language), each translated whole: in
    // Finnish no English word is left.
    const QString oneCurve = translated(QStringLiteral(
        "the projection of an edge does not follow it with a curve: nothing like it is in it now, so it keeps its "
        "last geometry"));
    const QString several = translated(QStringLiteral(
        "the projection of a face does not follow it with curves and points: nothing like them is in it now, so "
        "they keep their last geometry"));
    const QString stale = translator.translate(
        "ModelMessage",
        "the projection of %1 cannot be projected again: its source is gone (Clean Up Stale Projections unlinks it)");
    CHECK(!stale.isEmpty());
    if (language.noEnglishWords) {
      const QStringList englishWords{
          QStringLiteral("a"),         QStringLiteral("an"),       QStringLiteral("the"),      QStringLiteral("of"),
          QStringLiteral("projection"), QStringLiteral("face"),    QStringLiteral("edge"),     QStringLiteral("does"),
          QStringLiteral("not"),       QStringLiteral("follow"),   QStringLiteral("it"),       QStringLiteral("with"),
          QStringLiteral("curve"),     QStringLiteral("curves"),   QStringLiteral("point"),    QStringLiteral("points"),
          QStringLiteral("and"),       QStringLiteral("nothing"),  QStringLiteral("like"),     QStringLiteral("them"),
          QStringLiteral("is"),        QStringLiteral("in"),       QStringLiteral("now"),      QStringLiteral("so"),
          QStringLiteral("they"),      QStringLiteral("keep"),     QStringLiteral("keeps"),    QStringLiteral("its"),
          QStringLiteral("their"),     QStringLiteral("last"),     QStringLiteral("geometry"), QStringLiteral("clean"),
          QStringLiteral("up"),        QStringLiteral("stale"),    QStringLiteral("projections"),
          QStringLiteral("cannot"),    QStringLiteral("be"),       QStringLiteral("projected"), QStringLiteral("again"),
          QStringLiteral("source"),    QStringLiteral("gone"),     QStringLiteral("unlinks")};
      for (const QString& finnish : {oneCurve, several, stale}) {
        const QStringList words = finnish.toLower().split(QRegularExpression(QStringLiteral("[^\\p{L}]+")),
                                                       Qt::SkipEmptyParts);
        for (const QString& word : words) {
          if (englishWords.contains(word)) {
            std::fprintf(stderr, "model_messages.cpp: an English word \"%s\" left in \"%s\"\n",
                         word.toUtf8().constData(), finnish.toUtf8().constData());
            ++failures;
          }
        }
      }
    }
  }
  // mitcad#3077: every plural template (the count as %n: the mesh tools'
  // counts, the .serp import's and the SolidCraft sketch's left-out items,
  // the sketch's redundant items, an annotation's picks and those of
  // mitcad#3005) matches a message for several as its plural form, its
  // count a number, and every catalogue gives its forms for it.
  {
    const std::vector<const char*> sources = mitcad::modelMessageTemplates();
    const ModelMessageCatalogue withPlurals(sources.data(), static_cast<int>(sources.size()));
    std::vector<const char*> plurals;
    for (const char* source : sources) {
      if (std::strstr(source, "%n") != nullptr) {
        plurals.push_back(source);
      }
    }
    CHECK(plurals.size() >= 50);
    for (const char* source : plurals) {
      // The message for 7 of them, each other value a name.
      QString message = QString::fromUtf8(source);
      message.replace(QStringLiteral("%n"), QStringLiteral("7"));
      for (int k = 9; k >= 1; --k) {
        message.replace(QStringLiteral("%%1").arg(k), QStringLiteral("Name%1").arg(k));
      }
      const mitcad::ModelMessageMatch plural = withPlurals.match(message);
      const bool own =
          plural.found() && std::strcmp(withPlurals.source(plural.index), source) == 0 && plural.count == 7;
      if (!own) {
        std::fprintf(stderr, "model_messages.cpp: \"%s\" is not matched by its plural template \"%s\"\n",
                     message.toUtf8().constData(), source);
        ++failures;
      }
    }
    const char* const files[] = {"mitcad_fi.qm", "mitcad_it.qm", "mitcad_ja.qm", "mitcad_zh_CN.qm",
                                 "mitcad_uk.qm", "mitcad_pt_BR.qm", "mitcad_es.qm", "mitcad_de.qm",
                                 "mitcad_fr.qm", "mitcad_pl.qm", "mitcad_hu.qm", "mitcad_cs.qm",
                                 "mitcad_ko.qm", "mitcad_pt_PT.qm", "mitcad_bg.qm", "mitcad_ro.qm",
                                 "mitcad_hr.qm", "mitcad_el.qm", "mitcad_nl.qm", "mitcad_ga.qm", "mitcad_lv.qm", "mitcad_mt.qm", "mitcad_lt.qm", "mitcad_sv.qm", "mitcad_sk.qm", "mitcad_sl.qm", "mitcad_da.qm", "mitcad_et.qm", "mitcad_tr.qm"};
    for (const char* file : files) {
      QTranslator translator;
      CHECK(translator.load(folder.filePath(QString::fromLatin1(file))));
      for (const char* source : plurals) {
        for (const int count : {1, 2, 5}) {
          if (translator.translate("ModelMessage", source, nullptr, count).isEmpty()) {
            std::fprintf(stderr, "model_messages.cpp: %s has no form for %d of \"%s\"\n", file, count, source);
            ++failures;
          }
        }
      }
    }
    QTranslator hungarian;
    CHECK(hungarian.load(folder.filePath(QStringLiteral("mitcad_hu.qm"))));
    CHECK(withPlurals.translate(QStringLiteral("Removed 2 triangles from the mesh"),
                                [&hungarian](const char* source, int count) {
                                  return hungarian.translate("ModelMessage", source, nullptr, count);
                                }) == QStringLiteral("2 háromszög eltávolítva a hálóból"));
    // European Portuguese uses the plural for zero and the singular for one.
    QTranslator europeanPortuguese;
    CHECK(europeanPortuguese.load(folder.filePath(QStringLiteral("mitcad_pt_PT.qm"))));
    const char* meshTriangles = "Removed %n triangles from the mesh";
    CHECK(europeanPortuguese.translate("ModelMessage", meshTriangles, nullptr, 0) ==
          QStringLiteral("Foram removidos %n triângulos da malha"));
    CHECK(europeanPortuguese.translate("ModelMessage", meshTriangles, nullptr, 1) ==
          QStringLiteral("Foi removido %n triângulo da malha"));
    CHECK(europeanPortuguese.translate("ModelMessage", meshTriangles, nullptr, 2) ==
          QStringLiteral("Foram removidos %n triângulos da malha"));
    // Polish's three forms, through the matching: the count put in, the
    // form for it (1; 2-4; 5 and more).
    QTranslator polish;
    CHECK(polish.load(folder.filePath(QStringLiteral("mitcad_pl.qm"))));
    const auto inPolish = [&](const char* english) {
      return withPlurals.translate(QString::fromUtf8(english), [&polish](const char* s, int count) {
        return polish.translate("ModelMessage", s, nullptr, count);
      });
    };
    CHECK(inPolish("not imported: 3 point clouds") == QStringLiteral("nie zaimportowano: 3 chmury punktów"));
    CHECK(inPolish("not imported: 6 point clouds") == QStringLiteral("nie zaimportowano: 6 chmur punktów"));
    CHECK(inPolish("Removed 2 triangles from the mesh") == QStringLiteral("Usunięto 2 trójkąty z siatki"));
    CHECK(inPolish("Removed 12 triangles from the mesh") == QStringLiteral("Usunięto 12 trójkątów z siatki"));
    CHECK(inPolish("Redundant: 2 constraints follow from the others") ==
          QStringLiteral("Nadmiarowe: 2 wiązania wynikają z pozostałych"));
    CHECK(inPolish("this kind of annotation takes 2 picks") ==
          QStringLiteral("ten rodzaj adnotacji wymaga 2 wskazań"));
    // A count of one is its own whole message, no plural template's.
    CHECK(inPolish("Removed 1 triangle from the mesh") == QStringLiteral("Usunięto 1 trójkąt z siatki"));
    // The version history's counts (after a colon) and the .3dm import's
    // object in words, a value translated in turn.
    CHECK(inPolish("features added: 2") == QStringLiteral("dodane operacje: 2"));
    CHECK(inPolish("the object \"Bracket\" on the layer Parts cannot be read: the data ends early") !=
          QStringLiteral("the object \"Bracket\" on the layer Parts cannot be read: the data ends early"));
  }
#endif
  return failures;
}
MITCAD_UNIT_TEST(modelMessageTests);
