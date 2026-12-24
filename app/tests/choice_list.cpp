// SPDX-License-Identifier: MIT
// A combo whose choices are read again while its list is open (Preferences ›
// Sync): the same choices keep the open list's rows, and what must wait for
// the list to close runs once after it.
#include "UnitTests.hpp"
#include "cloud/ChoiceList.hpp"

#include <cstdio>

#include <QApplication>
#include <QComboBox>
#include <QCoreApplication>
#include <QList>
#include <QPersistentModelIndex>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "choice_list.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int choiceListTests() {
  using namespace mitcad;
  failures = 0;
  const bool animated = QApplication::isEffectEnabled(Qt::UI_AnimateCombo);
  QApplication::setEffectEnabled(Qt::UI_AnimateCombo, false);

  const QList<ListChoice> two{{QStringLiteral("None"), QString()},
                              {QStringLiteral("Example standard"), QStringLiteral("p1")}};
  QList<ListChoice> renamed = two;
  renamed[1].text = QStringLiteral("Workshop standard");
  {
    QComboBox box;
    setListChoices(&box, two);
    CHECK(box.count() == 2);
    CHECK(box.itemData(1).toString() == QStringLiteral("p1"));
    box.setCurrentIndex(1);
    box.show();
    CHECK(!listOpen(&box));
    box.showPopup();
    CHECK(listOpen(&box));

    // The same choices again: the row the user points at stays.
    const QPersistentModelIndex row(box.model()->index(1, 0));
    setListChoices(&box, two);
    CHECK(row.isValid());
    CHECK(box.currentIndex() == 1);

    int ran = 0;
    whenListCloses(&box, &box, [&ran] { ++ran; });
    QCoreApplication::processEvents();
    CHECK(ran == 0);
    box.hidePopup();
    CHECK(ran == 0); // the choice is told first
    QCoreApplication::processEvents();
    CHECK(ran == 1);
    box.showPopup();
    box.hidePopup();
    QCoreApplication::processEvents();
    CHECK(ran == 1);

    // Another name: filled again.
    setListChoices(&box, renamed);
    CHECK(box.count() == 2);
    CHECK(box.itemText(1) == QStringLiteral("Workshop standard"));
    setListChoices(&box, {});
    CHECK(box.count() == 0);
  }
  QApplication::setEffectEnabled(Qt::UI_AnimateCombo, animated);
  return failures;
}

MITCAD_UNIT_TEST(choiceListTests);
