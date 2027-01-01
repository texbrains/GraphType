#include "studio.h"
#include "canvas/canvas.h"
#include "inspector.h"

#include <QApplication>
#include <QClipboard>
#include <QJsonDocument>
#include <QMimeData>

namespace {
constexpr auto objectMime = "application/x-graphtype-objects+json";
constexpr qsizetype maxPayloadBytes = 32 * 1024 * 1024;
}

bool Studio::canPasteSelection() const {
    const auto *mime = QApplication::clipboard()->mimeData();
    return mime && mime->hasFormat(objectMime);
}

void Studio::copySelection() {
    const auto names = panel->selectedNames();
    if (names.isEmpty() || pending())
        return;
    session.enqueue([this, names](Step step) {
        step.request({{"op", "copy"}, {"names", QJsonArray::fromStringList(names)}},
                     [this, names, step](const QJsonObject &reply) {
            if (!reply["ok"].toBool() || !reply["payload"].isObject()) {
                step.finish(false);
                return;
            }
            const auto payload = reply["payload"].toObject();
            auto bytes = QJsonDocument(payload).toJson(QJsonDocument::Compact);
            if (bytes.size() > maxPayloadBytes) {
                showNotice(tr("The selected objects are too large for clipboard transfer."), true);
                step.finish(false);
                return;
            }
            auto *mime = new QMimeData;
            mime->setData(objectMime, bytes);
            mime->setText(payload["source"].toString());
            QApplication::clipboard()->setMimeData(mime);
            showNotice(tr("Copied %1 objects with their construction dependencies.").arg(names.size()));
            step.finish(true);
        });
    });
}

void Studio::pasteSelection() {
    if (pending() || !canPasteSelection())
        return;
    const auto *mime = QApplication::clipboard()->mimeData();
    const auto bytes = mime->data(objectMime);
    QJsonParseError error;
    const auto payload = bytes.size() <= maxPayloadBytes ? QJsonDocument::fromJson(bytes, &error) : QJsonDocument{};
    if (!payload.isObject() || error.error != QJsonParseError::NoError) {
        showNotice(tr("The clipboard does not contain a valid GraphType object package."), true);
        return;
    }
    // Offset successive copies by screen pixels, converted to the current
    // world scale. Geometry is still pasted atomically by the engine.
    const auto delta = canvas->worldDelta(QPointF(24, 24) * (pasteCount + 1));
    session.enqueue([this, payload = payload.object(), delta](Step step) {
        step.request({{"op", "paste"}, {"payload", payload}, {"offset", QJsonArray{delta.x(),delta.y()}}},
                     [this, step](const QJsonObject &reply) {
            if (!reply["ok"].toBool()) {
                step.finish(false);
                return;
            }
            QList<qint64> ids;
            for (const auto id : reply["pastedIds"].toArray())
                ids.append(id.toInteger());
            const bool inPlace = reply["pasteInPlace"].toBool();
            if (!inPlace) ++pasteCount;
            if (!ids.isEmpty()) {
                panel->selectMany(ids, ids.first());
                canvas->revealObjects(ids);
            }
            showNotice(inPlace ? tr("Pasted in place to preserve expression-dependent geometry.")
                               : tr("Pasted objects as new editable constructions."));
            step.finish(true);
        });
    });
}
