#pragma once

#include "layout/PageTypes.h"

#include <QString>
#include <functional>

namespace gazer {

class ActionLoopService;
class AppSettings;
class AssistSession;
class CommandRegistry;
class GazeMouseFollow;
class GazeReticle;
class ComboMouse;
class LookToMaps;
class MagnifierOverlay;
class MouseAssistState;
class MouseDwellMove;
class MouseLeftDrag;
class PageSession;

/// Heap-owned command wiring context (must outlive all command/signal handlers).
struct AssistCommandContext {
    CommandRegistry* commands = nullptr;
    AssistSession* session = nullptr;
    PageSession* pages = nullptr;
    LookToMaps* lookToMaps = nullptr;
    ComboMouse* comboMouse = nullptr;
    MouseDwellMove* mouseDwellMove = nullptr;
    MouseLeftDrag* mouseLeftDrag = nullptr;
    MagnifierOverlay* magnifier = nullptr;
    GazeReticle* gazeReticle = nullptr;
    GazeMouseFollow* gazeMouseFollow = nullptr;
    MouseAssistState* mouseAssist = nullptr;
    ActionLoopService* actionLoops = nullptr;
    AppSettings* settings = nullptr;
    std::function<void(bool persist)> applySettings;
    std::function<void()> refreshActiveIndicators;
    std::function<void(const QString&)> notifyStatus;
    std::function<void(bool)> setDwellSuspended;
    std::function<bool()> isDwellSuspended;
};

void registerAssistCommands(AssistCommandContext& ctx);

using PageDispatchFn = std::function<void(const QVector<PageAction>& actions, const QString& pageId,
                                          const QString& targetId)>;

/// Gate the activator cell so aim does not fire on the same dwell.
void gateAim(PageSession* pages, MouseDwellMove* mouseDwell, const QString& pageId,
             const QString& targetId);

/// After a page action arms mouse-dwell-move, gate the activator cell so aim
/// does not fire on the same dwell. Combo overlay place keeps its own origin gate.
PageDispatchFn wrapPageAimGate(PageSession* pages, MouseDwellMove* mouseDwell,
                               PageDispatchFn inner);

/// Start or cancel a left drag. `LeftDragFrom` parameterizes the press (`gaze`,
/// x/y, or current cursor); the end is aimed with gaze. `LeftDragTo` (`dragTo`)
/// gaze-places the press and parameterizes the end the same way. A second call
/// while placing or dragging cancels.
[[nodiscard]] bool applyLeftDrag(MouseDwellMove* mouseDwell, MouseLeftDrag* leftDrag,
                                 const PageAction& a, const std::function<void()>& refresh,
                                 const std::function<void(const QString&)>& notify,
                                 QString* error);

} // namespace gazer
