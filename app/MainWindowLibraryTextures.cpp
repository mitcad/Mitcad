// SPDX-License-Identifier: MIT
// The library looks' texture sets on the internet (mitcad#4092, GitHub
// mitcad/Mitcad#1197, docs/user-guide.md "The library's textures"): the
// main window's side of materials/LibraryTextures.hpp. displayBodies tells
// it the looks the design's bodies and faces show at each full refresh; a
// look newly set gets its set from the texture cache or fetched, after the
// question the first time on the machine, and embedded in the open design
// with embed_library_texture once the model is idle.
#include "MainWindow.hpp"

#include <exception>

#include <QJsonObject>
#include <QMessageBox>
#include <QTimer>
#include <QtLogging>

#include "framework/Dialogs.hpp"
#include "framework/Json.hpp"
#include "materials/LibraryTextures.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {

void MainWindow::setUpLibraryTextures() {
  LibraryTextures::Host host;
  host.ask = [this](const QString& lookName, const QString& sourceName, qint64 bytes) {
    const auto answer = sheetQuestion(
        this, tr("Texture from the Internet"),
        tr("%1 has a high-resolution texture at %2 on the internet (%3 to download). MitCad keeps it on this "
           "computer and in the design. Fetch it? This allows texture sources on the internet; Preferences, "
           "Textures changes this later.")
            .arg(lookName, sourceName, textureBytesText(bytes)),
        QMessageBox::Yes | QMessageBox::No, QMessageBox::Yes);
    return answer == QMessageBox::Yes;
  };
  host.embed = [this](const QString& look, const QJsonObject& texture) { return embedLibraryTexture(look, texture); };
  host.design = [this] { return m_mcpDocumentId; };
  host.status = [this](const QString& text) { showHint(text); };
  host.makeSource = [](const QString& id) { return makeLibraryTextureSource(id); };
  host.ready = [this] { return m_mode == Mode::Idle && !modelBusy(); };
  m_libraryTextures = new LibraryTextures(std::move(host), this);
  // The Print Appearance card waits for a height image (mitcad#6169).
  connect(m_libraryTextures, &LibraryTextures::changed, this, [this] { printAppearanceTexturesChanged(); });
}

void MainWindow::noteLibraryLooks(const QJsonArray& appearances, const QSet<QString>& used) const {
  if (m_libraryTextures != nullptr) {
    m_libraryTextures->designShown(appearances, used);
  }
}

QString MainWindow::embedLibraryTexture(const QString& look, const QJsonObject& texture) {
  const QJsonObject request{{QStringLiteral("cmd"), QStringLiteral("embed_library_texture")},
                            {QStringLiteral("appearance"), look},
                            {QStringLiteral("texture"), texture}};
  const QString design = m_mcpDocumentId;
  // Print Appearance has no preview in the model and waits for the set.
  if (modelBusy() || (m_mode != Mode::Idle && !printAppearanceOpen())) {
    // A job computes the model, or a command panel or a sketch is open
    // (its preview is its own): embedded once that is over, in the same
    // design.
    qDebug().noquote() << QStringLiteral("Library texture: %1 waits for the model").arg(look);
    QTimer::singleShot(500, this, [this, look, texture, design] {
      if (m_mcpDocumentId == design) {
        const QString error = embedLibraryTexture(look, texture);
        if (!error.isEmpty()) {
          qWarning().noquote() << QStringLiteral("Library texture: %1 not embedded: %2")
                                      .arg(look, logname::text(error));
        }
      }
    });
    return QString();
  }
  try {
    const QJsonObject answer = command(request);
    qDebug().noquote() << QStringLiteral("Library texture: %1 in the design (%2)")
                              .arg(look, answer.value(QStringLiteral("changed")).toBool() ? QStringLiteral("changed")
                                                                                          : QStringLiteral("as it was"));
  } catch (const std::exception& error) {
    return errorText(error);
  }
  // The views draw the set (the shaded view the base color image, the
  // rendered view every map), and the design is modified.
  refreshScene();
  updateWindowTitle();
  return QString();
}

} // namespace mitcad
