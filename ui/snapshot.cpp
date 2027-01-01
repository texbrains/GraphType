#include "session.h"

#include <QJsonArray>
#include <utility>

namespace {
// Offsets in the session protocol count UTF-16 code units, just like QString.
bool patchDocument(QJsonObject &next, const QJsonObject &reply) {
    if (reply.contains("textEdit")) {
        const auto patch = reply["textEdit"].toArray();
        if (patch.size() != 3 || !patch[2].isString())
            return false;
        auto text = next["source"].toString();
        const auto start = patch[0].toInteger(-1);
        const auto count = patch[1].toInteger(-1);
        if (start < 0 || start > text.size() || count < 0 || count > text.size() - start)
            return false;
        text.replace(start, count, patch[2].toString());
        if (!text.isValidUtf16())
            return false;
        next["source"] = text;
    }
    if (reply["frame"].isNull())
        next.remove("frame");
    else if (reply.contains("frame")) {
        if (!reply["frame"].isObject())
            return false;
        next["frame"] = reply["frame"];
    }
    if (reply.contains("publication")) {
        const auto publication = reply["publication"];
        if (publication.isNull())
            next.remove("publication");
        else if (publication.isObject())
            next["publication"] = publication;
        else
            return false;
    }
    if (reply.contains("itemUpdates")) {
        if (!reply["itemUpdates"].isObject())
            return false;
        auto items = next["objects"].toObject();
        const auto updates = reply["itemUpdates"].toObject();
        for (auto it = updates.begin(); it != updates.end(); ++it) {
            if (it.value().isNull())
                items.remove(it.key());
            else if (it.value().isObject())
                items.insert(it.key(), it.value());
            else
                return false;
        }
        next["objects"] = items;
    }
    return true;
}
}

bool Session::applyFrame(const QJsonObject &reply, bool preview, Change change) {
    Profile::Span elapsed("session_apply_frame");
    const auto nextSerial = reply["serial"].toInteger(-1);
    const auto base = reply["base"].toInteger(-1);
    const bool reset = reply["reset"].toBool();
    if (!reply["ok"].toBool() || !reply["reset"].isBool() || nextSerial < 1
        || !reply["canUndo"].isBool() || !reply["canRedo"].isBool())
        return false;
    QJsonObject next = confirmed;
    if (reset) {
        next = reply["document"].toObject();
        if (base != 0 || !next.value("source").isString() || !next.value("objects").isObject()
            || !reply["objects"].isArray())
            return false;
        if (change == Change::Restore && !confirmed.isEmpty() && next != confirmed)
            return false;
    } else {
        if (change != Change::Edit || confirmed.isEmpty() || base != serial || nextSerial - 1 != base)
            return false;
        if (!preview && !patchDocument(next, reply))
            return false;
    }
    if (present && !present(reply))
        return false;
    serial = nextSerial;
    if (!preview) {
        confirmed = std::move(next);
        logRevision = reply["revision"].toInteger(logRevision);
        if (!reply["warnings"].toArray().isEmpty())
            Diagnostics::event("geometry.warning", "warning", logSession, generation, ticket, logRevision);
        emit committed(reply, change);
    }
    return true;
}
