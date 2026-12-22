// SPDX-License-Identifier: MIT
// A selection input's picks listed by name on demand (mitcad#2064, GitHub
// mitcad/Mitcad#473): the picks' words with each owner asked once, the
// chip's tooltip (the first ten, then "and N more", above the hint), each
// panel's own open state of its lists, closed at first and not stored
// (mitcad#4783), and the row of a list under the pointer; an operation's
// target bodies' own open state and their scope in words (mitcad#3545);
// the pointer over a
// selection field's button and the whole chain a chain's field draws
// (mitcad#4636). On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/InputPicks.hpp"

#include <QCoreApplication>
#include <QEvent>
#include <QListWidget>
#include <QMouseEvent>
#include <QPointingDevice>
#include <QPushButton>
#include <QSettings>
#include <QTemporaryDir>

#include <cstdio>
#include <vector>

namespace {

// A move of the pointer to `local` in the list's viewport, as the pointer's
// moves reach it.
void moveOver(QListWidget& list, const QPoint& local) {
  QWidget* viewport = list.viewport();
  const QPoint global = viewport->mapToGlobal(local);
  QMouseEvent event(QEvent::MouseMove, QPointF(local), QPointF(viewport->window()->mapFromGlobal(global)),
                    QPointF(global), Qt::NoButton, Qt::NoButton, Qt::NoModifier,
                    QPointingDevice::primaryPointingDevice());
  QCoreApplication::sendEvent(viewport, &event);
}

// A move of the pointer to `local` in a widget (a field's button,
// mitcad#4636).
void moveOnto(QWidget& widget, const QPoint& local) {
  const QPoint global = widget.mapToGlobal(local);
  QMouseEvent event(QEvent::MouseMove, QPointF(local), QPointF(widget.window()->mapFromGlobal(global)),
                    QPointF(global), Qt::NoButton, Qt::NoButton, Qt::NoModifier,
                    QPointingDevice::primaryPointingDevice());
  QCoreApplication::sendEvent(&widget, &event);
}

} // namespace

int inputPicksTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "input picks: %s\n", message);
      ++failures;
    }
  };

  // The words: picks of one kind on one owner asked once, construction
  // geometry one by one.
  {
    const Selection items = {
        {SelectKind::Edge, QStringLiteral("F1.b0"), QStringLiteral("E{F1:top|F1:side0}"), QString()},
        {SelectKind::Edge, QStringLiteral("F1.b0"), QStringLiteral("E{F1:top|F1:side2}"), QString()},
        {SelectKind::Face, QStringLiteral("F1.b0"), QStringLiteral("F1:top"), QString()},
        {SelectKind::Body, QStringLiteral("F2.b0"), QString(), QString()},
        {SelectKind::Edge, QStringLiteral("F2.b0"), QStringLiteral("E{F2:top|F2:side0}"), QString()},
        {SelectKind::Plane, QStringLiteral("mount"), QStringLiteral("end_a"), QString()},
        {SelectKind::Plane, QStringLiteral("mount"), QStringLiteral("end_b"), QString()},
    };
    int asked = 0;
    const QStringList words = pickWords(items, [&asked](const SelectionItem& item) {
      ++asked;
      const QString owner = item.owner == QStringLiteral("F1.b0") ? QStringLiteral("Body1") : QStringLiteral("Body2");
      switch (item.kind) {
      case SelectKind::Edge:
        return QStringLiteral("Edge of %1").arg(owner);
      case SelectKind::Face:
        return QStringLiteral("Face of %1").arg(owner);
      case SelectKind::Plane:
        return QStringLiteral("Frame %1").arg(item.name);
      default:
        return owner;
      }
    });
    check(words == QStringList({QStringLiteral("Edge of Body1"), QStringLiteral("Edge of Body1"),
                                QStringLiteral("Face of Body1"), QStringLiteral("Body2"),
                                QStringLiteral("Edge of Body2"), QStringLiteral("Frame end_a"),
                                QStringLiteral("Frame end_b")}),
          "one word for each pick, in order");
    check(asked == 6, "each owner asked once for its kind, each plane alone");
    check(pickWords({}, [](const SelectionItem&) { return QString(); }).isEmpty(), "no picks, no words");
  }

  // The tooltip.
  {
    const QString hint = QStringLiteral("Click to pick Objects");
    check(inputPicksTooltip({}, hint) == hint, "without picks the hint alone");
    check(inputPicksTooltip({QStringLiteral("Body1"), QStringLiteral("Body2")}, hint) ==
              QStringLiteral("Body1\nBody2\nClick to pick Objects"),
          "the picks one a line above the hint");
    QStringList many;
    for (int i = 1; i <= 12; ++i) {
      many << QStringLiteral("Edge %1").arg(i);
    }
    const QStringList lines = inputPicksTooltip(many, hint).split(QLatin1Char('\n'));
    check(lines.size() == kInputPicksTipItems + 2, "ten picks, the rest counted, the hint");
    check(lines.value(kInputPicksTipItems - 1) == QStringLiteral("Edge 10"), "the tenth pick last");
    check(lines.value(kInputPicksTipItems) == QStringLiteral("and 2 more"), "then how many more");
    check(lines.last() == hint, "the hint at the end");
    many = many.mid(0, kInputPicksTipItems);
    check(!inputPicksTooltip(many, hint).contains(QStringLiteral("more")), "ten picks: none more");
  }

  // Each panel's own open state (mitcad#4783), in the settings of the
  // test's own: a new panel starts closed whatever an earlier one did,
  // opening one panel's lists leaves another's as they were, the target
  // lists (mitcad#3545) have a state apart from the other lists, and
  // nothing is stored in the settings.
  {
    QTemporaryDir directory;
    check(directory.isValid(), "a settings folder");
    const QString organization = QCoreApplication::organizationName();
    const QString application = QCoreApplication::applicationName();
    const QSettings::Format format = QSettings::defaultFormat();
    QCoreApplication::setOrganizationName(QStringLiteral("MitcadInputPicksTest"));
    QCoreApplication::setApplicationName(QStringLiteral("MitcadInputPicksTest"));
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
    {
      QSettings settings;
      settings.clear();
      settings.sync();
    }
    PanelPicksState first;
    check(!first.shown(false) && !first.shown(true), "a panel starts with both kinds of list closed");
    check(first.toggle(false) && first.shown(false), "its ▸ opens its lists");
    check(!first.shown(true), "the target lists stay closed");
    check(first.toggle(true) && first.shown(true) && first.shown(false), "the target lists opened apart");

    // A panel made after the first one's lists were opened (the next
    // command, the feature edited again): closed.
    PanelPicksState second;
    check(!second.shown(false) && !second.shown(true), "a new panel starts closed after another one opened");
    check(second.toggle(false) && second.shown(false), "the new panel's lists opened");
    check(!second.toggle(false) && !second.shown(false), "and closed again");
    check(first.shown(false) && first.shown(true), "the other panel's lists as they were");
    check(!first.toggle(false) && !first.shown(false) && first.shown(true), "the first panel's lists closed");
    check(!second.shown(true), "the new panel's target lists still closed");

    // Nothing remembered: no key in the settings, and a panel made after
    // all this (as after a restart) is closed.
    {
      QSettings settings;
      settings.sync();
      check(settings.allKeys().isEmpty(), "nothing stored in the settings");
      check(!settings.contains(QStringLiteral("commandPanel/picksShown")) &&
                !settings.contains(QStringLiteral("commandPanel/targetPicksShown")),
            "no picks key written");
    }
    PanelPicksState third;
    check(!third.shown(false) && !third.shown(true), "a later panel starts closed");
    QCoreApplication::setOrganizationName(organization);
    QCoreApplication::setApplicationName(application);
    QSettings::setDefaultFormat(format);
  }

  // An operation's target bodies in words (mitcad#3545): the automatic
  // scope while none is picked, then the count and the picks by name.
  {
    check(targetScopeText(0) == QStringLiteral("All eligible bodies"), "no pick: all eligible bodies");
    check(targetScopeText(1) == QStringLiteral("1 selected"), "one pick: 1 selected");
    check(targetScopeText(3) == QStringLiteral("3 selected"), "three picks: 3 selected");
    check(targetPickRows({}) == QStringList{QStringLiteral("All eligible bodies")}, "no pick: the scope's row alone");
    check(targetPickRows({QStringLiteral("Body1"), QStringLiteral("Body2")}) ==
              QStringList({QStringLiteral("1. Body1"), QStringLiteral("2. Body2")}),
          "the picks by name, numbered, without the scope's row");
  }

  // The rows' words (mitcad#3823, GitHub mitcad/Mitcad#1323): a body's
  // name as the Browser spells it, never with a capital put on it; the
  // kind with its capital only for a pick the session has not named yet.
  {
    const Selection bodies = {
        {SelectKind::Body, QStringLiteral("F1.b0"), QString(), QString(), QStringLiteral("O1")},
        {SelectKind::Body, QStringLiteral("F2.b0"), QString(), QString(), QStringLiteral("O1")},
        {SelectKind::Edge, QStringLiteral("F2.b0"), QStringLiteral("E{F2:top|F2:side0}"), QString()},
    };
    check(pickRowWords(bodies, {QStringLiteral("master"), QStringLiteral("lid"), QStringLiteral("Edge of lid")}) ==
              QStringList({QStringLiteral("master"), QStringLiteral("lid"), QStringLiteral("Edge of lid")}),
          "names keep their case");
    check(targetPickRows(pickRowWords(bodies.mid(0, 1), {QStringLiteral("master")})) ==
              QStringList{QStringLiteral("1. master")},
          "the reported target row: 1. master");
    check(pickRowWords(bodies, {QStringLiteral("master")}) ==
              QStringList({QStringLiteral("master"), QStringLiteral("Body"), QStringLiteral("Edge")}),
          "a pick not named yet: its kind with a capital");
    check(pickRowWords(bodies, {QStringLiteral("master"), QString(), QStringLiteral("Edge of lid")}) ==
              QStringList({QStringLiteral("master"), QStringLiteral("Body"), QStringLiteral("Edge of lid")}),
          "an empty word: the kind");
    check(pickRowWords({}, {QStringLiteral("stale")}).isEmpty(), "words without picks: no rows");
  }

  // The row under the pointer.
  {
    QListWidget list;
    list.addItems({QStringLiteral("1. Body1"), QStringLiteral("2. Body2"), QStringLiteral("3. Body3")});
    list.resize(200, 200);
    list.show();
    QCoreApplication::processEvents();
    std::vector<int> hovered;
    auto* watch = new PickHoverWatch(&list, [&hovered](int row) { hovered.push_back(row); });
    check(watch->row() == -1, "no row at first");
    const QPoint second = list.visualItemRect(list.item(1)).center();
    moveOver(list, second);
    check(hovered == std::vector<int>{1} && watch->row() == 1, "the pointer over the second row");
    moveOver(list, second + QPoint(1, 0));
    check(hovered.size() == 1, "a move within the row tells nothing");
    moveOver(list, list.visualItemRect(list.item(0)).center());
    check(hovered == std::vector<int>({1, 0}), "then over the first");
    moveOver(list, QPoint(list.visualItemRect(list.item(2)).center().x(), list.viewport()->height() - 2));
    check(hovered == std::vector<int>({1, 0, -1}), "below the rows: none");
    moveOver(list, second);
    QEvent leave(QEvent::Leave);
    QCoreApplication::sendEvent(list.viewport(), &leave);
    check(hovered == std::vector<int>({1, 0, -1, 1, -1}), "leaving the list: none");
    moveOver(list, second);
    watch->reset();
    check(hovered == std::vector<int>({1, 0, -1, 1, -1, 1, -1}) && watch->row() == -1, "reset: none");
    watch->reset();
    check(hovered.size() == 7, "reset again: nothing told");
    moveOver(list, second);
    list.hide();
    check(hovered.back() == -1 && watch->row() == -1, "the list hidden: none");
  }

  // The pointer over a selection field's button (mitcad#4636): coming in
  // by an enter or a move, leaving, hiding; each change told once.
  {
    QWidget panel;
    panel.resize(200, 60);
    auto* button = new QPushButton(QStringLiteral("1 selected"), &panel);
    button->setGeometry(10, 10, 120, 30);
    panel.show();
    QCoreApplication::processEvents();
    std::vector<bool> hovered;
    auto* watch = new FieldHoverWatch(button, [&hovered](bool on) { hovered.push_back(on); });
    check(button->hasMouseTracking(), "the button tracks the pointer's moves");
    check(!watch->hovered() && hovered.empty(), "not hovered at first");
    const QPoint middle = button->rect().center();
    QEnterEvent enter(QPointF(middle), QPointF(button->mapTo(&panel, middle)), QPointF(button->mapToGlobal(middle)));
    QCoreApplication::sendEvent(button, &enter);
    check(hovered == std::vector<bool>{true} && watch->hovered(), "the pointer came over the button");
    moveOnto(*button, middle + QPoint(2, 0));
    check(hovered.size() == 1, "a move over it tells nothing more");
    QEvent leave(QEvent::Leave);
    QCoreApplication::sendEvent(button, &leave);
    check(hovered == std::vector<bool>({true, false}) && !watch->hovered(), "leaving the button");
    moveOnto(*button, middle);
    check(hovered == std::vector<bool>({true, false, true}), "a posted move over it: hovered");
    moveOnto(*button, QPoint(button->width() + 5, middle.y()));
    check(hovered == std::vector<bool>({true, false, true, false}), "a move off it: not hovered");
    moveOnto(*button, middle);
    watch->reset();
    check(hovered.size() == 6 && !hovered.back() && !watch->hovered(), "reset: not hovered");
    watch->reset();
    check(hovered.size() == 6, "reset again: nothing told");
    moveOnto(*button, middle);
    panel.hide();
    check(hovered.back() == false && !watch->hovered(), "the panel hidden: not hovered");
  }

  // A chain's field (Boundary Surface's Own Continuity, mitcad#4636): its
  // pick, then the other picks of its body, each once.
  {
    const SelectionItem pick{SelectKind::Face, QStringLiteral("F2.b0"), QStringLiteral("F2:side(c3)"), QString()};
    const SelectionItem lowTop{SelectKind::Edge, QStringLiteral("F2.b0"), QStringLiteral("E{F2:side(c3)|top}"),
                               QString()};
    const SelectionItem lowSide{SelectKind::Edge, QStringLiteral("F2.b0"), QStringLiteral("E{F2:side(c3)|side}"),
                                QString()};
    const SelectionItem highBottom{SelectKind::Edge, QStringLiteral("F5.b0"),
                                   QStringLiteral("E{F5:side(c3)|bottom}"), QString()};
    const SelectionItem lowElsewhere{SelectKind::Edge, QStringLiteral("F2.b0"), QStringLiteral("E{F2:side(c3)|top}"),
                                     QString(), QStringLiteral("O1")};
    const Selection chains{highBottom, lowTop, lowElsewhere, lowSide};
    check(chainPicks({pick}, chains) == Selection({pick, lowTop, lowSide}),
          "a face of the low wall: it, then the low wall's edges, not those of another body or occurrence");
    check(chainPicks({lowTop}, chains) == Selection({lowTop, lowSide}), "its own pick drawn once");
    check(chainPicks({}, chains).isEmpty(), "no pick: nothing");
    const SelectionItem unowned{SelectKind::Edge, QString(), QStringLiteral("E1"), QString()};
    check(chainPicks({unowned}, chains) == Selection({unowned}), "a pick without a body: itself only");
  }
  {
    // mitcad#5895 (GitHub mitcad/Mitcad#1842): the pick a notice is about,
    // among 19 profiles of one sketch. A found-again warning names the
    // stored reference in its `picks`; its places also name the region
    // found in its place, which another pick is: only the stored one is
    // marked.
    Selection profiles;
    for (int i = 0; i < 19; ++i) {
      profiles << SelectionItem{SelectKind::Profile, QStringLiteral("F1"), QStringLiteral("r{c%1}").arg(i + 1),
                                QString()};
    }
    const auto region = [](const QString& name) {
      return QJsonObject{{QStringLiteral("kind"), QStringLiteral("region")},
                         {QStringLiteral("sketch"), QStringLiteral("F1")},
                         {QStringLiteral("name"), name}};
    };
    const QString again = QStringLiteral(
        "a region found again after a change in skm. MitCad built from the profile it found in its place; Auto Fix "
        "in the feature's context menu writes that profile into the feature and clears this warning");
    const QJsonArray found{QJsonObject{
        {QStringLiteral("level"), QStringLiteral("warning")},
        {QStringLiteral("message"), again},
        {QStringLiteral("places"), QJsonArray{region(QStringLiteral("r{c7}")), region(QStringLiteral("r{c12}"))}},
        {QStringLiteral("picks"), QJsonArray{region(QStringLiteral("r{c7}"))}}}};
    const QList<PickNotice> marked = noticedPicks(found, profiles);
    check(marked.size() == 1, "one of 19 profiles marked");
    check(!marked.isEmpty() && marked.first().index == 6 && !marked.first().error && marked.first().message == again,
          "the stored profile, the 7th, with the warning and its message");
    // A warning without picks marks the picks its places name: a face of
    // a body by name, an edge of no body by its name alone.
    const Selection faces{
        SelectionItem{SelectKind::Face, QStringLiteral("F2.b0"), QStringLiteral("F2:side(c1)"), QString()},
        SelectionItem{SelectKind::Face, QStringLiteral("F2.b0"), QStringLiteral("F2:side(c2)"), QString()},
        SelectionItem{SelectKind::Edge, QStringLiteral("F2.b0"), QStringLiteral("E{a|b}"), QString()}};
    const QJsonObject face{{QStringLiteral("kind"), QStringLiteral("face")},
                           {QStringLiteral("body"), QStringLiteral("F2.b0")},
                           {QStringLiteral("name"), QStringLiteral("F2:side(c2)")}};
    const QJsonObject otherBody{{QStringLiteral("kind"), QStringLiteral("face")},
                                {QStringLiteral("body"), QStringLiteral("F3.b0")},
                                {QStringLiteral("name"), QStringLiteral("F2:side(c1)")}};
    const QJsonObject edge{{QStringLiteral("kind"), QStringLiteral("edge")}, {QStringLiteral("name"), QStringLiteral("E{a|b}")}};
    const QJsonArray placed{
        QJsonObject{{QStringLiteral("level"), QStringLiteral("warning")},
                    {QStringLiteral("message"), QStringLiteral("lost 1 of 3 edges")},
                    {QStringLiteral("places"), QJsonArray{face, otherBody}}},
        QJsonObject{{QStringLiteral("level"), QStringLiteral("info")},
                    {QStringLiteral("message"), QStringLiteral("built 0.1 % smaller")},
                    {QStringLiteral("places"), QJsonArray{edge}}},
        QJsonObject{{QStringLiteral("level"), QStringLiteral("error")},
                    {QStringLiteral("message"), QStringLiteral("the fillet does not fit")},
                    {QStringLiteral("places"), QJsonArray{edge, face}}}};
    const QList<PickNotice> placedMarks = noticedPicks(placed, faces);
    check(placedMarks.size() == 2, "the face and the edge, not the face of another body; info marks none");
    check(placedMarks.size() == 2 && placedMarks[0].index == 1 && placedMarks[0].error &&
              placedMarks[0].message == QStringLiteral("the fillet does not fit"),
          "the face: the worst level's notice");
    check(placedMarks.size() == 2 && placedMarks[1].index == 2 && placedMarks[1].error, "the edge: the error");
    // Nothing to say: nothing marked; Auto Fix took the warning away.
    check(noticedPicks(QJsonArray(), profiles).isEmpty(), "no notices, no marks");
    check(placeNamesPick(region(QStringLiteral("r{c3}")), profiles[2]), "a region names its profile");
    check(!placeNamesPick(region(QStringLiteral("r{c3}")), profiles[3]), "and no other");
  }
  return failures;
}
MITCAD_UNIT_TEST(inputPicksTests);
