#include "session.h"

#include <QScopedValueRollback>
#include <utility>

Session::Session(std::unique_ptr<Engine> backend) : engine(std::move(backend)) {
    Diagnostics::event("session.start", "info", logSession, generation);
    connect(engine.get(), &Engine::reply, this, [this](quint64 epoch, quint64 id, const QJsonObject &reply) {
        if (epoch == generation && id == ticket && response) {
            auto key = profileRequest;
            if (Profile::enabled())
                key.frame = reply["serial"].toInteger();
            const Profile::Scope scope(key);
            Profile::Span elapsed("gui_reply_apply");
            Profile::mark("gui_reply");
            std::exchange(response, {})(reply);
        }
    });
    connect(engine.get(), &Engine::lost, this, [this](quint64 epoch, const QString &reason) {
        if (epoch == generation)
            disconnectEngine(reason);
    });
}

Session::~Session() {
    Diagnostics::event("session.end", "info", logSession, generation, ticket, logRevision);
}

void Session::setPresenter(std::function<bool(const QJsonObject &)> showFrame) {
    present = std::move(showFrame);
}

bool Session::idle() const {
    return (!active || processingDrawingPreview) && moves.empty() && jobs.empty() && !restartAfterPreview && status != State::Restoring;
}

bool Session::blockGestures() const {
    return status != State::Online || restartAfterPreview || (!dragging && (!jobs.empty() || (active && !processingMove && !processingDrawingPreview)));
}

void Session::enqueue(Operation start, Completion done) {
    if (status != State::Online) {
        if (done)
            done(false);
        return;
    }
    pendingPreview.reset(); // a real operation outranks disposable hover work
    jobs.push_back({std::move(start), std::move(done)});
    dispatch();
}

void Session::submit(QJsonObject command, Completion done) {
    enqueue([command = std::move(command)](Step step) { step.edit(command); }, std::move(done));
}

void Session::drag(QJsonObject command, bool preview) {
    if (blockGestures())
        return;
    // Only the unsent tail of the current gesture can be replaced. A release
    // is a commit and forms a boundary even if the next drag starts at once.
    if (!moves.empty() && moves.back().value("preview").toBool()) {
        if (Profile::enabled())
            Profile::mark("drag_coalesced",
                {traceSession, generation, 0, quint64(moves.back()["_profile_input"].toInteger()), 0});
        moves.pop_back();
    }
    if (Profile::enabled()) {
        const auto input = Profile::current().input;
        command["_profile_input"] = qint64(input);
        Profile::mark("drag_enqueue", {traceSession, generation, 0, input, 0});
    }
    pendingPreview.reset();
    dragging = preview;
    command["preview"] = preview;
    moves.push_back(std::move(command));
    dispatch();
}

void Session::cancelDrag() {
    if (!dragging)
        return;
    dragging = false;
    if (!moves.empty() && moves.back().value("preview").toBool())
        moves.pop_back();
    // Preserve earlier releases. Repaint the accepted drawing before any
    // waiting save, print or close continues after a lost mouse grab.
    jobs.push_front({[](Step step) { step.edit({{"op", "inspect"}}); }, {}});
    dispatch();
}

void Session::drawingPreview(QJsonObject command, Reply done) {
    if (status!=State::Online || dragging || !jobs.empty() || !moves.empty() || restartAfterPreview) return;
    pendingPreview=PreviewJob{std::move(command),std::move(done)};
    dispatch();
}

void Session::cancelDrawingPreview() {
    pendingPreview.reset();
}

void Session::dispatch() {
    if (dispatching)
        return;
    QScopedValueRollback guard(dispatching, true);
    // Local file actions may finish synchronously. Drain them without recursion.
    while (!active && status == State::Online && (!moves.empty() || (!dragging && !jobs.empty()))) {
        active = ++nextJob;
        const Step step(*this, active);
        processingMove = !moves.empty();
        if (processingMove) {
            auto command = std::move(moves.front());
            moves.pop_front();
            emit scheduleChanged();
            step.edit(command);
        } else {
            auto job = std::move(jobs.front());
            jobs.pop_front();
            completion = std::move(job.done);
            emit scheduleChanged();
            job.start(step);
        }
    }
    // Hover queries are the lowest-priority work and do not block pointer
    // gestures or replace the confirmed frame. There is one in-flight and
    // at most one unsent request, with real edits always taking precedence.
    if (!active && status==State::Online && !dragging && pendingPreview
        && jobs.empty() && moves.empty() && !restartAfterPreview) {
        auto preview=std::move(*pendingPreview);
        pendingPreview.reset();
        if (preview.command["revision"].toInteger()==logRevision) {
            active=++nextJob;
            processingDrawingPreview=true;
            send(preview.command,[this,done=std::move(preview.done)](const QJsonObject &reply) {
                active=0;
                processingDrawingPreview=false;
                if (!restartAfterPreview && done)done(reply);
                if (restartAfterPreview) {
                    restartAfterPreview=false;
                    restart();
                }
                dispatch();
            });
        }
    }
    emit scheduleChanged();
}

bool Session::Step::current() const {
    return session->active == number;
}

void Session::Step::finish(bool ok) const {
    if (!current())
        return;
    auto done = std::exchange(session->completion, {});
    session->active = 0;
    session->processingMove = false;
    if (done)
        done(ok);
    session->dispatch();
}

void Session::Step::edit(const QJsonObject &command) const {
    request(command, [step = *this](const QJsonObject &reply) { step.finish(reply["ok"].toBool()); });
}

void Session::Step::request(const QJsonObject &command, Reply reply) const {
    if (!current())
        return;
    session->send(command, [owner = session, command, reply = std::move(reply)](const QJsonObject &result) {
        owner->accept(command, result, reply);
    });
}

void Session::send(const QJsonObject &command, Reply reply) {
    Q_ASSERT(!response);
    response = std::move(reply);
    ++ticket;
    if (Profile::enabled()) {
        profileRequest = {traceSession, generation, ticket, quint64(command["_profile_input"].toInteger()), 0};
        Profile::mark("request_dispatch", profileRequest);
        auto wire = command;
        wire.remove("_profile_input");
        wire["_profile"] = Profile::toJson(profileRequest);
        engine->send(generation, ticket, wire);
    } else {
        engine->send(generation, ticket, command);
    }
}

void Session::accept(const QJsonObject &command, const QJsonObject &reply, Reply done) {
    const auto op = command["op"].toString();
    const bool preview = command["preview"].toBool();
    const bool ok = reply["ok"].toBool();
    automaticRetry = true;
    // A live expression may be incomplete while the user types. Its validation
    // failure belongs to that dialog, never to the accepted drawing notice.
    if (op == "curvePreview" || op == "drawPreview") {
        done(reply);
        return;
    }
    if (!ok) {
        if (!preview)
            Diagnostics::event("engine.request_rejected", "warning", logSession, generation, ticket, logRevision);
        if (op == "inspect")
            return disconnectEngine(reply["error"].toString());
        if (!preview && command.contains("preview")) {
            // A rejected release leaves the last preview on screen.
            const auto rejected = ticket;
            send({{"op", "inspect"}}, [this, done, reply, op, rejected](const QJsonObject &frame) {
                if (!applyFrame(frame, false, Change::Edit))
                    return disconnectEngine(tr("Could not restore the drawing."));
                emit problem(reply["error"].toString());
                emit requestRejected(op, reply["error"].toString(), reply["errorLine"].toInt(),
                                     false, rejected, logRevision);
                done(reply);
            });
            return;
        }
        emit problem(reply["error"].toString());
        emit requestRejected(op, reply["error"].toString(), reply["errorLine"].toInt(),
                             preview, ticket, logRevision);
    } else if (op != "dependencies" && op != "export" && op != "language" && op != "copy" && op != "curveDomain" && op != "helperPreview") {
        const auto change = op == "open" || op == "new" ? Change::Replace : Change::Edit;
        if (!applyFrame(reply, preview, change)) {
            // A missing base invalidates both the display patch and the document
            // patch. Ask this same process for the already accepted edit once.
            if (reply["reset"].toBool() || op == "inspect")
                return disconnectEngine(tr("Could not display the drawing."));
            send({{"op", "inspect"}}, [this, done, change](const QJsonObject &frame) {
                if (!applyFrame(frame, false, change))
                    return disconnectEngine(tr("Could not restore the drawing."));
                done(frame);
            });
            return;
        }
        if (preview)
            emit previewed(command);
    }
    done(reply);
}

void Session::disconnectEngine(const QString &reason) {
    // Invalidate the old process and all outstanding continuations before
    // notifying callers. Never replay a write whose result was lost.
    const bool restart = status == State::Online && automaticRetry;
    Diagnostics::event("engine.disconnected", "error", logSession, generation, ticket, logRevision);
    status = restart ? State::Restoring : State::Offline;
    automaticRetry = false;
    ++generation;
    response = {};
    active = 0;
    dragging = processingMove = processingDrawingPreview = restartAfterPreview = false;
    pendingPreview.reset();
    moves.clear();
    auto done = std::exchange(completion, {});
    auto cancelled = std::exchange(jobs, {});
    emit scheduleChanged();
    emit interrupted(reason);
    if (done)
        done(false);
    for (auto &job : cancelled)
        if (job.done)
            job.done(false);
    if (restart)
        restore();
}

void Session::restart() {
    if (processingDrawingPreview && jobs.empty() && moves.empty()) {
        pendingPreview.reset();restartAfterPreview=true;emit scheduleChanged();return;
    }
    if (status != State::Offline && busy())
        return;
    if (status == State::Online)
        ++generation;
    status = State::Restoring;
    Diagnostics::event("engine.restart_requested", "info", logSession, generation, ticket, logRevision);
    emit scheduleChanged();
    restore();
}

void Session::restore() {
    Diagnostics::event("engine.restore_start", "info", logSession, generation, ticket, logRevision);
    const QJsonObject command = confirmed.isEmpty() ? QJsonObject{{"op", "inspect"}}
                                                   : QJsonObject{{"op", "open"}, {"document", confirmed}};
    send(command, [this](const QJsonObject &reply) {
        if (!applyFrame(reply, false, Change::Restore)) {
            const auto error = reply["error"].toString();
            return disconnectEngine(error.isEmpty() ? tr("Could not restore the drawing.") : error);
        }
        status = State::Online;
        Diagnostics::event("engine.restored", "info", logSession, generation, ticket, logRevision);
        emit scheduleChanged();
    });
}
