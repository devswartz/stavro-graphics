# Integrating a host loop

Stavro Graphics performs synchronous drawing on the context owner thread. The host supplies time, handles input, requests frames and presents completed output. One application loop can own all of this.

## Event-driven rendering

Keep a dirty flag, an optional next scheduled update and at most one pending display callback. On native platforms wait through the framework event loop. In the browser return control to the browser. Do not block the UI thread waiting for a repaint.

1. On input, preserve the event's timestamp and apply it in order. Invalidate the affected view. Coalesce repaint requests while preserving input samples.
2. On the next display tick, clear the pending flag and advance animation using monotonic elapsed time. Rebuild only invalidated content. Submit the frame with sg_render and present the output before another call can invalidate the borrowed bytes.
3. Request another tick if any animation is active or a new invalidation arrived. Always present the final settled frame. When only a future deadline remains, schedule one wakeup for it.
4. With no pending work, let the host wait for input, exposure, resize, focus changes or a background task completion. On shutdown cancel callbacks and destroy the SDK context on its owner thread.

Multiple views can share a scheduler. Combine activity across visible views, use the earliest pending deadline and cache unchanged surfaces. A worker can post an event to the owner thread. Context handles and output buffers must stay on that thread.

## Continuous games

Keep the existing game loop. Run simulation on its chosen fixed timestep, interpolate presentation state if needed, and draw once per presentation opportunity. Keep frame time separate from simulation step count. After a stall, bound catch-up work and sample visual animation at the current time. Pause or rebase the clock when resuming if the app should freeze while hidden.

The Lab's lab_draw and lab_active functions illustrate application policy and are not required SDK imports. The current backend produces software RGBA output. A game may need to upload that output to a texture. Measure transfer and paint costs at the actual resolution before committing to a frame budget.
