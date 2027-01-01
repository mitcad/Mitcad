// SPDX-License-Identifier: MIT
// The model's messages in the interface language (mitcad#1284): a message
// matched to its template and its values, the values put into the
// translated template, a value that is a message translated in turn, the
// English fallback; and the catalogues the build made: every template of
// core/ (ModelMessageTemplates.cpp) translated in Finnish and marked in the
// pseudo-language, which the build makes from the same generated lists, so
// that no model message is left English.
#include "UnitTests.hpp"
#include "framework/ModelMessages.hpp"

#include <cstdio>
#include <cstring>
#include <iterator>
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
      // mitcad#6130: the geometry's notes a feature warns with: the Shell's
      // (the first two the reporter's), and one of each of the others.
      "the inside of the wall runs past a face, which is too small or too tightly curved for it to follow",
      "a rounding over 2 faces closes up at this wall thickness, which is not less than its radius; the inside of "
      "the wall meets in an edge there",
      "the inside of the wall runs past 3 faces, which are too small or too tightly curved for it to follow",
      "a rounding closes up at this wall thickness, which is not less than its radius; the inside of the wall meets "
      "in an edge there",
      "the wall does not fit under a face; it is left solid there",
      "the wall does not fit under 5 faces; the body is left solid there",
      "the wall is thinner than 2 mm beside a face: down to 1.55 mm (0.45 mm less)",
      "the wall is thinner than 2 mm beside 4 faces: down to 1.55 mm (0.45 mm less)",
      "The fillet hangs 0.3 mm past the edge of the face beside it, where a fillet of concave edges only fills the "
      "corner between its faces. Check the result.",
      "the chamfer leaves 2 small pieces of a face it takes away, which could not be removed: check the result",
      "the start of the rib's curves has no bodies to be continued to; it stays where it is drawn",
      "the item is shown in straight pieces here: its solid could not be made smooth along the route",
      // mitcad#7742: a thread that does not fit its face ("larger", "minor" and "the hole's" were values): a shaft and
      // a hole, too large and too small, with and without what to change by hand (the first the reported one), a design
      // in inches, a custom thread, the wall it cuts through; and the warnings put together the same way.
      "M6x1 (Ø6 mm) on a face (Ø8 mm): the face's diameter is 2 mm larger than the thread's major diameter; the shaft "
      "has to be changed by hand (the face's curve is in none of the feature's sketches)",
      "M6x1 (Ø6 mm) on a face (Ø8 mm): the face's diameter is 2 mm larger than the thread's major diameter",
      "M6x1 (Ø6 mm) on a face (Ø4 mm): the face's diameter is 2 mm smaller than the thread's major diameter; the shaft "
      "has to be changed by hand (the face was made by Gear1, not from a dimension)",
      "M6x1 (Ø0.2362 in) on a face (Ø0.1575 in): the face's diameter is 0.0787 in smaller than the thread's major "
      "diameter",
      "M8x1.25 (Ø8 mm, minor Ø6.647 mm) on a face (Ø9 mm): the hole's diameter is 2.353 mm larger than the thread's "
      "minor diameter; the hole has to be changed by hand (the face's diameter comes from several dimensions of S1)",
      "M8x1.25 (Ø8 mm, minor Ø6.647 mm) on a face (Ø9 mm): the hole's diameter is 2.353 mm larger than the thread's "
      "minor diameter",
      "M8x1.25 (Ø8 mm, minor Ø6.647 mm) on a face (Ø5 mm): the hole's diameter is 1.647 mm smaller than the thread's "
      "minor diameter; the hole has to be changed by hand (no dimension of S1 sets the face's diameter)",
      "M8x1.25 (Ø8 mm, minor Ø6.647 mm) on a face (Ø5 mm): the hole's diameter is 1.647 mm smaller than the thread's "
      "minor diameter",
      "custom 12x3 (Ø12 mm, minor Ø8.752 mm) on a face (Ø5 mm): the hole's diameter is 3.752 mm smaller than the "
      "thread's minor diameter",
      "M10x1.5 (Ø10 mm, minor Ø8.376 mm) on a face (Ø8.5 mm): the thread cut through the 0.65 mm wall behind the face",
      "custom 12x3: the thread left nothing of a body",
      "the shaft fitted to the thread: S1's dimension 8 mm is now 6 mm",
      "change the shaft by hand (the face's curve is in none of the feature's sketches)",
      "the snap fit's arm 1 mm is thinner than the smallest wall of ABS, 1.2 mm",
      // mitcad#7900: a joinery cut's three messages name the cut in words.
      "the half-lap cut does not meet the component",
      "the half-lap cut leaves nothing of the component",
      "the half-lap cut: the boolean operation failed",
      // mitcad#7920: joinery's other texts name the joint in words.
      "the half-lap cut's size must be greater than zero",
      "the members run along one axis: no half-lap there",
      "a housing takes an end on a side: these members cross",
      "Connect half-lap",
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
      // mitcad#6130.
      QStringLiteral("are"),        QStringLiteral("beside"),       QStringLiteral("between"),
      QStringLiteral("bodies"),     QStringLiteral("chamfer"),      QStringLiteral("check"),
      QStringLiteral("closes"),     QStringLiteral("concave"),      QStringLiteral("corner"),
      QStringLiteral("curved"),     QStringLiteral("down"),         QStringLiteral("drawn"),
      QStringLiteral("fillet"),     QStringLiteral("fills"),        QStringLiteral("fit"),
      QStringLiteral("follow"),     QStringLiteral("hangs"),        QStringLiteral("here"),
      QStringLiteral("inside"),     QStringLiteral("it"),           QStringLiteral("leaves"),
      QStringLiteral("left"),       QStringLiteral("less"),         QStringLiteral("meets"),
      QStringLiteral("only"),       QStringLiteral("past"),         QStringLiteral("pieces"),
      QStringLiteral("radius"),     QStringLiteral("result"),       QStringLiteral("rounding"),
      QStringLiteral("route"),      QStringLiteral("runs"),         QStringLiteral("shown"),
      QStringLiteral("small"),      QStringLiteral("smooth"),       QStringLiteral("solid"),
      QStringLiteral("start"),      QStringLiteral("stays"),        QStringLiteral("straight"),
      QStringLiteral("takes"),      QStringLiteral("than"),         QStringLiteral("there"),
      QStringLiteral("thickness"),  QStringLiteral("thinner"),      QStringLiteral("tightly"),
      QStringLiteral("too"),        QStringLiteral("under"),        QStringLiteral("wall"),
      QStringLiteral("where"),      QStringLiteral("which"),
      // mitcad#7742.
      QStringLiteral("arm"),        QStringLiteral("behind"),       QStringLiteral("changed"),
      QStringLiteral("comes"),      QStringLiteral("custom"),
      QStringLiteral("diameter"),   QStringLiteral("feature"),      QStringLiteral("hand"),
      QStringLiteral("has"),        QStringLiteral("hole"),         QStringLiteral("larger"),
      QStringLiteral("made"),       QStringLiteral("major"),        QStringLiteral("minor"),
      QStringLiteral("none"),       QStringLiteral("nothing"),      QStringLiteral("shaft"),
      QStringLiteral("sketches"),   QStringLiteral("smaller"),      QStringLiteral("smallest"),
      QStringLiteral("thread"),     QStringLiteral("through"),
      // mitcad#7900.
      QStringLiteral("boolean"),    QStringLiteral("component"),    QStringLiteral("half"),
      QStringLiteral("lap"),        QStringLiteral("meet"),         QStringLiteral("operation"),
      // mitcad#7920.
      QStringLiteral("connect"),    QStringLiteral("cross"),        QStringLiteral("greater"),
      QStringLiteral("half"),       QStringLiteral("housing"),      QStringLiteral("lap"),
      QStringLiteral("members"),    QStringLiteral("must"),         QStringLiteral("run"),
      QStringLiteral("side"),       QStringLiteral("size"),         QStringLiteral("these"),
      QStringLiteral("zero"),
  };
  const QRegularExpression notLetters(QStringLiteral("[^\\p{L}]+"));
  for (const char* message : messages) {
    const QString shown = all.translate(QString::fromUtf8(message), [&translator](const char* s, int count) {
      return translator.translate("ModelMessage", s, nullptr, count);
    });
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

// The notes the geometry words and a feature passes on (mitcad#6141: the
// Shell's was shown as "%1 is not %2" in Japanese with English clauses in
// it), as the geometry says them, each with the template it is matched to:
// a whole message in core/ (GEOMETRY_NOTES, GEOMETRY_INFOS and
// DRESSUP_FINDINGS beside the feature, whose tests hold them to the
// geometry's words).
struct GeometryNote {
  const char* message;
  const char* source;
};
const GeometryNote kGeometryNotes[] = {
    // The reported design's: a rounding of 1.5 under a wall of 2.
    {"a rounding closes up at this wall thickness, which is not less than its radius; the inside of the wall meets in "
     "an edge there",
     "a rounding closes up at this wall thickness, which is not less than its radius; the inside of the wall meets in "
     "an edge there"},
    {"a rounding over 3 faces closes up at this wall thickness, which is not less than its radius; the inside of the "
     "wall meets in an edge there",
     "a rounding over %n faces closes up at this wall thickness, which is not less than its radius; the inside of the "
     "wall meets in an edge there"},
    {"the wall does not fit under a face; it is left solid there",
     "the wall does not fit under a face; it is left solid there"},
    {"the wall does not fit under 4 faces; the body is left solid there",
     "the wall does not fit under %n faces; the body is left solid there"},
    {"the inside of the wall runs past a face, which is too small or too tightly curved for it to follow",
     "the inside of the wall runs past a face, which is too small or too tightly curved for it to follow"},
    {"the inside of the wall runs past 2 faces, which are too small or too tightly curved for it to follow",
     "the inside of the wall runs past %n faces, which are too small or too tightly curved for it to follow"},
    {"the wall is thinner than 2.5 mm beside a face: down to 1.41 mm (1.09 mm less)",
     "the wall is thinner than %1 mm beside a face: down to %2 mm (%3 mm less)"},
    {"the wall is thinner than 2.5 mm beside 6 faces: down to 1.41 mm (1.09 mm less)",
     "the wall is thinner than %1 mm beside %n faces: down to %2 mm (%3 mm less)"},
    // (mitcad#6268)
    {"the wall could not be measured beside a face; it may not be as thick as given there",
     "the wall could not be measured beside a face; it may not be as thick as given there"},
    {"the wall could not be measured beside 8 faces; it may not be as thick as given there",
     "the wall could not be measured beside %n faces; it may not be as thick as given there"},
    // Fillet and Chamfer.
    {"the fillet is built 0.1 % smaller than asked and leaves a sliver of a face it should take away: at its exact "
     "size the geometry kernel cannot build it",
     "the fillet is built 0.1 % smaller than asked and leaves a sliver of a face it should take away: at its exact "
     "size the geometry kernel cannot build it"},
    {"the miter corner type shapes nothing here: no three beveled edges meet at a vertex",
     "the miter corner type shapes nothing here: no three beveled edges meet at a vertex"},
    {"the chamfer leaves a small piece of a face it takes away, which could not be removed: check the result",
     "the chamfer leaves a small piece of a face it takes away, which could not be removed: check the result"},
    {"the fillet leaves 2 small pieces of a face it takes away, which could not be removed: check the result",
     "the fillet leaves %n small pieces of a face it takes away, which could not be removed: check the result"},
    // What the check of their results found: one to three findings, each a
    // message of its own, one with a count of the other places.
    {"The fillet reaches 0.35 mm out of the body, where a fillet of convex edges only takes material away: it folds "
     "back on itself or ends in a spike there. Check the result.",
     "%1. Check the result."},
    {"The fillet runs onto a face beside it and leaves an edge there, 35 degrees between the faces (and 2 more edges). "
     "The fillet cuts a face it runs over down to a sliver: it leaves a notch there (and 1 more). Check the result.",
     "%1. %2. Check the result."},
    {"A face of the chamfer reaches 0.35 mm into the body, where a chamfer of concave edges only adds material: it "
     "folds back on itself or ends in a spike there (and on 2 more faces). The chamfer hangs 1.2 mm past the edge of "
     "the face beside it, where a chamfer of concave edges only fills the corner between its faces (and on 1 more "
     "face). A face beside the chamfer is turned over on its surface (it faces into the body), where the chamfer hangs "
     "out past it (and 1 more face). Check the result.",
     "%1. %2. %3. Check the result."},
    // The rib, the web and the flexible route.
    {"the start of the rib's curves meets no face of the bodies when continued along its curve; it stays where it is "
     "drawn",
     "the start of the rib's curves meets no face of the bodies when continued along its curve; it stays where it is "
     "drawn"},
    {"an end of the web's curves has no bodies to be continued to; it stays where it is drawn",
     "an end of the web's curves has no bodies to be continued to; it stays where it is drawn"},
    {"the item is shown in straight pieces here: its solid could not be made smooth along the route",
     "the item is shown in straight pieces here: its solid could not be made smooth along the route"},
    // What is no warning (mitcad#6153): the information and the panel's
    // remarks of a fillet or a chamfer; the joined faces' as it is shown,
    // without their names.
    {"the fillet is built 0.1 % smaller than asked: at its exact size it takes a face away, which the geometry kernel "
     "cannot build",
     "the fillet is built 0.1 % smaller than asked: at its exact size it takes a face away, which the geometry kernel "
     "cannot build"},
    {"The fillet's tangent chain stops where other sharp edges meet: an edge that continues it is left sharp.",
     "The fillet's tangent chain stops where other sharp edges meet: an edge that continues it is left sharp."},
    {"The fillet's tangent chain stops where other sharp edges meet: 3 edges that continue it are left sharp.",
     "The fillet's tangent chain stops where other sharp edges meet: %n edges that continue it are left sharp."},
    {"the chamfer is built 0.1 % smaller than asked: at its exact size it takes a face away, which the geometry kernel "
     "cannot build",
     "the chamfer is built 0.1 % smaller than asked: at its exact size it takes a face away, which the geometry kernel "
     "cannot build"},
    {"The chamfer's tangent chain stops where other sharp edges meet: an edge that continues it is left sharp.",
     "The chamfer's tangent chain stops where other sharp edges meet: an edge that continues it is left sharp."},
    {"The chamfer's tangent chain stops where other sharp edges meet: 3 edges that continue it are left sharp.",
     "The chamfer's tangent chain stops where other sharp edges meet: %n edges that continue it are left sharp."},
    {"where a tangent continuous rounding meets a curvature continuous corner, the corner is tangent continuous (G1) "
     "to it, curvature continuous (G2) elsewhere",
     "where a tangent continuous rounding meets a curvature continuous corner, the corner is tangent continuous (G1) "
     "to it, curvature continuous (G2) elsewhere"},
    {"the rounding is kept as the bodies stored in the imported file have it, although its edges end up to 0.35 mm "
     "away from where they meet",
     "the rounding is kept as the bodies stored in the imported file have it, although its edges end up to %1 mm away "
     "from where they meet"},
    {"the rounding is kept as the bodies stored in the imported file have it, although it does not close cleanly",
     "the rounding is kept as the bodies stored in the imported file have it, although it does not close cleanly"},
    {"the faces lie on one surface but stay apart: joined, the body would not be valid",
     "the faces lie on one surface but stay apart: joined, the body would not be valid"},
};

// The joined faces' information with the names the geometry gives it: only
// matched, its names being the same in every language (mitcad#6153).
const GeometryNote kNamedGeometryNotes[] = {
    {"the faces F2:side(c1), F4:side(c3)#2 lie on one surface but stay apart: joined, the body would not be valid",
     "the faces %1 lie on one surface but stay apart: joined, the body would not be valid"},
};

void geometryNotesMatch(const mitcad::ModelMessageCatalogue& all) {
  std::vector<GeometryNote> notes(std::begin(kGeometryNotes), std::end(kGeometryNotes));
  notes.insert(notes.end(), std::begin(kNamedGeometryNotes), std::end(kNamedGeometryNotes));
  for (const GeometryNote& note : notes) {
    const mitcad::ModelMessageMatch found = all.match(QString::fromUtf8(note.message));
    if (!found.found() || std::strcmp(all.source(found.index), note.source) != 0) {
      std::fprintf(stderr, "model_messages.cpp: \"%s\" is matched to \"%s\", not to \"%s\"\n", note.message,
                   found.found() ? all.source(found.index) : "", note.source);
      ++failures;
    }
  }
}

// Each of them whole in the catalogue's language, also what is inside it:
// none of these English words, which no language of ours writes, is left,
// its numbers kept; Japanese, Chinese and Korean write no Latin letters in
// them but the unit's and the G of G1 and G2 (continuity).
void geometryNotesAreWhole(const mitcad::ModelMessageCatalogue& all, const QTranslator& translator, const char* file) {
  static const QRegularExpression english(
      QStringLiteral("\\b(the|which|where|there|its|wall|rounding|closes|leaves|stays|drawn|beside)\\b"),
      QRegularExpression::CaseInsensitiveOption);
  static const QRegularExpression latin(QStringLiteral("[A-Za-z]+"));
  static const QRegularExpression number(QStringLiteral("[0-9]+\\.[0-9]+"));
  const QString name = QString::fromLatin1(file);
  const bool noLatin = name.contains(QStringLiteral("_ja.")) || name.contains(QStringLiteral("_zh_CN.")) ||
                       name.contains(QStringLiteral("_ko."));
  // (A bundle checked before its texts are translated, mitcad#1335: a note
  // with a template not translated yet is not read.)
  const bool allowed = qEnvironmentVariable("MITCAD_UNTRANSLATED_ALLOWED") == QLatin1String("1");
  for (const GeometryNote& note : kGeometryNotes) {
    bool missing = false;
    const QString message = QString::fromUtf8(note.message);
    const QString shown = all.translate(message, [&](const char* source, int count) {
      const QString text = translator.translate("ModelMessage", source, nullptr, count);
      missing = missing || text.isEmpty();
      return text;
    });
    if (missing && allowed) {
      continue;
    }
    QString left = missing ? QStringLiteral("(a template not translated)") : english.match(shown).captured();
    if (left.isEmpty() && noLatin) {
      for (QRegularExpressionMatchIterator it = latin.globalMatch(shown); it.hasNext() && left.isEmpty();) {
        const QString word = it.next().captured();
        left = word == QLatin1String("mm") || word == QLatin1String("G") ? QString() : word;
      }
    }
    // (The template's own "0.1 %" may take the language's decimal comma;
    // the other numbers are values.)
    for (QRegularExpressionMatchIterator it = number.globalMatch(message); it.hasNext() && left.isEmpty();) {
      const QString value = it.next().captured();
      left = value == QLatin1String("0.1") || shown.contains(value) ? QString() : value + QStringLiteral(" (lost)");
    }
    if (!left.isEmpty()) {
      std::fprintf(stderr, "model_messages.cpp: %s: \"%s\" is shown as \"%s\": %s\n", file, note.message,
                   shown.toUtf8().constData(), left.toUtf8().constData());
      ++failures;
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

  // mitcad#6130: a template of one or two words does not take a sentence of
  // several clauses. The reporter's line, a note of the geometry that was no
  // template, was shown half in Japanese by "%1 is not %2".
  {
    const char* const general[] = {"%1 is not %2", "%1: %2", "the wall is closed; open it"};
    const ModelMessageCatalogue few(general, 3);
    const auto japanese = [](const char* source) {
      if (std::strcmp(source, "%1 is not %2") == 0) {
        return QStringLiteral("%1は%2ではありません");
      }
      if (std::strcmp(source, "the wall is closed; open it") == 0) {
        return QStringLiteral("壁が閉じています。開いてください");
      }
      return QString::fromUtf8(source);
    };
    const QString reported =
        QStringLiteral("a rounding over 2 faces closes up at this wall thickness, which is not less than its radius; "
                       "the inside of the wall meets in an edge there");
    bool english = false;
    CHECK(few.translate(reported, japanese, &english) == reported && english);
    // After a lead-in and among other lines too.
    CHECK(few.translate(QStringLiteral("the edge is not a line\n") + reported, japanese) ==
          QStringLiteral("the edgeはa lineではありません\n") + reported);
    // A value without clauses is taken as before, and so is one that is a
    // message of its own, "; " in it or not.
    CHECK(few.translate(QStringLiteral("Edge 2 is not Edge 3"), japanese) ==
          QStringLiteral("Edge 2はEdge 3ではありません"));
    CHECK(few.translate(QStringLiteral("this is not the wall is closed; open it"), japanese) ==
          QStringLiteral("thisは壁が閉じています。開いてくださいではありません"));
    // A template without words puts none in: its value is translated in turn.
    CHECK(few.translate(QStringLiteral("Shell1: the wall is closed; open it"), japanese) ==
          QStringLiteral("Shell1: 壁が閉じています。開いてください"));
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
    // mitcad#7261: a face whole again and an edge on a renumbered piece, and
    // a tie, name no sketch where none is known to have changed.
    CHECK(seen.contains(QStringLiteral("a face found again after an earlier change joined its pieces") +
                        foundAgainWhy("a face")));
    CHECK(seen.contains(QStringLiteral("%1 faces found again after an earlier change joined their pieces") +
                        foundAgainWhy("faces")));
    CHECK(seen.contains(QStringLiteral("an edge found again after an earlier change renumbered the pieces of its "
                                       "face") +
                        foundAgainWhy("an edge")));
    CHECK(seen.contains(QStringLiteral("%1 edges found again after an earlier change renumbered the pieces of their "
                                       "faces") +
                        foundAgainWhy("edges")));
    for (const char* change : {"a sketch change", "an earlier change"}) {
      CHECK(seen.contains(QStringLiteral("a reference is ambiguous after %1: it could be any of %2 candidates")
                              .arg(QLatin1String(change), QStringLiteral("%1"))));
    }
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
  // The generated list, matched with below too: a catalogue of the whole list
  // takes long to make and never changes.
  const ModelMessageCatalogue all(mitcad::kModelMessageTemplates, mitcad::kModelMessageTemplateCount);
  {
    // A cleaned message is matched to its cleaned template, not to a
    // shorter one whose values would take its words.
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
    // mitcad#6762: a study refused as too large, with what to change, is one
    // message, also after the study's name.
    const char* const tooLarge = "the model is too large: %1 degrees of freedom need %2 MiB, %3 MiB allowed; a larger "
                                 "Element Size in Mesh Settings needs less";
    const QString refused = QStringLiteral("the model is too large: 2546821 degrees of freedom need 7261 MiB, 4096 MiB "
                                           "allowed; a larger Element Size in Mesh Settings needs less");
    found = all.match(refused);
    CHECK(found.found() && std::strcmp(all.source(found.index), tooLarge) == 0);
    CHECK(found.values == (QStringList{QStringLiteral("2546821"), QStringLiteral("7261"), QStringLiteral("4096")}));
    CHECK(all.translate(QStringLiteral("Nonlinear1: ") + refused, [tooLarge](const char* source) {
      return std::strcmp(source, tooLarge) == 0 ? QStringLiteral("%2/%3 (%1)") : QString();
    }) == QStringLiteral("Nonlinear1: 7261/4096 (2546821)"));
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
  // The list the application matches with, the plural forms in it.
  const std::vector<const char*> countedSources = mitcad::modelMessageTemplates();
  const ModelMessageCatalogue counted(countedSources.data(), static_cast<int>(countedSources.size()));
  // Its plural templates (mitcad#3077, below).
  std::vector<const char*> plurals;
  for (const char* source : countedSources) {
    if (std::strstr(source, "%n") != nullptr) {
      plurals.push_back(source);
    }
  }
  CHECK(plurals.size() >= 50);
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
                   {"mitcad_vi.qm", false, false},
                   {"mitcad_xx.qm", true, false}};
  for (const auto& language : languages) {
    QTranslator translator;
    const QString file = folder.filePath(QString::fromLatin1(language.file));
    CHECK(QFileInfo::exists(file) && translator.load(file));
    int missing = 0;
    // The generated list and its plural forms (mitcad#3005).
    for (const char* source : countedSources) {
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
      // pseudo-language still has to be complete: it is made from the
      // generated lists, not from a language's file, so a template that it
      // lacks is a fault of mitcad-translations pseudo-messages.
      const bool allowed =
          !language.marked && qEnvironmentVariable("MITCAD_UNTRANSLATED_ALLOWED") == QLatin1String("1");
      std::fprintf(stderr, "model_messages.cpp: %s: %d of %d model message templates untranslated%s\n", language.file,
                   missing, static_cast<int>(countedSources.size()), allowed ? " (allowed on an integration line)" : "");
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
      wholeMessagesHaveNoEnglishWord(counted, translator);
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
    // mitcad#7742: the reported thread's warning in every language, whole
    // and with its size and diameters; two faces' warnings line by line, as
    // the panel shows them.
    const QString unfit = QStringLiteral(
        "M6x1 (Ø6 mm) on a face (Ø8 mm): the face's diameter is 2 mm larger than the thread's major diameter; the "
        "shaft has to be changed by hand (the face's curve is in none of the feature's sketches)");
    const QString tooThin = QStringLiteral(
        "M6x1 (Ø6 mm) on a face (Ø4 mm): the face's diameter is 2 mm smaller than the thread's major diameter");
    const QString unfitShown = translated(unfit);
    CHECK(translated(unfit + QLatin1Char('\n') + tooThin) == unfitShown + QLatin1Char('\n') + translated(tooThin));
    for (const char* kept : {"M6x1", "Ø6 mm", "Ø8 mm", "2 mm"}) {
      CHECK(unfitShown.contains(QString::fromUtf8(kept)));
    }
    if (std::strcmp(language.file, "mitcad_zh_CN.qm") == 0) {
      CHECK(unfitShown == QStringLiteral("M6x1 (Ø6 mm)，所在面 (Ø8 mm)：面的直径比螺纹大径大 2 mm；必须手动修改该轴"
                                         "（该特征的所有草图均不包含此面的曲线）"));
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
    if (language.marked) {
      continue; // the pseudo-language has no plural forms of its own
    }
    // The language's forms of every plural template (mitcad#3077).
    for (const char* source : plurals) {
      for (const int count : {1, 2, 5}) {
        if (translator.translate("ModelMessage", source, nullptr, count).isEmpty()) {
          // (A note where the bundle's texts are not translated yet, as
          // the templates above, mitcad#1335.)
          const bool allowed = qEnvironmentVariable("MITCAD_UNTRANSLATED_ALLOWED") == QLatin1String("1");
          std::fprintf(stderr, "model_messages.cpp: %s has no form for %d of \"%s\"%s\n", language.file, count, source,
                       allowed ? " (allowed before the bundle's texts are translated)" : "");
          if (!allowed) {
            ++failures;
          }
        }
      }
    }
    // mitcad#6141: and the geometry's notes whole in the language.
    geometryNotesAreWhole(counted, translator, language.file);
  }
  // mitcad#3077: every plural template (the count as %n: the mesh tools'
  // counts, the .serp import's and the SolidCraft sketch's left-out items,
  // the sketch's redundant items, an annotation's picks and those of
  // mitcad#3005) matches a message for several as its plural form, its
  // count a number; every catalogue gives its forms for it (above).
  {
    // mitcad#6141: the geometry's notes, each matched to its own template.
    geometryNotesMatch(counted);
    for (const char* source : plurals) {
      // The message for 7 of them, each other value a name.
      QString message = QString::fromUtf8(source);
      message.replace(QStringLiteral("%n"), QStringLiteral("7"));
      for (int k = 9; k >= 1; --k) {
        message.replace(QStringLiteral("%%1").arg(k), QStringLiteral("Name%1").arg(k));
      }
      const mitcad::ModelMessageMatch plural = counted.match(message);
      const bool own = plural.found() && std::strcmp(counted.source(plural.index), source) == 0 && plural.count == 7;
      if (!own) {
        std::fprintf(stderr, "model_messages.cpp: \"%s\" is not matched by its plural template \"%s\"\n",
                     message.toUtf8().constData(), source);
        ++failures;
      }
    }
    // mitcad#6130: a plural template with several values keeps each in its
    // place; and the reporter's two lines, notes of the geometry: the count
    // of the second in the Japanese text.
    {
      const QString past = QStringLiteral("the inside of the wall runs past a face, which is too small or too tightly "
                                          "curved for it to follow");
      const QString closing = QStringLiteral("a rounding over 2 faces closes up at this wall thickness, which is not "
                                             "less than its radius; the inside of the wall meets in an edge there");
      const auto thinner = counted.match(
          QStringLiteral("the wall is thinner than 2 mm beside 4 faces: down to 1.55 mm (0.45 mm less)"));
      CHECK(thinner.count == 4 &&
            thinner.values == (QStringList{QStringLiteral("2"), QStringLiteral("1.55"), QStringLiteral("0.45")}));
      QTranslator japanese;
      CHECK(japanese.load(folder.filePath(QStringLiteral("mitcad_ja.qm"))));
      const QString shown =
          counted.translate(past + QLatin1Char('\n') + closing, [&japanese](const char* source, int count) {
            return japanese.translate("ModelMessage", source, nullptr, count);
          });
      CHECK(shown.count(QLatin1Char('\n')) == 1 && shown.section(QLatin1Char('\n'), 1).contains(QLatin1Char('2')));
    }
    QTranslator hungarian;
    CHECK(hungarian.load(folder.filePath(QStringLiteral("mitcad_hu.qm"))));
    CHECK(counted.translate(QStringLiteral("Removed 2 triangles from the mesh"),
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
      return counted.translate(QString::fromUtf8(english), [&polish](const char* s, int count) {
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
