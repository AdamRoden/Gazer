# Page XML

Pages live in `resources/layouts/*.xml`. **Catalog id = filename stem** (`qwerty_main.xml` → id `qwerty_main`). User copies in `%AppData%\Gazer\layouts` override the same id. Parsed by `PageLoader` into `PageDocument` (`src/layout/`). The page editor reads and writes this format.

Runtime notes for the live session: [src/layout/README.md](../src/layout/README.md). User-facing action catalog (every type, value token, and what runs): [website/docs/reference/actions.md](../website/docs/reference/actions.md). Command names: [website/docs/reference/commands.md](../website/docs/reference/commands.md) and [src/app/Commands.md](../src/app/Commands.md).

---

## Document tree

```xml
<Page id="…" name="…">
  <Style id="…"/>          <!-- named chrome; omit id for page default -->
  <Dwell id="…"/>          <!-- named timing; omit id for page default -->
  <Zone …/>                <!-- screen-anchored chip -->
  <Grid …>                 <!-- placed mesh of rows × columns -->
    <Button …/>
    <Row …>                <!-- one horizontal run; children sit in document order -->
      <Button …/>
    </Row>
    <Column …/>            <!-- one vertical stack -->
    <Card …/>              <!-- a column with group chrome -->
  </Grid>
</Page>
```

`Label`, `Display`, `Slider`, `Switch`, `Choice`, `Tab`, and `Swatch` are buttons with a fixed role. `padding` is the old `margin`. `bind` is the old `activeState`. `span` is `colSpan` when the control stays one row tall.

An `id` is optional. Write one when code looks the control up by name (`phrase`, `open_keyboard`, a grid the session finds). Otherwise the loader assigns a slot name (`board/0,1`) for dwell and the editor, and the writer leaves it out. `Cell`, `SubGrid`, `margin`, and `activeState` still load.

Child order is free inside a mesh. A `Row`, `Column`, or `Card` places children that omit `row` and `col` in document order. Grids and zones are painted and hit in document order within a page; attached pages stack newest in front.

---

## Runtime rules

| Rule | Behavior |
|------|----------|
| Dims | Integer token = pixels (`150`). Token with `.` or `/` = proportion of the bounds (`0.5`, `1/2`). Arithmetic with `A_ScreenWidth` / `A_ScreenHeight` is pixels (`A_ScreenHeight/9*16`), evaluated against the placement surface passed at resolve time (work area when `desktopMode`). `clamp(value, min, max)` bounds a pixel expression. Grid tracks add `*` / `2*` for leftover space (`rowHeights="80,*,120"`). |
| Style / dwell | Page inherits from settings, then overrides per field. Unspecified dwell uses **rapid** for Send / modifiers / mapping keys / composer typing, and **standard** for everything else (including mouse, AHK, and assist toggles). Grids, cells, and zones inherit from the **page** (never from a parent grid). Named `style` / `dwell` plus inline attrs override individual members. Unset `background` paints as the page/theme canvas (`bg100`). Grid resolve then drops `foreground` / `progressStyle` / `progressColor`. |
| Overlap | Topmost attached page’s grid is opaque. Shell grids/zones paint and hit above the rest. A cell on a buried grid does not come forward when dwelled; only the unoccluded part hit-tests. |
| Drawer / quit | Layer membership. Master XML puts dock chips on layer 1, the drawer on 2, quit on 3. `ShowLayers` sets the visible set (Main chip `1,2`; Dismiss `1`; Quit `1,3`). Consecutive ShowLayers in one cell are applied together, then the drawer animates: appear when a `drawerMotion` grid is shown, dismiss when it is the last master grid hidden, snap when another master grid remains. Hidden shell grids do not reserve host space. |
| Auto-close | Idle on an `autoClose` grid or page closes those boards (root never destroys itself). Duration and the master on/off switch are Settings (`layoutAutoClose`, `layoutAutoCloseIdleMs`). `suspendDwell` stops the idle timer; `resumeDwell` restarts it from zero. |
| Zones | Chrome is hidden until dwell progress or activation flash. Engaged dwell includes the on-screen progress strip. |

---

## Dimensions

Used by `offset`, `size`, `dwellOffset`, `dwellSize`, grid tracks, `MouseMoveToPoint`, `LeftDragFrom`, and `LeftDragTo`.

| Token | Meaning | Example |
|-------|---------|---------|
| Integer | Pixels | `150`, `80px` |
| `.` or `/` | Proportion of the reference axis (width for x, height for y) | `0.25`, `1/2` |
| `h` suffix | Proportion of the **height** on either axis (square boards) | `size="0.25h,0.25h"` |
| `A_ScreenWidth` / `A_ScreenHeight` | Pixel arithmetic vs the placement surface | `A_ScreenHeight/9*16` |
| `clamp(v, min, max)` | Bound a pixel expression | `clamp(1.8*A_ScreenHeight, 1080, A_ScreenWidth)` |
| `*` / `2*` | Grid tracks only: share leftover space | `rowHeights="80,*,120"` |

**Pairs** (`offset`, `size`) are `x,y`. Commas inside parentheses do not split the pair:

```xml
size="800,400"
size="0.5,0.27"
size="A_ScreenHeight, 0.27"
size="clamp(1.8*A_ScreenHeight, 1080, A_ScreenWidth), A_ScreenHeight"
```

`desktopMode="true"` uses the virtual desktop as the bounds reference; otherwise the current screen.

---

## Colors

`background`, `foreground`, `border`, `progressColor`:

| Form | Example |
|------|---------|
| Hex | `#RRGGBB`, `#AARRGGBB` (`#aa000000`) |
| Theme role | `background`, `accent`, `progress`, `foreground`, `danger`, `border` |
| Tone stop | `bg100` … `bg05`, `accent100` … `accent05` |
| Palette stop | `red05` … `red95`, same weights on `orange`, `amber`, `yellow`, `lime`, `green`, `emerald`, `teal`, `cyan`, `sky`, `blue`, `indigo`, `violet`, `purple`, `fuchsia`, `pink`, `rose`, `neutral` |

Names resolve from the live theme (Settings → Theme). `bg100` is the canvas; `accent100` is the accent. Lower `bg*` / `accent*` numbers mix toward white or black, whichever contrasts the seed. `bg*` stops mix against the page canvas (page `background`, else theme `bg100`). Palette stops are the named hexes from the color picker (`red05` is the lightest red, `red95` the darkest). Empty `progressColor` inherits settings.

Unset backgrounds inherit inline → named style → page (same overlay as other chrome). Empty still paints as `bg100`. Hover steps one stop on the tone ladder (toward white or black, whichever contrasts the canvas). Active shades `bg*` / `neutral*` (and empty) toward black by one stop, then mixes with accent. Every other fill — `accent*`, `red80`, hex, … — becomes a one-stop-darker canvas (`bg100` shaded toward black). `foreground` picks light or dark ink so the fill stays readable. Light ink is judged as if the fill were two 10-weight stops darker (`80`→`60`).

---

## `<Page>`

| Attribute | Description |
|-----------|-------------|
| `id` | **Required** catalog id (match the filename stem) |
| `name` | Title (defaults to `id`) |
| `master` | Process-lifetime root. Only one. Cannot be live-tested from the editor. |
| `autoClose` | Opts the page into idle close. Duration is Settings `layoutAutoCloseIdleMs`. |
| `showLayers` | Comma-separated layer numbers visible when the page opens. Default `1`. Live `ShowLayers` actions replace this set. |
| chrome / dwell attrs | Override settings per field (`background`, `scanGrace`, `activation`, …). Grids, cells, and zones inherit these. |

Child elements: `<Style>`, `<Dwell>`, `<Zone>`, `<Grid>`.

```xml
<Page id="tools" name="Tools" autoClose="true" radius="16" showLayers="1">
  …
</Page>
```

---

## `<Style>`

Named or anonymous chrome. An unnamed `<Style>` (no `id`) sets the page default. Grids, cells, and zones reference a named style with `style="id"` and may override the same attributes inline. They inherit from the page, never from a parent grid.

| Attribute | Description |
|-----------|-------------|
| `id` | Omit to set the page default style |
| `background`, `foreground`, `border` | Colors (see [Colors](#colors)). Grids ignore `foreground`. |
| `thickness` | Border widths: one value, or `t,r,b,l` |
| `radius` | Corner radii: one value, or `tl,tr,br,bl` |
| `progressStyle` | How dwell progress is drawn. Comma-separated: `radial`, `pie`, `fill` (center), `fillup`, `filldown`, `fillleft`, `fillright`. Grids ignore this. |
| `progressColor` | Dwell-progress accent. Empty inherits settings. Grids ignore this. |
| `blur` | Frosted-glass blur radius |

The same chrome attributes may be set on `<Page>`, `<Grid>`, `<Cell>`, and `<Zone>`.

```xml
<Style id="chip" background="#99000000" blur="15" radius="900,900,0,0"
       progressStyle="fillup"/>
<Style id="quitYes" background="#9b2226" foreground="#ffffff" radius="12"/>
```

---

## `<Dwell>`

Named or anonymous timing. An unnamed `<Dwell>` (no `id`) sets the page default for every cell on the page. Grids, cells, and zones inherit from the page, never from a parent grid. They may reference a named dwell with `dwell="id"` and override individual members inline.

When the page does not set a default, Speed settings supply **rapid** dwell (keys, composer typing, modifiers) or **standard** dwell (settings, navigation, mouse, AHK, assist toggles). Scan grace is a shared advanced Speed setting.

| Attribute | Description |
|-----------|-------------|
| `id` | Omit to set the page default |
| `scanGrace` | Milliseconds on-target before progress starts |
| `dwellGrace` | Blink / look-away grace (ms). Progress **pauses** during this window. |
| `activation` | Comma-separated step times in ms. Last step repeats while gaze holds. `0` fires immediately after scan grace. |

```xml
<Dwell id="vert1" scanGrace="200" activation="200,600"/>
<Cell row="0" col="0" dwell="vert1" command="toggleLookToScroll"/>
<Cell row="0" col="1" scanGrace="80" activation="400" send="a"/>
```

---

## Inheritance

```
Settings (standard or rapid, by action type)
  └── Page (unnamed <Style>/<Dwell> or inline attrs)
        └── Cell / Zone / Grid   via style="id" / dwell="id" + inline overrides
```

Grids never pass chrome or dwell down to their cells (including background). Grid resolve drops `foreground`, `progressStyle`, and `progressColor` (grids paint a surface only).

---

## `<Grid>` / `<SubGrid>`

A Grid is a placed rectangle of rows and columns. `SubGrid` occupies a parent cell span (`row`, `col`, `rowSpan`, `colSpan`) and has the same mesh attributes.

| Attribute | Description |
|-----------|-------------|
| `id` | Optional id |
| `anchor` | `TopLeft`, `Top`, `TopRight`, `Left`, `Center`, `Right`, `BottomLeft`, `Bottom`, `BottomRight`. Top pins top-center to top-center of the reference. |
| `offset`, `size` | `x,y` dim pairs (see [Dimensions](#dimensions)) |
| `desktopMode` | `true` = virtual desktop bounds; else current screen |
| `rows`, `columns` | Cell mesh |
| `gap`, `padding` | Pixels between children / inside the box. `margin` still loads as `padding` |
| `rowHeights`, `columnWidths` | Per-track sizes, XAML GridLength-style. Integer token = pixels (`80`, `80px`). `*` / `2*` share leftover space after fixed tracks. Also accepts dim tokens (`0.25`, `1/4`, `0.25h`, `A_ScreenHeight/20`, `clamp(...)`). Missing tracks are `*`. Pixel tracks that overflow the inner size scale down together, unless `scroll="true"`. Equal rows/columns when the matching attribute is omitted. |
| `scroll` | `true` keeps fixed tracks at their authored size and clips children to the slot. A star row is the natural height of the subgrid in that row, so it is not shrunk to the leftover viewport. The runtime pixel shift is not saved. A sibling column that holds scroll chrome (`scrollbar`, `scrollUp`, or `scrollDown`) is given no width when the content fits. |
| `drawerMotion` | Scale animation when shown/hidden as the master drawer |
| `shell` | Always-on-top layer (dock chrome). Cells inherit shell from their grid. |
| `autoClose` | Idle-close this grid |
| `layers` | Comma-separated layer membership (`1,2`). Top-level default `1`. Nested grids that omit `layers` inherit the parent. Visible when any listed layer is in the page's current `showLayers`. Nested subgrids are skipped when the parent is off-layer, so a parent that hosts children on several layers should list all of them (`layers="1,2"`). A nested face that should stay on layer 1 while siblings use other layers must write `layers="1"` (omitting it inherits the parent). |
| `style`, `dwell` | Named style/dwell ids, plus inline chrome/dwell attrs |
| `src` | Catalog page id. This grid is a slot: the named grid from that page is laid out in this cell span (nested placement; the fragment's `anchor` / `offset` / `size` / `desktopMode` are ignored). A `src` grid cannot have `Cell` or `SubGrid` children. |
| `grid` | With `src`: grid id inside that page (`grid="board"`). Empty = the fragment's first top-level grid. |

```xml
<Grid id="board" desktopMode="true" rows="3" columns="12"
      anchor="Bottom" offset="0,0" size="1280,280"
      gap="4" margin="4">
  …
</Grid>

<Grid id="board" desktopMode="true" rows="4" columns="3"
      anchor="Top" offset="0,0"
      size="clamp(1.8*A_ScreenHeight, 1080, A_ScreenWidth), A_ScreenHeight"
      gap="72" margin="90" rowHeights="*,2*,2*,2*">
  …
</Grid>

<SubGrid id="body" row="1" col="1" src="main_settings_dwell" grid="board"/>
```

`src` is resolved at collect/rebuild, not flattened into the host AST. Style and dwell on the inlined cells still come from the fragment page. Live targets keep the fragment's page id (`main_settings_dwell/dwell_edit`). `HostPage` changes `src` on the live host; `OpenPage` of the fragment still attaches it as a full board (editor F5).

---

## `<Button>` / `<Cell>`

The writer emits `<Button>`, `<Label>`, `<Display>`, `<Slider>`, `<Switch>`, `<Choice>`, `<Tab>`, or `<Swatch>`. `<Cell>` still loads. Controls do **not** take `shell` or `layers` — they follow their grid. Omit `id` unless something looks the control up by name.

| Attribute | Description |
|-----------|-------------|
| `id` | Optional. Keyboard letter cells often use `ch_<codepoint>_<row>_<col>` (codepoints, not key names). |
| `row`, `col` | 0-based mesh index |
| `rowSpan`, `colSpan` | Default `1` |
| `label` | Primary text (newlines allowed). If `label` and `icon` are omitted, a `send` key is the face. While Shift is held, `shiftSend` is the face when set; otherwise the US QWERTY shifted glyph of `send`. |
| `icon` | Stem of a file in `resources/icons/svg/` (`menu`, `mouseLeftClick`, `keyTab`). Case-insensitive; trailing `Icon` ignored. Unknown names fall back to the label. An icon with no label stays icon-only even when `send` is set. |
| `caption` | Secondary line (settings descriptions; scrollbar `offset,visible,total`; volume slider) |
| `role` | Visual / hit role (see [Roles](#roles)) |
| `textStyle` | `caption`, `body`, `title`, `section`, `key`. `row` is an icon on the left and one elided line. An icon with no label is centered and scales with the cell |
| `style`, `dwell` | Named ids |
| `visibleWhen` | Predicate (see [Visibility](#visibility-and-accent)) |
| `bind` | Accent when this key is true (see [Visibility](#visibility-and-accent)). `activeState` still loads |
| `suspendExempt` | Still a dwell target while global dwell is paused (`dwellExempt` is a legacy alias) |
| `actionLoop` | Repeat the action until activated again |
| `settingKey` | Bind to a settings field (live boards) |
| chrome / dwell / **one** action attr | Inline overrides. `send` and `shiftSend` may appear together. |

Nested `<SubGrid>` occupies a cell span.

---

## Roles

`role` decides paint and whether the item is a dwell target.

| Role | Dwell target? | Notes |
|------|---------------|--------|
| (omitted) | yes | Ordinary button |
| `toggle` | yes | Independent on/off (switch chrome) |
| `choice` | yes | One-of-a-set (radio chrome). With stamped `background` + `progressColor`, paints as a scheme preview. |
| `swatch` | yes | Round color well |
| `swatchrect` | yes | Rounded-rectangle color well |
| `tab` | yes, unless no actions | No actions = current tab (selected, not a target) |
| `slider` | yes if it has a command | Gaze-follow scrub. Without actions it is passive. A `caption="volume"` slider stays passive. `VolumeBoard` waits `kTrackLockMs` (400 ms), or the cell's `scanGrace` when that is set, before the Speak output level follows |
| `colorfield` | no | HSV saturation×value square (click-at-gaze on the live color picker) |
| `headpreview` | no | Live 3D head mesh (same renderer as tray Head preview) |
| `curvefield` | yes if it has a command | Input→output transfer curve. Caption `in,out;in,out;…` is a fallback; the live host supplies typed points. |
| `label`, `value`, `display`, `preview` | no | Text / preview only |
| `scrollbar` | no | Vertical gaze track beside a `scroll="true"` grid. Caption `offset,visible,total` is filled from that grid. Looking along it scrolls. |
| `scrollUp`, `scrollDown` | yes | End buttons of that track. At the end of the range they are not targets. |

---

## Visibility and accent

### `visibleWhen`

Tiny predicate, **not** JavaScript.

| Expression | Show when |
|------------|-----------|
| (omitted) | Always |
| `ident` | Property is true |
| `!ident` | Property is false |

Known session properties:

| Property | True when |
|----------|-----------|
| `expanded` | Any master-page grid is shown (drawer or quit) |
| `dwellSuspend` | Global dwell pause is on |
| `hover_custom` | Theme hover outline uses a custom color |
| `flash_custom` | Theme flash uses a custom color |

```xml
<Zone id="mainChip" visibleWhen="!expanded" …/>
```

### `bind`

Paints the control as on when the resolver key is true. `activeState` still loads as the same field. Common keys:

| Key | Meaning |
|-----|---------|
| `dwellSuspend` | Pause dwell |
| `magnifier`, `gazeReticle`, `gazeMouseFollow` | Assist toggles |
| `lookToScroll`, `comboMouse` | LTS / ComboMouse |
| `mouseMoveToGaze`, `mouseLeftClickAtGaze`, … | Armed dwell-move |
| `mouse.leftHold` / `.rightHold` / `.middleHold` | Button hold |
| `mod.shift` / `mod.ctrl` / `mod.win` / `mod.alt` | Modifier held (`mod.shift.locked` for lock) |
| `compose.busy` / `compose.speaking` / `compose.editMode` | Composer |
| `theme.light`, `settings.dwell.fast`, … | Settings / theme commands |

Prefix `!` negates (`bind="!dwellSuspend"`).

---

## `<Zone>`

Screen-anchored chip (dock Main/Sleep, keyboard edge keys). Same leaf fields as a cell, plus placement.

| Attribute | Description |
|-----------|-------------|
| `anchor`, `offset`, `size` | Same as Grid |
| `desktopMode` | Same as Grid |
| `dwellOffset`, `dwellSize` | Optional off-screen (or larger) dwell hit region vs the painted chip |
| `shell` | Always-on-top layer; cells inherit this from their grid instead |
| `layers` | Same as Grid |

```xml
<Zone id="mainChip" anchor="Bottom" offset="0,0" size="200,100"
      dwellOffset="0,300" dwellSize="300,200"
      style="chip" label="Main" icon="menu"
      suspendExempt="true" visibleWhen="!expanded" shell="true">
  <Command value="resumeDwell"/>
  <ShowLayers value="1,2"/>
</Zone>
```

---

## Layers

Each grid/zone lists membership (`layers="1,2"`). The page has a visible set (`showLayers` on open, then `ShowLayers` actions).

An item is visible if **any** of its layers is in the visible set. Top-level default: `1`. Nested grids that omit `layers` inherit the parent. The writer omits a nested `layers` attribute when it matches the parent, and always writes it when they differ — including `layers="1"` inside a multi-layer parent.

Typical master page:

| Layer | Content |
|-------|---------|
| 1 | Dock chips (Main, Sleep) |
| 2 | Drawer |
| 3 | Quit confirm |

Keyboard symbol boards are extra layers on the **same** page (`ShowLayers` `1` ↔ `2`), not extra `OpenPage`s. Caps uses `command="leftShift"` with `bind="mod.shift"`, not a second letter layer.

A parent grid that hosts children on several layers must list all of them so the parent is not skipped. Nested Rows and Columns inside that parent inherit those layers. Overlapping faces that should stay on layer 1 must author `layers="1"`:

```xml
<Grid id="vert1" layers="1,2">
  <SubGrid id="edge" row="3" col="0" layers="1">…</SubGrid>
  <SubGrid id="keyboard" row="3" col="0" layers="2">…</SubGrid>
</Grid>
```

---

## Actions

When dwell **ends**, `ActionDispatcher` runs the cell’s actions **in document order**. Each action **finishes** before the next starts. `MouseMoveToGaze` / click-at-gaze finish after the cursor warps (and the click, if any). `Speak` finishes when the utterance ends. Other actions finish as soon as they run. Consecutive `ShowLayers` are applied together. A second dwell on the same cell cancels the rest of the list and releases mouse buttons that list pressed. `actionLoop` repeats until the cell is activated again. `<Phase>` children replace the single-shot list (first activation enters phase 0; leave commits that phase).

Action is generic: the specific thing to do is named as an **attribute** (on `<Action>`, or on the cell/zone when there is only one) or as a **child element**.

A cell or zone may have **one** action attribute (`send` and `shiftSend` may appear together). Multiple actions use child elements. User-facing write-up of every token and runtime path: [website/docs/reference/actions.md](../website/docs/reference/actions.md).

```xml
<Cell row="0" col="9" colSpan="10" send="1"/>
<Cell send="," shiftSend="?"/>
<Cell command="toggleLookToScroll"/>
<Cell openPage="uw_qwerty, true"/>

<Send value="a"/>
<MouseLeftClick/>
<MouseLeftClick value="double"/>
<MouseLeftClick value="toggle"/>
<MouseLeftClickAtGaze/>
<MouseLeftClickAtGaze value="0"/>
<MouseLeftClickAtGaze value="4"/>
<MouseMoveToGaze/>
<MouseMoveByDirection value="n"/>
<MouseMoveByDirection value="se,40"/>
<MouseMoveToPoint value="100,200"/>
<LeftDragFrom value="gaze"/>
<LeftDragFrom value="100,200"/>
<LeftDragFrom/>
<LeftDragTo value="gaze"/>
<LeftDragTo value="100,200"/>
<LeftDragTo/>
<Command value="toggleLookToScroll"/>
<OpenPage value="uw_qwerty, true"/>
<HostPage value="main_settings_host, main_settings_dwell"/>
<ShowLayers value="1,2"/>
<ClosePage/>
<CloseAllPages/>
<CloseOtherPages/>
<TogglePage value="example_assist"/>
<GoBack/>
<Speak value="Hello"/>
```

`<Action send="a"/>` is the same as `<Send value="a"/>`. Legacy `<Action id="Send" value="a"/>` still loads. `Click` / `Move` / `MoveAndClick` still load (old `left`/`gaze`/`up` values) but the names above are the ones to use.

| Name | `value` |
|------|---------|
| `Send` | `key[, Down\|Up[, durationMs]]` — tap if edge omitted; duration (ms) is a timed hold and is used only when Edge is omitted. A comma key is `send=","` (a leading comma is the key, not a separator). Named virtual-keys (`Enter`, `Tab`, `F1`…`F12`, arrows, modifiers, OEM) and US punctuation mapping: [website Actions — Send](../website/docs/reference/actions.md#send). With no `label` or `icon`, the key is the button face. `shiftSend` is a companion field on Send (`shiftSend="?"` next to `send=","`, or `shiftSend` on `<Send>`): the key and face while OS Shift is held. Letters and digits without `shiftSend` follow US QWERTY (and the live Shift slot). |
| `MouseLeftClick` / `MouseMiddleClick` / `MouseRightClick` | type: `default` / `double` / `down` / `up` / `toggle` (omit for a default click) |
| `MouseLeftClickAtGaze` / `MouseMiddleClickAtGaze` / `MouseRightClickAtGaze` | zoom: omit/`default` = Settings → Zoom; `0` = dwell-move, no magnify; `N` = N× zoom |
| `MouseMoveToGaze` | same zoom tokens as click-at-gaze |
| `MouseMoveByDirection` | `n`/`s`/`e`/`w`/`ne`/`nw`/`se`/`sw`[, amount px] — amount omitted uses the mouse-assist step |
| `MouseMoveToPoint` | `x,y` screen coords (dim tokens allowed) |
| `LeftDragFrom` | `gaze` (dwell-move, same as `mouseLeftDrag`); `[relative,]x,y` (warp like MouseMoveToPoint, then press); empty or unresolvable = current cursor |
| `LeftDragTo` | Gaze-place the press. `gaze` aims the end; `[relative,]x,y` or empty (cursor at fire) glides the drag visual and cursor to that end over 0.2 s, then releases |
| `Command` | builtin or mapping-profile name (`toggleLookToScroll`, `backspace`, `settings.dwell.fast`, `gamepad.a`, …). Exact builtin, then longest prefix, then `default.json`. Catalog: [website Commands](../website/docs/reference/commands.md) / [src/app/Commands.md](../src/app/Commands.md). |
| `OpenPage` | `targetId[, true]` — `true` saves a breadcrumb of the current page state |
| `HostPage` | `fragmentId` or `hostId, fragmentId` — set a `src` slot on the host (the source page, or the attached page that embeds the source). Two ids attach/reuse `hostId` and load `fragmentId` into its slot. Does not stack a second opaque page. |
| `TogglePage` | `targetId[, true]` — open if closed, close if this page is already attached |
| `ShowLayers` | `layer[, layer…]` — replace the source page's visible set (or the root if that page just closed). Not a Page nav action. |
| `ClosePage` | (none) — close the page that owns the cell. If that page is hosted in a `src` slot, the host board closes instead. |
| `CloseAllPages` | (none) — close every attached page; the master root stays. Also disables ComboMouse. |
| `CloseOtherPages` | (none) — close every attached page except the source page. Also disables ComboMouse. |
| `GoBack` | (none) — restore the last breadcrumb |
| `Speak` | TTS text (always Windows SAPI; not the composer / ElevenLabs path) |
| `AHK` | element body / CDATA — written to a temp `.ahk` and started with a local AutoHotkey install (v2 preferred; `#Requires AutoHotkey v1` selects v1). AutoHotkey is not bundled; set `GAZER_AHK` to an exe to override discovery. |
| `Run` | `kind,file[,persist][,key]` — spawn a **file** with local Python (`.py`) or AutoHotkey (`.ahk`). `persist` starts once (keyed by `key` or the file path) until Gazer quits. `args` is extra argv (`<Run value="…" args="…"/>`). Relative file is the page directory, then `%AppData%\Gazer`, then the app `resources` folder. Absolute paths must stay under those roots. `GAZER_PYTHON` overrides Python; scripts see `GAZER_EXE` and `GAZER_ACTION_PIPE`. |

`Command` may take `args` (`<Command value="…" args="…"/>`).

Builtins vs mapping fallthrough: [src/app/Commands.md](../src/app/Commands.md).

### Inbound (AHK / CLI)

The live process listens on a same-user named pipe `Gazer` (`\\.\pipe\Gazer` on Windows; override with `GAZER_ACTION_PIPE`). A second `Gazer.exe` with `--action` forwards a length-prefixed frame and waits for `ok`. If the host does not ACK (~1 s), that second process dumps, terminates the hung peer, and becomes the live instance. Payload is this same action language: attribute lines (`openPage=qwerty_main`, `command=toggleLookToScroll`, `showLayers=2`) or elements (`<OpenPage value="qwerty_main"/><ShowLayers value="2"/>`). Several `--action` flags run in order. `ping` is ACK-only (no dispatch).

Unlike a cell on Main (where `ShowLayers` would change Main), inbound `ShowLayers` after `OpenPage` in the same payload applies to the page that just opened.

```
Gazer.exe --action openPage=qwerty_main --action showLayers=2
Gazer.exe --action command=toggleLookToScroll
Gazer.exe --action "<Speak value=\"Hello\"/>"
Gazer.exe --action run=python,scripts/predict.py
```

AHK should `Run` that `--action` line (the pipe is Qt duplex; `FileOpen` write-only is unreliable). A second `Gazer.exe` with no `--action` sends `raise` (host to front). Empty pipe reads are ignored so a liveness probe is not a command.

### Composer capture

While `compose` is top, or the action’s source page is `compose` or a compose live board (`compose_voices_live`, `compose_history_live`, `compose_files_live`, `compose_item_edit_live`), `Send` and mapping/modifier commands never inject into the OS. Letters go into the internal phrase, into the file name when the file browser is on top, into the icon search while that keyboard is open, or into a guest field such as the View defaults search. While Shift is held, `shiftSend` is inserted when set; otherwise the US QWERTY glyph of `send` (letters uppercase). A one-shot Down Shift then releases (LockedDown stays), same as an OS Send tap, including after `command="space"`. `backspace` / `space` / `enter` edit the phrase, the file name, the icon search, or that guest field. Enter closes the icon search keyboard and the guest keyboard. Escape closes the guest keyboard and keeps its query. `enter` otherwise saves a name or speaks. `escape` stops speech, dismisses a file-browser Yes/No, closes the icon search keyboard, closes the icon tiles, or closes that page. `leftShift` / `rightShift` cycle OS Shift (`bind="mod.shift"`). `tab` is a no-op. During Settings import and export, and while a search keyboard is up (View defaults search, icon search, or a Speak voice, history, style, tag, or favorites search), that keyboard’s Edit key is Escape and its Actions key is Ctrl (`leftCtrl` cycles the modifier). `leftCtrl` reaches the modifier only while that face is on. The keyboard’s top edge meets the bottom of the file browser during import and export. `arrowLeft` / `arrowRight` / `home` / `end` move the phrase caret and the export file-name caret, and repeat on the rapid dwell sequence. Shift extends the selection: arrows by one character, Home and End to that end. Without Shift, arrows move one character and clear any selection. `qwerty_main` is unchanged. `qwerty_file` is that same OS keyboard. Speak and Settings Import and Export use the in-app browser, not that page. `compose.*` and `settings.speech.*` still run as builtins.

---

## Phases

`<Phase>` children replace that single-shot fire. Mixed leftover action attributes or children, and empty `<Phase/>`, are load errors.

1. The first dwell **activation** enters phase 0.
2. Each later activation advances to the next phase (last wraps to first).
3. After an activation, progress holds full through scan grace before the next step clocks — look-away does not start another fill.
4. Dwell progress **pauses** during blink grace.
5. The actions of the phase the cell is in run when dwell **ends** and blink grace expires (look away, or look at another cell). No activation before leave means no fire.

Each `<Phase>` takes the same action attribute or child actions as a cell.

```xml
<Cell id="chip_0" row="0" col="0">
  <Phase command="compose.moveStartOfWord.0"/>
  <Phase command="compose.selectWord.0"/>
  <Phase command="compose.moveEndOfWord.0"/>
</Cell>
```

That cycle puts the caret at the start of the word, then selects it, then moves to the end. Speak does not show this row. The last phase wraps back to the first.

---

## AutoHotkey

```xml
<Cell id="mid" row="0" col="0" icon="WindowMid" label="MID">
  <AHK><![CDATA[
  {
  try {
    Title := WinGetTitle("A")
    WinRestore Title
    WinMove -4, -4, 15/16*A_ScreenWidth+8, 0.73*(A_ScreenHeight-32), Title
  } catch {
  }
  }
  ]]></AHK>
</Cell>
```

AHK cells use **standard** dwell. Discovery: local AutoHotkey v2, unless the script starts with `#Requires AutoHotkey v1`, or `GAZER_AHK` points at an exe.

---

## Run (Python / AHK files)

Inline snippets stay `<AHK>`. `<Run>` starts a real file next to the page (or under `%AppData%\Gazer`).

```xml
<Cell id="predict" row="0" col="0" label="Predict">
  <Run value="python,scripts/predict.py,persist,predict"/>
</Cell>
<Cell id="snap" row="0" col="1" label="Snap" run="ahk,scripts/snap.ahk"/>
```

Python is not bundled (`python` / `python3` / `py -3` on PATH, or `GAZER_PYTHON`). The child working directory is the script folder. Talk back with `Gazer.exe --action …` (same inbound language as AHK). Do not `FileOpen` the named pipe write-only.

---

## Examples

### Minimal page

```xml
<Page id="tools" name="Tools">
  <Grid id="board" desktopMode="true" rows="1" columns="2"
        anchor="Top" offset="0,0" size="800,400" gap="12" margin="16">
    <Cell id="hello" row="0" col="0" label="Speak" speak="Hello"/>
    <Cell id="close" row="0" col="1" label="Close" closePage="true"/>
  </Grid>
</Page>
```

### Named styles, layers, and multiple actions

```xml
<Page id="main" master="true" name="Dock"
      background="#aa000000" blur="15" radius="16" thickness="0">
  <Style id="chip" background="#99000000" blur="15"
         radius="900,900,0,0" progressStyle="fillup"/>
  <Style id="drawer" background="#aa000000"/>

  <Zone id="mainChip" anchor="Bottom" offset="0,0" size="200,100"
        dwellOffset="0,300" dwellSize="300,200"
        style="chip" label="Main" icon="menu"
        suspendExempt="true" visibleWhen="!expanded" shell="true">
    <Command value="resumeDwell"/>
    <ShowLayers value="1,2"/>
  </Zone>

  <Grid id="drawer" desktopMode="false" rows="1" columns="3"
        anchor="Bottom" offset="0,0" size="600,150"
        style="drawer" gap="10" margin="10"
        layers="2" drawerMotion="true" autoClose="true" shell="true">
    <Cell id="open_keyboard" row="0" col="0"
          label="Keyboard" icon="keyboardKeys" openPage="qwerty_main"/>
    <Cell id="dismiss" row="0" col="1"
          label="Dismiss" icon="AlignBottom" showLayers="1"/>
    <Cell id="close_all" row="0" col="2" label="Close All" icon="CloseAll">
      <CloseAllPages/>
      <ShowLayers value="1,2"/>
    </Cell>
  </Grid>
</Page>
```

### Compact keyboard (letters + Shift)

```xml
<Page id="example_keyboard" name="Keyboard">
  <Grid id="board" desktopMode="true" rows="1" columns="5"
        anchor="Bottom" offset="0,0" size="640,120" gap="4" margin="4">
    <Button send="q"/>
    <Button send="w"/>
    <Button send="," shiftSend="?"/>
    <Button icon="KeyShift" bind="mod.shift" command="leftShift"/>
    <Button icon="keyBackspace" command="backspace"/>
  </Grid>
</Page>
```

### Mouse pad cells

```xml
<Cell id="nudge_up" row="0" col="1" icon="ArrowPointingToTop"
      label="Up" mouseMoveByDirection="n"/>
<Cell id="lclick" row="0" col="4" icon="mouseLeftClick"
      label="Left" mouseLeftClick=""/>
<Cell id="ldbl" row="0" col="3" label="L×2" mouseLeftClick="double"/>
<Cell id="ldownup" row="1" col="4" label="L Hold"
      activeState="mouse.leftHold" mouseLeftClick="toggle"/>
<Cell id="move_lclick" row="2" col="3" icon="mouseLeftClickAtGaze"
      label="Move+L" activeState="mouseLeftClickAtGaze"
      mouseLeftClickAtGaze=""/>
```

### Settings host

The drawer opens `resources/layouts/main_settings_host.xml`. Category tabs call `HostPage` with one id, which sets `src` on the body slot. Each `main_settings_*` board is also a full page on its own.

```xml
<Page id="main_settings_host" name="Settings" radius="16">
  <Grid id="board" desktopMode="true" rows="2" columns="2" anchor="Top" offset="0,0"
        size="clamp(1.8*A_ScreenHeight, 1080, A_ScreenWidth), A_ScreenHeight"
        rowHeights="96,*" columnWidths="248,*">
    <Cell id="host_title" row="0" col="0" label="Settings" role="label" textStyle="title"/>
    <SubGrid id="tabs" row="1" col="0" rows="9" columns="1">
      <Cell id="tab_dwell" row="0" col="0" label="Dwell" role="tab" hostPage="main_settings_dwell"/>
    </SubGrid>
    <SubGrid id="body" row="0" col="1" rowSpan="2" src="main_settings_dwell" grid="board"/>
  </Grid>
</Page>
```

Shipped boards to read next: `resources/layouts/main.xml`, `example_keyboard.xml`, `example_mouse.xml`, `example_gamepad.xml`, `compose.xml`.
