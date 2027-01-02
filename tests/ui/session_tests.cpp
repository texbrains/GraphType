#include "session.h"

#include <QCoreApplication>
#include <QJsonArray>
#include <optional>

namespace {
void check(bool passed, const char *message) {
    if (!passed)
        qFatal("%s", message);
}

struct Request {
    quint64 generation, id;
    QJsonObject command;
};

class FakeEngine final : public Engine {
public:
    void send(quint64 generation, quint64 id, const QJsonObject &command) override {
        sent.append(Request{generation, id, command});
    }

    void answer(const QJsonObject &response) {
        const auto current = sent.last();
        emit reply(current.generation, current.id, response);
    }

    void disconnectProcess() { emit lost(sent.last().generation, "process exited"); }

    QList<Request> sent;
};

QJsonObject frame(const QString &source, int serial = 1) {
    return {{"ok", true}, {"revision", 1}, {"reset", true}, {"serial", serial}, {"base", 0},
            {"document", QJsonObject{{"source", source}, {"objects", QJsonObject{}}}},
            {"objects", QJsonArray{}}, {"canUndo", false}, {"canRedo", false}, {"warnings", QJsonArray{}},
            {"publicationError", QJsonValue::Null}, {"center", QJsonArray{0, 0}}, {"scale", 1},
            {"upsert", QJsonArray{}}, {"remove", QJsonArray{}}, {"hiddenPoints", QJsonArray{}}};
}

QJsonObject patch(const QJsonArray &edit) {
    auto result = frame({}, 2);
    result.remove("document");
    result.remove("objects");
    result["reset"] = false;
    result["revision"] = 2;
    result["canUndo"] = true;
    result["base"] = 1;
    result["textEdit"] = edit;
    return result;
}

struct Fixture {
    FakeEngine *engine = new FakeEngine;
    Session session{std::unique_ptr<Engine>(engine)};
    QList<Session::Change> commits;
    int presented = 0;
    int interruptions = 0;

    Fixture() {
        session.setPresenter([this](const QJsonObject &) {
            ++presented;
            return true;
        });
        QObject::connect(&session, &Session::committed, [this](const QJsonObject &, Session::Change change) {
            commits.append(change);
        });
        QObject::connect(&session, &Session::interrupted, [this] { ++interruptions; });
    }

    void start(const QString &source) {
        session.submit({{"op", "inspect"}});
        engine->answer(frame(source));
        check(session.idle() && session.document()["source"] == source, "Initial drawing was not confirmed");
    }
};

void checkQueue() {
    Fixture f;
    auto &sent = f.engine->sent;
    std::optional<Session::Step> first;
    QList<int> completed;
    f.session.enqueue([&](Session::Step step) {
        first = step;
        step.edit({{"op", "inspect"}});
    }, [&](bool ok) { completed.append(ok ? 0 : -1); });
    for (int i = 1; i <= 32; ++i) {
        f.session.submit({{"op", "dependencies"}, {"name", "P" + QString::number(i)}},
                         [&, i](bool ok) { completed.append(ok ? i : -1); });
    }
    check(sent.size() == 1 && first->current(), "Only the first queued request may be in flight");
    const auto initial = sent.first();
    emit f.engine->reply(initial.generation, initial.id + 1, frame("# wrong"));
    check(f.presented == 0 && completed.isEmpty(), "A future request number completed the active request");
    f.engine->answer(frame("# start"));
    first->finish(false);
    first->edit({{"op", "undo"}});
    check(!first->current() && completed == QList<int>{0}, "An expired step advanced the queue");
    for (int i = 1; i <= 32; ++i) {
        const auto previous = sent.at(i - 1);
        emit f.engine->reply(previous.generation, previous.id, frame("# duplicate"));
        check(sent.size() == i + 1 && completed.size() == i && sent.last().id != previous.id
                  && sent.last().command["name"] == "P" + QString::number(i),
              "A duplicate reply consumed another request or reordered the queue");
        f.engine->answer({{"ok", true}, {"dependents", QJsonArray{}}});
        check(completed.last() == i, "A request finished out of order");
    }
    check(f.session.idle() && f.presented == 1, "Read-only replies must leave the current frame alone");
}

void checkDrawingPreviewQueue() {
    Fixture f;
    f.start("# a");
    QList<int> received;
    auto query=[&](int token){
        f.session.drawingPreview({{"op","drawPreview"},{"revision",1},{"token",token}},
            [&,token](const QJsonObject &r){if(r["ok"].toBool())received.append(token);});
    };
    query(1);
    check(f.session.idle()&&!f.session.blockGestures()&&f.engine->sent.size()==2,"Hover query blocked the editor");
    for(int i=2;i<=20;++i)query(i);
    check(f.engine->sent.size()==2,"Hover queries accumulated in flight");
    f.engine->answer({{"ok",true},{"ghost",QJsonObject{{"kind","point"}}}});
    check(f.engine->sent.size()==3&&f.engine->sent.last().command["token"]==20,"Hover query was not coalesced");
    query(21);
    f.session.submit({{"op","apply"},{"source","# b"}});
    check(f.session.blockGestures(),"A real queued edit should block new gestures");
    f.engine->answer({{"ok",true}});
    check(f.engine->sent.last().command["op"]=="apply","Real edit did not take precedence");
    f.engine->answer(patch({2,1,"b"}));
    check(f.session.idle()&&received==QList<int>{1,20}&&f.presented==2&&f.session.document()["source"]=="# b",
          "Hover results altered the confirmed drawing or consumed real work");
}

void checkRecovery() {
    Fixture f;
    f.start("# a");
    f.session.submit({{"op", "apply"}, {"source", "# b"}});
    f.engine->answer(patch({2, 1, "b"}));
    const auto confirmed = f.session.document();
    check(confirmed["source"] == "# b", "A valid delta must update the recovery snapshot");
    QList<bool> results;
    auto done = [&](bool ok) { results.append(ok); };
    std::optional<Session::Step> interrupted;
    f.session.enqueue([&](Session::Step step) {
        interrupted = step;
        step.edit({{"op", "append"}, {"source", "# unknown"}});
    }, done);
    const auto write = f.engine->sent.last();
    f.session.submit({{"op", "undo"}}, done);
    f.session.enqueue([](Session::Step) { qFatal("A cancelled operation started"); }, done);
    f.engine->disconnectProcess();
    const auto restore = f.engine->sent.last();
    check(f.session.state() == Session::State::Restoring && restore.generation > write.generation
              && restore.command["op"] == "open" && restore.command["document"] == confirmed,
          "Recovery must reopen the last confirmed drawing in a new process");
    interrupted->finish(true);
    emit f.engine->lost(write.generation, "duplicate exit");
    emit f.engine->reply(write.generation, restore.id, frame("# late"));
    emit f.engine->reply(restore.generation, write.id, frame("# duplicate"));
    check(results == QList<bool>{false, false, false} && f.interruptions == 1 && f.presented == 2
              && f.session.document() == confirmed, "Loss must cancel each job once and ignore late events");
    f.engine->answer(frame("# b"));
    check(!f.session.busy() && f.engine->sent.size() == 4 && f.commits.last() == Session::Change::Restore,
          "Recovery replayed the unknown edit or failed to publish a full frame");

    f.session.submit({{"op", "apply"}, {"source", "# c"}}, done);
    f.engine->answer(patch({2, 1, "c"}));
    f.session.submit({{"op", "export"}, {"format", "svg"}}, done);
    f.engine->disconnectProcess();
    check(f.session.state() == Session::State::Restoring && f.engine->sent.last().command["op"] == "open",
          "A successful edit should allow recovery after a subsequent read failure");
    f.engine->answer(frame("# c"));
    check(!f.session.busy() && f.session.document()["source"] == "# c"
              && results == QList<bool>{false, false, false, true, false},
          "An interrupted read should finish once and preserve the newer edit");
}

void checkRetry() {
    Fixture f;
    f.start("# local");
    f.engine->disconnectProcess();
    f.engine->answer(frame("# other"));
    check(f.session.state() == Session::State::Offline && f.session.document()["source"] == "# local"
              && f.presented == 1, "Recovery accepted a different drawing");
    f.session.restart();
    f.session.restart();
    check(f.engine->sent.size() == 3 && f.engine->sent.last().command["document"] == f.session.document(),
          "Manual retry must send the original snapshot exactly once");
    f.engine->answer(frame("# local"));
    check(!f.session.busy(), "Manual retry failed to restore the drawing");
    f.engine->disconnectProcess();
    check(f.session.state() == Session::State::Offline && f.engine->sent.size() == 3,
          "Repeated exits without user progress must not start a restart loop");
}

void checkStartup() {
    Fixture f;
    int failures = 0;
    f.session.submit({{"op", "inspect"}}, [&](bool ok) { failures += !ok; });
    f.engine->disconnectProcess();
    check(f.engine->sent.size() == 2 && f.engine->sent.last().command["op"] == "inspect",
          "Startup recovery must inspect the new process without an unconfirmed snapshot");
    f.engine->disconnectProcess();
    check(f.session.state() == Session::State::Offline && f.session.document().isEmpty() && failures == 1,
          "Repeated startup failure must stop and finish the pending operation once");
    f.session.restart();
    f.engine->answer(frame(""));
    check(!f.session.busy() && !f.session.document().isEmpty() && failures == 1, "Startup retry failed");
}

void checkResync() {
    Fixture f;
    const QString source = QString::fromUtf16(u"# \U0001f310");
    f.start(source);
    f.session.submit({{"op", "apply"}, {"source", "# ok"}});
    f.engine->answer(patch({3, 1, "!"})); // Splits a UTF-16 surrogate pair.
    const auto snapshot = f.engine->sent.last();
    check(snapshot.command["op"] == "inspect" && snapshot.generation == f.engine->sent.first().generation
              && f.presented == 1 && f.session.document()["source"] == source,
          "Invalid text delta must request a snapshot before changing the document or the canvas");
    f.engine->answer(frame("# ok", 3));
    check(!f.session.busy() && f.session.document()["source"] == "# ok" && f.presented == 2,
          "A fresh snapshot did not recover the accepted edit");
}
}

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    checkQueue();
    checkDrawingPreviewQueue();
    checkRecovery();
    checkRetry();
    checkStartup();
    checkResync();
    qInfo("GraphType session queue passed");
}
