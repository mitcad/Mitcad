// SPDX-License-Identifier: MIT
// The newest finished render of a design window (mitcad#4089, GitHub
// mitcad/Mitcad#1420, render/LastRender.hpp): Render Image and the Render
// workspace's Output stage share it, so Save… in either writes the newest
// render. One per owner (the window's view), each render numbered after
// the last; a render's folder stays while it is the newest, also when its
// panel lets go of it; each watcher is told while it lives; the log names
// the render by its size and when it finished.
#include "UnitTests.hpp"
#include "render/LastRender.hpp"

#include <cstdio>
#include <memory>

#include <QDir>
#include <QFile>
#include <QObject>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "last_render.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

render::FinishedImage finished(const std::shared_ptr<QTemporaryDir>& folder, int width, int height) {
  render::FinishedImage image;
  image.folder = folder;
  image.path = folder->filePath(QStringLiteral("render.png"));
  image.format = QStringLiteral("png");
  image.size = QSize(width, height);
  image.samples = 8;
  image.finished = QDateTime(QDate(2026, 12, 10), QTime(14, 3, 12));
  QFile file(image.path);
  if (file.open(QIODevice::WriteOnly)) {
    file.write("image");
  }
  return image;
}

} // namespace

int lastRenderTests() {
  failures = 0;
  QObject window;
  QObject otherWindow;

  // One per owner: both panels of a window find the same one; another
  // window (another design) has its own.
  render::LastRender& last = render::LastRender::of(window);
  CHECK(&render::LastRender::of(window) == &last);
  CHECK(&render::LastRender::of(otherWindow) != &last);
  CHECK(last.parent() == &window);
  CHECK(last.image().number == 0);
  CHECK(render::describeRender(last.image()) == QStringLiteral("no render"));

  // Two panels watch it; the one gone is no longer told.
  int dialogTold = 0;
  int workspaceTold = 0;
  QObject dialogPanel;
  auto workspacePanel = std::make_unique<QObject>();
  last.watch(&dialogPanel, [&dialogTold] { ++dialogTold; });
  last.watch(workspacePanel.get(), [&workspaceTold] { ++workspaceTold; });

  // The dialog's render, then the workspace's: the newest is the second,
  // numbered after the first.
  auto dialogFolder = std::make_shared<QTemporaryDir>();
  CHECK(dialogFolder->isValid());
  last.set(finished(dialogFolder, 320, 240));
  CHECK(last.image().number == 1);
  CHECK(dialogTold == 1 && workspaceTold == 1);
  auto workspaceFolder = std::make_shared<QTemporaryDir>();
  last.set(finished(workspaceFolder, 640, 480));
  CHECK(last.image().number == 2);
  CHECK(last.image().size == QSize(640, 480));
  CHECK(last.image().path == workspaceFolder->filePath(QStringLiteral("render.png")));
  CHECK(dialogTold == 2 && workspaceTold == 2);
  CHECK(render::describeRender(last.image()) ==
        QStringLiteral("render 2 of 640 x 480 pixels, finished 2026-12-10 14:03:12"));

  // The workspace's panel starts its next render (a folder of its own):
  // the newest render's folder and file stay.
  const QString kept = last.image().path;
  workspaceFolder = std::make_shared<QTemporaryDir>();
  CHECK(QFile::exists(kept));
  // A render that is no longer the newest is not kept: once its panel
  // lets go of its folder, the folder is gone.
  const QString older = dialogFolder->path();
  dialogFolder.reset();
  CHECK(!QDir(older).exists());
  // A newer render lets go of the newest one's folder.
  last.set(finished(workspaceFolder, 320, 240));
  CHECK(!QFile::exists(kept));
  CHECK(last.image().number == 3);

  // A panel gone is not told; the other still is.
  workspacePanel.reset();
  last.set(finished(workspaceFolder, 320, 240));
  CHECK(dialogTold == 4 && workspaceTold == 3);
  CHECK(last.image().number == 4);

  // A finished time is set when none is given.
  render::FinishedImage untimed = finished(workspaceFolder, 16, 16);
  untimed.finished = QDateTime();
  last.set(untimed);
  CHECK(last.image().finished.isValid());

  // The other window's renders are its own.
  CHECK(render::LastRender::of(otherWindow).image().number == 0);
  return failures;
}
MITCAD_UNIT_TEST(lastRenderTests);
