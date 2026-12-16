import { Bridge } from "./bridge.js";

export const name = "islet-pet-bridge";

/**
 * Host-only Cordis plugin. It observes committed sessions and participates in
 * the scoped approval and user-question waterfalls. It never writes a profile,
 * session log, or user configuration.
 */
export function apply(ctx) {
  const bridge = new Bridge();
  const disposers = [];
  const listen = (event, listener, options) => {
    const off = ctx.on(event, listener, options);
    if (typeof off === "function") {
      disposers.push(off);
    } else if (off && typeof off.dispose === "function") {
      disposers.push(() => off.dispose());
    }
  };

  listen("session/event", (session, event) => {
    bridge.onSessionEvent(session, event);
  });
  listen("agent/created", (payload) => {
    bridge.onAgentCreated(payload);
  });
  listen("agent/disposed", (payload) => {
    bridge.onAgentDisposed(payload);
  });
  listen(
    "approval/request",
    (request, next) => bridge.handleApproval(request, next),
    { prepend: true },
  );
  listen(
    "user-questions/request",
    (request, next) => bridge.handleUserQuestions(request, next),
    { prepend: true },
  );

  ctx.effect(() => () => {
    for (const off of disposers.splice(0)) {
      try {
        off();
      } catch {
        // Registration cleanup must not prevent the bridge's own cleanup.
      }
    }
    bridge.dispose();
  });
}
