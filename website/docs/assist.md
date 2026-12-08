# Assist tools

Opened from the drawer **Assist** page (`example_assist`) or the mouse pad.

| Tool | Command | Notes |
|------|---------|--------|
| Gaze magnifier | `toggleMagnifier` | Live lens. Exclusive with the gaze reticle. |
| Show gaze | `toggleGazeReticle` | Marker at the gaze point. Exclusive with the magnifier. |
| Gaze mouse | `toggleGazeMouseFollow` | Cursor follows gaze. |
| Move mouse (dwell) | `mouseMoveToGaze` | Arm, then dwell a screen point. |
| Gaze click loop | `mouseMoveToGazeClickLoop` | Sticky dwell-move then click. |
| Magnify pick | `toggleMouseMoveMagPick` | Static zoom window for the pick. |
| Look to scroll | `lookToScroll` (`toggleLookToScroll`) | Place an origin, then scroll from gaze vs a circular deadzone. Optional hub pie (3–7 buttons) for speed, axis, reset, quit, resume, and the ring editor. |
| Look to mouse | `lookToMouse` | Same analog disk, driving pointer velocity. The deadzone center follows the pointer. Peak speed steps are 1, 5, 10, 25, 50, 100, 200, and 500 px/s. |
| Look to left / right stick | `lookToLeftStick` / `lookToRightStick` | Same analog disk, driving a virtual Xbox stick (ViGEm). Also on the [Gamepad](gamepad.md) board. |

| ComboMouse | `toggleComboMouse` | Inner drift ring + outer command pie. |
| Edit page | `openPageEditor` | Opens the XML designer. |

All four look-to maps can run at once, each with its own origin and rings. Tune them on Settings → **Gaze**. Edit opens a ring editor (hub size, deadzone, 0–100% ramp, optional outer deadzone, optional hub). **Dials → Edit layout** previews the hub pie for each screen edge and corner. The pie is 3 to 7 buttons in clockwise order, including Resume and Editor. Dwell a slice, then pick its action in the right column. Hub size stays inside the deadzone. Output stays at 100% outside the ramp until the outer deadzone. Preview draws analog rings at the origin (independent of whether the map is enabled). Overlay style is per part: draw a border and fill the background for pause, inner deadzone, max, and outer deadzone.

Scroll-map peak speeds: 0.5–8 notches/sec (`lts.speed.slower` / `.faster`). Overlay z-order (front → back): reticle, live lens, mag-pick, other assist overlays, then the page host.

The live lens, look-to maps, and ComboMouse are Settings → **Gaze**. The zoom window and click placement are Settings → **Pointer**. The zoom region uses the same markers as the final pick. Command names for these tools: [Commands](reference/commands.md#assist). Zoom tokens on XML click-at-gaze cells: [Actions](reference/actions.md#move-to-gaze-and-click-at-gaze).
