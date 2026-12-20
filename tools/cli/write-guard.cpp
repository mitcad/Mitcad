// SPDX-License-Identifier: MIT
// mitcad-cli's check right before it replaces a design file (mitcad#5703,
// write-guard.hpp).
#include "write-guard.hpp"

#include <atomic>
#include <exception>
#include <iostream>
#include <string>

#include <QByteArray>
#include <QDir>
#include <QFileInfo>
#include <QUuid>

#include "files/DesignOwner.hpp"

namespace mitcad::cli {
namespace {

std::atomic<bool> forced{false};
std::atomic<bool> forceOffered{false};
std::atomic<bool> refused{false};

QString shown(const QString& path) { return QDir::toNativeSeparators(path); }

// A file beside `design` that is not there yet, to save to instead.
QString freePath(const QString& design) {
  const QFileInfo info(design);
  const QDir dir = info.absoluteDir();
  const QString stem = info.completeBaseName();
  const QString suffix = info.suffix().isEmpty() ? QStringLiteral("mitcad") : info.suffix();
  for (int n = 1; n < 1000; ++n) {
    const QString name = stem + QStringLiteral("-copy") + (n == 1 ? QString() : QStringLiteral("-") + QString::number(n)) +
                         QStringLiteral(".") + suffix;
    const QString candidate = dir.filePath(name);
    if (!QFileInfo::exists(candidate) && !QFileInfo(candidate).isSymLink()) {
      return candidate;
    }
  }
  return dir.filePath(stem + QStringLiteral("-copy.") + suffix);
}

// The owner file of `design` as this process sees it: never written.
OwnerAnswer ownerOf(const QString& design, const DesignOwner& mine) {
  OwnerAnswer answer = lookAtOwner(design, mine);
  if (answer.kind != OwnerAnswer::Kind::Free) {
    return answer;
  }
  // A Windows shortcut or a macOS alias leads elsewhere without the
  // system following it (a symbolic link ownerFilePath follows itself).
  const QFileInfo info(design);
  if (info.isSymLink()) {
    const QString target = info.symLinkTarget();
    if (!target.isEmpty() && target != design) {
      return lookAtOwner(target, mine);
    }
  }
  return answer;
}

class CliWriteGuard final : public DesignWriteGuard {
public:
  rust::String check(rust::Str path, rust::Str projectRefusal) const override {
    // A project's edit lock someone else holds: refused, --force or not.
    if (projectRefusal.size() > 0) {
      refused.store(true);
      return rust::String(projectRefusal.data(), projectRefusal.size());
    }
    try {
      const QString design = QString::fromUtf8(path.data(), static_cast<qsizetype>(path.size()));
      const QString refusal = designWriteRefusal(design, forced.load(), forceOffered.load());
      if (refusal.isEmpty()) {
        return rust::String();
      }
      refused.store(true);
      return rust::String(refusal.toStdString());
    } catch (const std::exception& error) {
      refused.store(true);
      return rust::String(std::string("whether the design is open in MitCad could not be checked: ") + error.what());
    }
  }
};

} // namespace

std::unique_ptr<DesignWriteGuard> makeDesignWriteGuard() { return std::make_unique<CliWriteGuard>(); }

void offerForcedDesignWrites(bool force) {
  forceOffered.store(true);
  forced.store(force);
}

bool designWriteRefused() { return refused.load(); }

QString designWriteRefusal(const QString& design, bool force, bool offered) {
  // A session of its own: this process holds no design, so every owner
  // file is someone else's.
  const DesignOwner mine = ownerHere(QStringLiteral("mitcad-cli-") + QUuid::createUuid().toString(QUuid::WithoutBraces),
                                     QString());
  const OwnerAnswer answer = ownerOf(design, mine);
  const QString path = shown(design);
  const QString instead = shown(freePath(design));
  switch (answer.kind) {
  case OwnerAnswer::Kind::Other: {
    const QString where = sameComputer(answer.owner, mine) ? QStringLiteral("on this computer")
                                                           : QStringLiteral("on another computer");
    if (force) {
      std::cerr << "warning: " << path.toStdString() << " is open in MitCad " << where.toStdString()
                << ": written over it as --force asks. That MitCad asks before it saves over this change.\n";
      return QString();
    }
    QString message = QStringLiteral("%1 was not written: it is open in MitCad %2. Save to another file, such as "
                                     "%3, or close the design in MitCad first.")
                          .arg(path, where, instead);
    if (offered) {
      message += QStringLiteral(" --force writes over it all the same; that MitCad then asks before it saves over "
                                "the change.");
    }
    return message;
  }
  case OwnerAnswer::Kind::Failed: {
    QString message = QStringLiteral("%1 was not written: whether it is open in MitCad cannot be told, as its lock "
                                     "file cannot be read (%2). Save to another file, such as %3, or remove the "
                                     "lock file if no MitCad has the design open.")
                          .arg(path, answer.error, instead);
    if (offered && force) {
      message += QStringLiteral(" --force does not write over a design whose lock file cannot be read.");
    }
    return message;
  }
  case OwnerAnswer::Kind::Ours:
  case OwnerAnswer::Kind::Free:
    break;
  }
  return QString();
}

} // namespace mitcad::cli
