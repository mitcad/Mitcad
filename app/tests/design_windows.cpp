// SPDX-License-Identifier: MIT
// A design's modeless windows hidden and shown with its tab (mitcad#6691,
// GitHub mitcad/Mitcad#1932, framework/DesignWindows.hpp):
// - the marked windows of the page that are open are hidden, a window not
//   marked, one closed before and another page's are left as they are;
// - they come back at their places and sizes, without asking for the
//   keyboard, the same ones and only once;
// - a hidden window's hide event can tell that it is not closed;
// - one closed while it is hidden, by its result or for good, does not come
//   back, nor does one that is gone.
// Qt Widgets on the offscreen platform.
#include "UnitTests.hpp"
#include "framework/DesignWindows.hpp"

#include <cstdio>

#include <QDialog>
#include <QHideEvent>
#include <QMainWindow>
#include <QPoint>
#include <QSize>
#include <QStackedWidget>
#include <QString>
#include <QStringList>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "design_windows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A window that counts its closings as the Materials window does.
class CountingDialog : public QDialog {
public:
  using QDialog::QDialog;
  int closings = 0;

protected:
  void hideEvent(QHideEvent* event) override {
    QDialog::hideEvent(event);
    if (!hiddenWithDesign(this)) {
      ++closings;
    }
  }
};

void present(QWidget* window) { window->show(); }

void openAt(QWidget& window, const QPoint& place, const QSize& size) {
  window.resize(size);
  window.move(place);
  window.show();
}

// Two designs' pages in one window's tabs.
struct Frame {
  QMainWindow window;
  QMainWindow* first = nullptr;
  QMainWindow* second = nullptr;

  Frame() {
    auto* pages = new QStackedWidget;
    first = new QMainWindow;
    second = new QMainWindow;
    first->setWindowFlags(Qt::Widget);
    second->setWindowFlags(Qt::Widget);
    pages->addWidget(first);
    pages->addWidget(second);
    window.setCentralWidget(pages);
    window.show();
  }
};

void hiddenAndBackTests() {
  Frame frame;
  auto* parameters = new CountingDialog(frame.first);
  auto* materials = new CountingDialog(frame.first);
  auto* closedBefore = new CountingDialog(frame.first);
  auto* unmarked = new CountingDialog(frame.first);
  auto* others = new CountingDialog(frame.second);
  markDesignWindow(parameters, QStringLiteral("parameters"));
  markDesignWindow(materials, QStringLiteral("materials"));
  markDesignWindow(closedBefore, QStringLiteral("find"));
  markDesignWindow(others, QStringLiteral("parameters"));
  openAt(*parameters, QPoint(40, 50), QSize(300, 200));
  openAt(*materials, QPoint(90, 60), QSize(320, 210));
  openAt(*unmarked, QPoint(10, 10), QSize(100, 100));
  openAt(*others, QPoint(20, 20), QSize(100, 100));

  const QStringList both{QStringLiteral("materials"), QStringLiteral("parameters")};
  const QStringList onlyMaterials{QStringLiteral("materials")};
  DesignWindows windows;
  CHECK(windows.hide(frame.first) == both);
  CHECK(!parameters->isVisible());
  CHECK(!materials->isVisible());
  CHECK(unmarked->isVisible());
  CHECK(others->isVisible());
  CHECK(hiddenWithDesign(parameters));
  CHECK(!hiddenWithDesign(closedBefore));
  CHECK(!hiddenWithDesign(others));
  // Hidden, not closed.
  CHECK(parameters->closings == 0);
  CHECK(materials->closings == 0);

  // Moved meanwhile, as a system may: back where it was.
  parameters->move(500, 400);
  CHECK(windows.show(present) == both);
  CHECK(parameters->isVisible());
  CHECK(materials->isVisible());
  CHECK(!closedBefore->isVisible());
  CHECK(parameters->pos() == QPoint(40, 50));
  CHECK(parameters->size() == QSize(300, 200));
  CHECK(materials->pos() == QPoint(90, 60));
  CHECK(!hiddenWithDesign(parameters));
  CHECK(!parameters->testAttribute(Qt::WA_ShowWithoutActivating));
  // Nothing left to show again.
  CHECK(windows.show(present).isEmpty());

  // Closed by the user, it is closed, and stays so with the next change.
  parameters->reject();
  CHECK(parameters->closings == 1);
  CHECK(windows.hide(frame.first) == onlyMaterials);
  CHECK(windows.show(present) == onlyMaterials);
  CHECK(!parameters->isVisible());
}

void closedMeanwhileTests() {
  Frame frame;
  auto* ended = new CountingDialog(frame.first);
  auto* forGood = new CountingDialog(frame.first);
  auto* gone = new CountingDialog(frame.first);
  auto* kept = new CountingDialog(frame.first);
  int order = 0;
  for (CountingDialog* dialog : {ended, forGood, gone, kept}) {
    markDesignWindow(dialog, QStringLiteral("window %1").arg(++order));
    dialog->show();
  }
  const QStringList last{QStringLiteral("window 4")};
  DesignWindows windows;
  CHECK(windows.hide(frame.first).size() == 4);
  ended->reject();
  CHECK(!hiddenWithDesign(ended));
  closeDesignWindow(forGood);
  CHECK(!hiddenWithDesign(forGood));
  delete gone;
  CHECK(windows.show(present) == last);
  CHECK(!ended->isVisible());
  CHECK(!forGood->isVisible());
  CHECK(kept->isVisible());

  // One that is shown is closed as any window; none is no error.
  closeDesignWindow(kept);
  CHECK(!kept->isVisible());
  CHECK(kept->closings == 1);
  closeDesignWindow(nullptr);
  CHECK(!hiddenWithDesign(nullptr));
}

} // namespace

int designWindowsTests() {
  failures = 0;
  hiddenAndBackTests();
  closedMeanwhileTests();
  return failures;
}
MITCAD_UNIT_TEST(designWindowsTests);
