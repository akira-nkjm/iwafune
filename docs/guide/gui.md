# GUI guide

The GUI is a web application that `fune` serves from your project directory. It reads and writes the same files as the CLI, so you can edit in either and see the result in both. This page goes through it page by page, in the order of the navigation on the left. For each page you get what it shows, what you can edit and a typical task. The patterns that repeat on many pages are explained once, in a section before the pages.

Start it from inside a project:

```bash
fune gui            # prints and opens the launch URL
fune gui --no-open  # do not open the browser
```

To open the GUI in another browser or profile, use the URL printed in the terminal, including `?token=…`. The GUI exchanges the token for a session cookie and removes it from the address bar once the session is open (if the server could not be reached, the token stays so that a reload tries again). If you see “GUI session required”, open the URL printed by the running `fune gui` command.

The GUI has English and Japanese dictionaries. This guide uses the English labels; the Japanese edition uses the Japanese labels, and gives the English label in brackets for the sidebar items.

Contents:

- [The window](#the-window)
- [Patterns used on many pages](#patterns-used-on-many-pages)
- [Overview](#overview)
- [Design](#design): Components, Catalog, Layout, System diagram, Modes, Requirements
- [Subsystems](#subsystems)
- [Conditions](#conditions): Orbit, Ground stations, Analysis cases, Phases
- [Project](#project): Diagnostics, Settings, Units & definitions, Sources
- [Typical tasks and where to do them](#typical-tasks-and-where-to-do-them)

## The window

<!-- screenshot: / — the whole window: the sidebar with its sections on the left and the Overview page on the right -->
*The window: the sidebar and a page.*

The **sidebar** has the project name, a search box, the navigation and, at the bottom, the project's git branch and revision, the diagnostics counters, the "Change history" row, the language row and the appearance row. The navigation has five sections:

| Section | Pages |
|---|---|
| (top) | Overview |
| Design | Components, Catalog, Layout, System diagram, Modes, Requirements |
| Subsystems | One page per subsystem |
| Conditions | Orbit, Ground stations, Analysis cases, Phases |
| Project | Diagnostics, Settings, Units & definitions, Sources |

What you should see after `fune gui`: the Overview page, with the counts of parts, modes, nets and cases under the title.

- **Search.** Click the search box or press `Ctrl+K` (`⌘K` on a Mac). Type a few letters and choose a page, a part, a net or a mode to go there.
- **Narrow windows.** The list and detail panes keep a minimum width; when the window is narrower than both, the panes scroll sideways instead of collapsing.
- **Sidebar.** `Ctrl+B` (`⌘B`) opens and closes the sidebar. When it is closed, a narrow rail with icons remains.
- **Diagnostics counters** (errors and warnings, under the branch name). They are the same counts as `fune check`. Click them to open the Diagnostics page.
- **Change history.** The row opens a popover with the changes you made in this session (since the page was loaded), newest first. Each entry shows the command that makes the same edit, with a button to copy it. Undo and redo steps appear in it too. The header of the popover has **Undo** and **Redo** buttons, which do the same as `Ctrl+Z` and `Ctrl+Y` (see [Undo and redo](#undo-and-redo)).
- **Language.** The "Language" row switches between Japanese and English. The choice is remembered in your browser.
- **Appearance.** The "Appearance" row chooses "Follow the OS", "Light" or "Dark".

If the GUI cannot reach the server, a red "Cannot reach the server" box appears under the counters. Check that `fune gui` is still running.

## Patterns used on many pages

### Edit dialogs and the "same operation as a command" preview

An edit that needs more than one value opens a dialog: add a part, add a mode, add a requirement, rename something. A dialog is anchored near the top of the window. When it is taller than the window, it scrolls inside, and the buttons stay reachable. Press `Enter` to confirm; this works only while the dialog has no error, the same as pressing the confirm button, which is disabled until the input is valid.

Before you confirm, the dialog shows a box titled **Same operation as a command**. It holds:

- the `fune` command (or commands) that make the same edit, with a **Copy command** button;
- a line "Files changed:" that you can open to read the diff of each file, with the labels new, modified, deleted or renamed;
- warnings, and the reason if the edit would be refused.

The box keeps a fixed height from the moment the dialog opens (long output scrolls inside it), so the buttons below it stay where they are when the result arrives.

The preview comes from a dry run, so nothing is written until you press the confirm button. Use it to learn the CLI, or to copy a command into a script. If the edit would leave a field of an existing record out, for example when you replace a case, the preview says "Removed from <file>: <keys> (not in the new record)". If the design was changed elsewhere (the CLI, another tab) after the GUI last read it, the dialog reloads the design and checks again by itself, and the preview says "The design changed elsewhere. Reloading…" in the meantime. If it cannot recheck, the preview says so and shows a "Reload" button that reads the design and checks again.

Small edits do not use a dialog. Where a value is shown with a pencil on hover, click it, type, and press Enter to save, or Escape to cancel. A value is typed as text, with its unit (for example `1.2 kg`), and the service reads it exactly as `fune set` does ([value syntax](cli.md#value-syntax)). An error is shown under the field, and nothing is written.

When an edit is saved, a short message names the files that changed. If the design changed elsewhere in the meantime (a file edited, a CLI command run), the message says "The design changed elsewhere", the GUI reloads the latest design and you try again.

### Removing something that is still in use

You can remove a case, a phase, a mode, a configuration, a link, a ground station or a catalog item from its page. If something still refers to it, the removal is refused. The dialog preview then shows the reason as a message that lists what refers to it, for example "Analysis case hot_imaging cannot be removed: referred to by `default_case` in analysis/common.toml; `quantify.cases` of requirement(s) R_STORAGE. Change those first". Change those first, then remove. The CLI gives the same message ([Cases](cli.md#cases-phases-and-configurations)). A removal that goes through can be undone.

### Missing-input rows and their fix actions

When an analysis lacks inputs, the subsystem page lists them under **Missing inputs (n)**. Each row names the missing item and the reason. Where the tool knows how to fill it, the row has a link-like action:

| Action | What it opens |
|---|---|
| "Enter value" | A dialog to type the value. If the part uses a catalog item, you choose where to write it: "Override on this part", or the catalog item (which applies to every part that uses it) |
| "Set on a part" | Choose a part and type the value; it is saved as an override on that part |
| "Assign an existing part" | Choose a part that should take a role; its kind changes to one with the role |
| "Add a part" | The Add component dialog, pre-set for the missing kind |
| "Pick a part", "Pick a catalog item", "Pick a link", "Pick a configuration", "Pick a maneuver" | A list of the choices in your design |
| "Add a mode", "Add a maneuver", "Add a ground station", "Add a comm link", "Add an analysis case" | The same dialog as the Add button of that page |

They are the same fixes that `fune analyze` prints as commands ([tutorial, step 11](first-satellite.md#11-run-an-analysis-and-fix-the-missing-inputs)). Every dialog shows the command preview. Missing inputs also appear in the Overview budgets and on the Requirements page ("Inputs are missing").

<!-- screenshot: /systems/power as missing-inputs — the Missing inputs list of an analysis with the "Enter value" and "Add a part" actions visible -->
*A list of missing inputs with fix actions.*

### The case selector

Every subsystem page has a selector at the top right with the label "Analysis case". Its first entry means "Automatic (default where needed)": analyses that need a case use the default case, and the others look at all modes. When the default case decides, the entry says "Default for analyses requiring a condition: <case>". Choose a case to run every analysis of the page for it. The **Recompute** button next to it runs the analyses again.

The choice is kept in the page address (`?case=<ID>`), so you can share a link. If a link names a case that no longer exists (you removed or renamed it, or you undid its creation), the page shows the default selection and a notice: "Analysis case <ID> no longer exists; showing the default selection."

### The configuration selector

The Layout page has a selector labelled "Placement configuration", with "Base" as the first entry. It chooses which configuration of the part poses you see and edit (see [Concepts](concepts.md#configurations)). When you move a part with a configuration chosen, the pose is written to that configuration only. "Manage configurations" adds, edits, renames and removes configurations. The choice is kept in the address (`?configuration=<ID>`).

### Undo and redo

`Ctrl+Z` (`⌘Z`) undoes the last edit, and `Ctrl+Y` (`⇧⌘Z`) redoes it. Both work anywhere in the window, except in a text field, where they undo the typing. You can also press the **Undo** and **Redo** buttons in the header of the "Change history" popover in the sidebar, or the buttons in the toolbar of the System diagram page.

The history is the one `fune undo` and `fune redo` use, so you can undo a CLI edit from the GUI and the other way round. The list in the popover shows what was done in this browser tab; it starts empty when you reload the page, while the undo history itself is kept in the project (`.fune/history.jsonl`). An undo is refused if the files changed some other way since the edit.

### Tables and trees

Table headers sort: click once for ascending, again for descending, a third time for the standard order of the table. A table that already opens sorted by a column shows an arrow on that header, and the first click there gives descending. Trees have "Expand all" and "Collapse all". Search boxes filter what you see; they do not change the design.

### The 3D view

The Layout page and the "Thermal image" tab of the Thermal page show the satellite in 3D.

| To | Do |
|---|---|
| Orbit (rotate) | Drag with the left mouse button, or one finger. You can roll about any axis, upside down too |
| Pan | Mouse: middle or right button drag, or Shift and left drag. Trackpad: two-finger scroll |
| Zoom | Mouse wheel (with or without Ctrl or ⌘), or pinch on a trackpad. It zooms about the pointer. A mouse that scrolls in very small steps can be read as a trackpad and pan instead; hold Ctrl or ⌘ to zoom with it. The zoom-out and zoom-in buttons at the top right zoom about the centre |
| Look from a direction | Click a face, an edge or a corner of the **view cube** at the bottom right. The view moves to the nearest upright view, with no tilt. A corner gives a Y-shaped view along the diagonal of the cube |
| Roll the view | The two curved arrows beside the view cube (counter-clockwise and clockwise) turn the picture about the viewing line: by 120° when you look from a corner, otherwise by 90° |
| Reset | The **Home** button (a house) at the top right resets the camera and the direction |
| Help | The question-mark button at the top right lists these controls |

<!-- screenshot: /design/layout as view-controls — the 3D view with the view cube and the two roll arrows at the bottom right and the zoom, Home and help buttons at the top right -->
*The 3D view controls.*

### The 2D diagram view

The System diagram page uses the same ideas in 2D. With a mouse, the wheel moves the view up and down, Shift and the wheel move it left and right, and Ctrl (⌘ on a Mac) and the wheel zoom about the pointer. On a trackpad, a two-finger scroll pans and a pinch zooms. Dragging the background or the middle button also pans. The keys `+`, `-`, `0` (fit to view), `1` (100 %) and `F` (zoom to the selected item) work when no text field has focus.

## Overview

**What it shows.** The Overview page is the dashboard of the project. The subtitle gives the name and the counts of parts, modes, nets and cases.

- **KPI cards.** Headline numbers from the analyses, such as "Mass margin". Each card has a value, a fill bar, a verdict colour and a line of related numbers. Click a card to open the subsystem page behind it. A card that has nothing to show for your design does not appear.
- **Conditions.** A second row of cards for the orbit and environment.
- **Budget panels**: one per budget kind (mass, power, data). A panel has the budget title, the mode or case, the margin, the limit and the system margin, a row per subsystem with a fill bar and the value with growth over the allocation, and the total. A row with no allocation has no verdict, and its bar has a neutral colour. In the mass budget, "Dry" and "Wet" totals and the propellant row appear when the design has a propulsion system. "Limit from requirement R_… (edit it there)" says where the limit lives. The data panel shows stored volume and the retention period. The mass panel shows the harness as a separate row: the harness allowance or the mass of the recorded harnesses, whichever is larger. It also lists the harnesses whose mass is not known. Rows of parts that have no value are listed as not counted. Missing inputs of a budget are listed too.
- **Diagnostics.** The counts of errors, warnings and info, with "See all".

**What you can edit.** Nothing on this page. Cards and rows are links to the page where you can edit.

**Typical task.** After an edit, come back here to see whether a budget turned red.

<!-- screenshot: / as budgets — Overview with KPI cards and the mass and power budget panels -->
*The Overview page.*

## Design

### Components

**What it shows.** Components lists the parts. It has three tabs:

- **Overview**: cards grouped by subsystem, group and assembly.
- **Tree**: the product tree, with the directory structure of `parts/`.
- **Table**: one row per part with ID, system, kind, catalog item, quantity, mass, power by state, unset attributes and diagnostics. It sorts; the standard order is by system, in the same order as the system filter.

Use "Search parts" (ID, kind or catalog item) and the system filter to narrow the list. Select a part to open its detail, which shows everything about it across subsystems:

| Section | What it shows and lets you edit |
|---|---|
| Basics | Kind, catalog item, the selected candidate among "Trade candidates", quantity, redundancy, maturity, system and location |
| Attribute tables | One table per subsystem (Mass, AOCS, Power, Thermal, …) with each value, where it comes from (catalog, override, source), and the reset button that removes an override and brings back the catalog value (or the default of the kind for a part without a catalog entry). Click a value to edit it. Like `fune set`, an edit replaces the whole record of the value, so the source, location and note of the old value are dropped (for nozzles, those of the whole table). **Add parameter** adds an attribute, with source, location in the source and note |
| Placement | "Mounted on", "Mounting part", "Mount point", the offset and the orientation (angles about X, Y, Z), the derived body-frame pose, and pose overrides by configuration |
| Joint | The one-axis joint of the part: the law (Sun tracking or Fixed), the axis in the part's own frame, the tracked direction or the fixed angle, the range, and the drive rate limit if there is one. A part without a joint says so and offers **Add joint**; a part with one offers **Edit** and **Remove**. The dialog takes the same text as `fune part joint` (axis `0 1 0`, angle `30 deg`, range `-180 .. 180 deg`, drive rate limit `1 deg/s`), shows the same command before you confirm, and shows the tracked direction or the fixed angle depending on the chosen law. The drive rate limit can be entered with any law; it has no effect on a fixed angle. A law that a configuration or a mode gives the joint is listed after the part's own; write it with `fune part joint <ID> --configuration …` or `--mode …`. Power analyses account for the joint in solar incidence and part shadows |
| Connections | The ports and the net each one is on |
| State per mode | The state of the part in each mode, with a link to the mode table |
| Harnesses | The cable segments that touch the part |

Thermal external heat follows the joint. Thermal image playback displays parts in their written pose.

**What you can edit.** Values (click them), placement, the joint, and the parts themselves. **Add** opens the Add component dialog: choose a system or assembly, then "From catalog" (search the catalog and pick an item) or "Kind only", and give an ID. The menu of a part has "Rename", "Group…" and "Delete". "Group…" refuses an ID that is already a part (the server refuses it as well, with the same message as `fune part mv`), and refuses a new group under an assembly (an existing group under it is fine; the preview gives the reason for the latter). Rename rewrites every reference in one step.

**Typical task.** Add a part from the catalog, then set its mass override: Add, choose the item, give an ID, confirm; then open the part and click the mass value.

<!-- screenshot: /design/components/CAM — the detail of the camera part with the attribute tables and the Placement section -->
*The detail of a part.*

### Catalog

**What it shows.** Catalog lists the catalog items of every catalog: your own (`local/…`) and shared ones. Tabs "Tree" and "Table". Filters: catalog, kind and a search box. "Group by" arranges the tree by catalog, manufacturer, kind, maturity, tag or subsystem. Select an item to see "Basics" (name, English name, manufacturer, part number, maturity, tags, datasheet), "Values", "Ports", "States" and the list "Used by" (the parts that use it).

**What you can edit.** Values, and rename or delete the item (deleting is refused while a part uses it). "Add a value" below the values adds an attribute: a quantity, a vector, nozzles, a choice, a part reference or free text (attributes that cannot be typed, such as curves, are not offered). A vector or nozzles that the item already has are edited in their own row instead. A state-dependent attribute takes a state; an item without states takes a value that applies throughout. "Add to design" makes a part from it. **New catalog item** creates one, optionally copying the values of an existing part. Items of a shared catalog are read-only: "To change a value, open a PR on the shared repository or override it on the part." The **Shared catalogs** button opens a dialog that lists each shared catalog with its state:

- **Fetch** downloads the commits recorded in `catalog.lock`. It is the same as `fune catalog fetch`.
- **Update** moves the record to the latest commit and shows the items that were added, removed or changed.
- When Fetch or Update could not compare with the previous version (the cache had no readable copy of it), the dialog says so instead of listing item changes.
- **Add shared catalog** asks for a name, a git URL and a revision. It adds the entry to `fune.toml`; press Fetch afterwards. Fetch stays available after every shared catalog is removed, so you can tidy the record in `catalog.lock`.

After a fetch or an update, commit `catalog.lock`. Only one catalog dialog is shown at a time. A git timeout reports which command exceeded the limit during Fetch or Update.

**Typical task.** Describe a new component once: New catalog item, then fill the values with their sources, then use "Add to design".

### Layout

**What it shows.** Layout is the 3D editor of the placement. The header says how many parts are placed and how many are not. A checkered ball marks the centre of mass.

- **Parts tree** (left): the product tree. Use the eye buttons to hide or show a part, and "Show only <part>" to isolate one.
- **The scene**: select a box by clicking it. The tool "Operation" chooses "Move" or "Rotate" handles in the scene; "Snap" rounds the movement; "Structure opacity" makes the structure transparent so you can see inside.
- **Helpers**: toggles for "FoV" (field-of-view cones), "Plume" (thruster plume cones, one per nozzle), "Origin axes", "Grid", "View cube", "Sun" and "Wireframe". "Shape files" appears when a part has a [shape file](../model.md): turn it off to see the boxes that the analyses use.
- **Axes, normals, boresights**: coloured lines show spin axes, magnetorquer axes, normals, boresights and thrust directions.
- **Where a cone starts**: a cone opens from the point where its axis leaves the part's box. To start it elsewhere, set "Cone apex" (`cone_apex`) of the part on the Components page, for example `0 0 50 mm`. A thruster with several nozzles takes a row per nozzle in "Nozzles" (`nozzles`). A nozzle starts at its own position if it has one, else at the cone apex of the part, else where its axis leaves the box; so changing the cone apex does not move a nozzle that has a position. The cone clearance analysis uses the same apex, axis and half angle, with these exceptions. A cone wider than 80° (half angle) is drawn at 80°, because a flatter one cannot be read; the analysis uses the written angle. The analysis does not judge a half angle of 90° or more: such a plume is not drawn, and such a field of view is drawn but not judged. The analysis judges the `fov_half_angle` of star trackers, sun sensors and cameras only: a field of view from an attribute of your own (one with `fov_axis`), or from `fov_half_angle` on a part of another kind such as an antenna, is drawn but not judged.
- **Findings**: "Show analysis findings as colours" paints overlaps and plume or field-of-view hits found by the structure analyses. The list "Findings" names them and lets you select the part. A part with no size is drawn as a diamond marker. A part with `shape` set to `cylinder` or `sphere` is drawn as that shape inside its `size` box (the box stays the bounding box for the other analyses).
- **Placement configuration** (top): see the configuration selector above. The view controls are in [The 3D view](#the-3d-view).

**What you can edit.** The panel "Placement of <ID>" lets you change the mount, the position and the orientation numerically. You can also drag a part with the move or rotate handles. With a configuration chosen, the change goes to that configuration.

**Typical task.** Place a new part. Add it in Components, then select its box in Layout and set "Mounted on", the mount point and the offset.

### System diagram

**What it shows.** System diagram draws the parts as cards and the nets as lines: power and signal connections, with the power systems coloured by rail (battery, solar array, unregulated bus, regulated rails). Data lines are blue and RF lines are dashed violet; no power system uses a colour close to the data blue. Groups of parts are drawn as containers.

- **Toolbar.** "Visible subsystems" hides subsystems (the structure is hidden by default). "Layers" turns "Power", "Signal" and "GND" on and off. "Group identical" shows sibling parts with the same catalog item and connections as one card "×N". A long part name wraps inside its card (the heading of an assembly, and a card whose saved height is too low for it, does not wrap); a name that still does not fit ends in "…", and pointing at it shows the whole name.
- **Folding.** The arrow button in the heading of a nested group or an assembly folds it into one card with its name and the number of parts inside; the arrow on that card opens it again. Subsystem frames do not fold. Lines to the parts inside end at one port per net on the folded card. The ports of the assembly itself keep their names, and you can still connect them by dragging. The net ports for the parts inside do not take connections: open the card to connect those parts. If the assembly and a part inside are on the same net, they share the port of the assembly. This browser remembers what is folded for each project; it is not saved in the design.
- **Details** panel: select a card or a line to see its details. A net has "Rail voltage", "Regulation", "Current limit", "Protocol", "Remarks" and the list of its ports, with "Disconnect" and "Delete".
- **Zoom** buttons and keys, an overview map, and the **Undo** and **Redo** buttons.

**What you can edit.** Positions, routes and connections. Drag a card or a group to move it. A folded card can be dragged within its frame. It shares its position with the opened group or assembly, whose top left corner appears where you put the card, with its size unchanged. Folding and opening without a move puts everything back where it was, even if the smaller frame had to show the card somewhere else. If it then overlaps its neighbours, drag it again or press "Reset positions". Drag from a port to another port to connect them: if one of them is on a net, the other joins that net; if neither is, a dialog creates a net; if both are already on nets, the connection is refused (also when one end is the branch point of a net). To move a port to another net in one step, use `fune net connect <PART.PORT> <NET>`. Ports without a line are gathered in a "+N" mark at the corner of the card. Press the mark to list their names, and drag from a name to start a connection. Connections of the same kind between the same cards (signals with the same protocol, or power of the same power system) are merged into a line marked "×N" (the mark is left out if there is no free space beside the line). The names of all its ports are written at the end of the line. A port has no dot if all of its lines are merged into the line of another port. When "Visible subsystems" or "Layers" hides the line, such a port gets its dot back. While you drag a connection from another card, the ports without a dot and the ports without a line show their dots on the edge of the card, so you can drop on them; the name of the nearest one appears. Drag the end of a line to attach it elsewhere on the card edge. Drag a line segment to route it by hand; double-click a segment to add a bend, and a bend to remove it. "Reset positions" returns moved cards to the automatic layout and keeps hand-drawn wires. "Reset positions and wires" clears both.

**Typical task.** Connect a new part to a power rail: drag from its power port to the port of the rail.

<!-- screenshot: /design/diagram — the system diagram with the toolbar, power-coloured lines and the Details panel -->
*The System diagram.*

### Modes

**What it shows.** Modes is the mode table. Each column is a mode, each row a part. The title row of the matrix reads "Component × mode". Switch between "Sunlit" and "Eclipse" in "Lighting period" to see the eclipse override of the states. Power levels per unit, the total power with growth margin, the "Available" power and the "Margin (after system reserve)" appear below the matrix. A panel lists the named mode sequences that the energy balance repeats; "Use for analyses" selects one.

**What you can edit.**

- **Switch a state.** Click a cell to switch the part on and off. Right-click it, or press `D`, to choose another state and the duty (the fraction of each orbit spent in the other states, from 0 to 1). The legend is "● On", "◐ Duty", "— Off".
- **Folding.** Click the heading of a subsystem to fold its parts, and click it again to open them. The folded row shows how many of the parts are on in each mode (a part with a duty counts as on), and a yellow frame marks a mode with unsaved changes inside. The totals still include the folded parts. The Modes tabs of the subsystem pages fold in the same way. This browser remembers what is folded for each table and project; it is not saved in the design.
- **Mode columns.** "Add mode" creates a mode (it can copy another one). The menu of a column renames, deletes and moves it left or right. Rename is unavailable while the mode has unsaved edits in the table: save or discard them first. A mode can have a "Maximum duration" and a "Timing" for the longest-duration evaluation.
- **Saving.** Changes to cells are collected as a draft. The bar at the bottom says "Save the mode table (n cells)" and shows the same command preview as a dialog. Totals and margins already include the draft ("not saved yet"). Press save to write it, or discard it.

**Typical task.** Put the camera in standby during the downlink: right-click its cell in the DOWNLINK column, choose the state, save.

### Requirements

**What it shows.** Requirements has three tabs:

- **Compliance**: one row per requirement with the requirement text, the constraint, the cases, the "Verified by" analysis or budget, the result and the verdict. At the top, counts: "Requirements", "Met", "Warning", "Violated" and "Not verified". A row that is not verified says why: "No analysis check or budget is linked", "Inputs are missing", "The analysis failed", and so on. A verified row can also carry a note below its result, such as an allocation row that could not be read while the requirement's limit was still compared.
- **Requirements**: the list, with "Add requirement", "Edit" and "Remove".
- **Graph**: sources, requirements (parents on the left, children to the right) and the analyses or budgets that verify them, joined by lines. A requirement shows its verdict. Click a node to highlight what it depends on and what depends on it; double-click a requirement to edit it. Parent links are the "Parent requirements" field of the dialog (`derives_from`), or drag from a parent to a child in the graph to link them. Select a link and press Delete to remove it. A link that would make a cycle is refused.

**What you can edit.** Requirements. The dialog takes a short name, the statement (and an English statement), the dimension of the constrained quantity, the source, the direction of the constraint and the value, the cases it must hold in, and either a verifying analysis with its check key or a verifying budget. Typed quantities are read exactly as in `fune requirement add`.

**Typical task.** Add a mass limit: Add requirement, quantity Mass, "at most", the value, verifying budget "mass". The mass budget on the Overview page then shows that limit.

## Subsystems

**What it shows.** There is one page per subsystem: Power, Communication, Thermal, AOCS, C&DH, Propulsion, Structure and Payload (the Payload has no analyses yet). The names follow your project's vocabulary. A subsystem page has the case selector and the **Recompute** button at the top right, and tabs below. Which tabs a page has depends on the subsystem:

| Tab | Where | What it shows |
|---|---|---|
| Overview | All | A table "Analyses", one row per analysis: its kind, the main results, the verdict and the number of missing inputs. Click a row to open all its KPIs, a chart, the verdict texts and the missing inputs. On the Thermal page the Overview shows the chart of node temperatures and ranges instead (storage, operating and performance bands, steady-state dots and transient bars) |
| Maneuvers | Propulsion | The maneuvers in execution order, with Add, Edit and Remove. See below |
| Thermal image | Thermal | Parts coloured by the temperature of their node in 3D, with a source choice (worst across all cases, a steady case, or a transient at a chosen time), playback and a colour scale. An orbit diagram shows the Sun side |
| Couplings and surfaces | Thermal | The conduction and radiation couplings between nodes, the outer-surface coatings and the coatings table. Typing a value writes an override. The effect on node temperatures is shown before you save (if the analysis gives no result, for example because an input is missing, it says that the temperatures cannot be compared) |
| Analysis results | Thermal | One card per analysis with its verdicts, values and tables (the other subsystems show these in the Overview) |
| Modes | Power, C&DH, Thermal, AOCS | The per-mode values of the subsystem, sunlit and eclipse (the GUI's mode view; `fune mode view <system>`). Power also shows "Where sunlit power goes" and eclipse power from the battery. Energy-balance checks that apply across modes appear in **Power balance checks**. AOCS shows the attitude law of each mode (its kind, the body it points at, the axes and the secondary reference are chosen from lists in the edit popover) and the devices. When the phase of the selected case overrides the law of a mode, the card names the phase instead of offering the edit popover: edit it in the phase's overrides |
| Time series | All | Graphs of the time-series analyses. They appear when such an analysis has run. Graphs along the orbit (power, temperature, disturbance torque and momentum, sensor angles) shade the eclipses: penumbra light, umbra dark. When a second body also casts a shadow, such as the Earth on a Moon orbit or the Moon on an Earth orbit, its shadow has another color and the legend names both bodies |
| Settings | All | The settings of the subsystem, with the file they are in. Values are editable in place. Below the table, a collapsible block per analysis shows the input that was passed to it |

Open **View data** to see the analysis tables in the order defined by their output types. Use the disclosure button in a row to open its nested breakdown. The number and unit of a displayed quantity stay on the same line.

Each analysis is described in the [analysis pages](../analyses/index.md).

**What you can edit.** Settings in place, and the fixes for missing inputs (see above). Two pages have more:

- The **Communication** page has an "Add a link" button and a list "Comm links". Add a link asks for a direction, a transceiver part and a band that a ground station has a performance for. Each link in the list has an edit and a remove button. Editing can rename the link: the downlink choice and the requirement checks that name it are rewritten. Removing is refused while a requirement check names the link. The band picker shows display names alongside their IDs. Edit the band name at `analysis.comm.band.<ID>.label` in the Settings tab, which also holds losses and modulation. In the add or edit dialog, enter a **Data rate** with units, such as `64 kbit/s`. Save the field blank to use the transceiver’s rate.
- The **Structure** page lists "Geometry findings": box overlaps and parts in a cone, including those that occur only at some angle of a joint's range (the check text names the joint and the angles). You can "Acknowledge" a finding with a reason, which stops it being a warning but keeps it in the list, and "Withdraw" the acknowledgement.

**Typical task.** Fill the missing inputs of the energy balance on the Power page, using the row actions, until the row shows a verdict. The [tutorial](first-satellite.md#11-run-an-analysis-and-fix-the-missing-inputs) does the same with the CLI.

<!-- screenshot: /systems/power — the Power page with the case selector, the Recompute button, the tabs and the Analyses table -->
*A subsystem page.*

<!-- screenshot: /systems/thermal/heat — the Thermal image tab: parts coloured by temperature in 3D, with the temperature source and the colour scale -->
*The Thermal image tab.*

### Maneuvers (Propulsion)

The Maneuvers tab lists each maneuver with its category, method, thruster and target. Hover over its ID for the file location. **Add a maneuver** opens a dialog with the same fields as `fune maneuver add`. Maneuvers keep an order: removing one re-links the next to the one before it. A written delta-v allowance applies to impulsive and low-thrust maneuvers. Choosing it with finite burn or numerical propagation produces an analysis error.

## Conditions

### Orbit

**What it shows.** Two tabs. **Overview** (the default) holds the orbit and launch settings under `conditions/` as a table, and the analyses that depend on the orbit:

- **Beta angle and eclipse seasons**: a chart over the year. For an orbit about the Earth or the Moon, a list of the eclipses by the other of the two with their start, length, time in its shadow and in its umbra, and the bodies that cast the shadow.
- **Altitude history**: the decay of the orbit by drag, with presets for solar activity and, if the space-weather table is fetched, dated values. If the table is missing, the page says to fetch it in Settings.
- The orbit and radiation analyses (trapped particle flux and fluence, dose).

<!-- screenshot: /conditions/orbit/viewer — the Viewer tab: the phase list, the Earth in 3D with its coastlines and the orbits of the phases, the readout and the time slider -->
*The Viewer tab.*

**Viewer** draws the orbit of each phase for the central body (the Earth, or a Moon or planet orbit) from the same samples as `fune orbit view`. The drawing takes the space that the window leaves, so the drawing and the time control stay in view together; the phase list and the readout scroll on their own. In a narrow window the drawing takes the whole width, and the **Phases** button opens the list and the readout over it; choosing a phase, the close button or Escape closes them. In a small window the page scrolls instead. The parts of the page:

- **Phase list.** Each phase has a row: its colour, its name, a switch (draw it or not), and its altitude range, period and duration in columns, so the phases can be compared. The kind of the orbit is in the header of the list when it is the same for all phases, and in each row otherwise. Click the row of a phase that can be drawn, anywhere but on its switch or on a link or button in it, to move the time of that phase. For a phase that takes its orbit from a maneuver (a transfer), the list names that maneuver with its delta-v, as the Maneuvers analysis computes it (a maneuver without a date cannot be a mark in the drawing). Maneuvers without a date that no phase takes its orbit from are listed separately, as **Maneuvers without a date**, with their delta-v. A phase whose orbit cannot be built (or sampled) has no switch and says why, with the usual missing-input list and its fix links. A phase whose samples were taken but that still has missing inputs is drawn, and its row shows that list. The phases are grouped by central body, and the drawing shows the central body of the phase you chose: choose a phase about the Sun, say, and the drawing changes to the heliocentric view. Only the phases about the central body shown have the switch.
- **Frame and drawing.** Choose the frame (**Inertial**, a frame that turns with two bodies such as **Sun–Earth fixed**, or **Ground track**) and, except for the ground track, **Plane** or **3D**. **Show in the drawing** opens a menu of what the drawing shows: the stations and their visibility, the visibility footprint, the orbit of the Moon and the legend, as far as they apply to the frame. The menu stays open while you choose.
- **Selected phase and the others.** The phase whose time you move is drawn in full, and the other phases are thin and pale. A plane or a 3D view is fitted to that phase; the heliocentric frame also keeps the planet orbits in view. When several phases are drawn, choose **All** on the plane or the 3D view to fit every one of them. The home button returns to the fitted drawing. The ground track always shows the whole map, so it has neither **All** nor the home button.
- **Inertial, 3D.** The central body as a sphere with a latitude and longitude grid and a faint equatorial plane, the orbit of each drawn phase, the eclipses as thick bands on the orbit (the umbra darker than the penumbra), the Sun direction at the time you chose (dimmed while the satellite is in the umbra) and the satellite. The view turns, moves and zooms like the placement page (drag, wheel, buttons). Instead of the view cube, the 3D drawings show the axes of the frame, named by what they point to: +x to the vernal equinox and +z to the Earth's north pole here (also about the Moon or a planet), the directions of the Sun, the Moon or the Earth and of the orbital motion in a rotating frame, and the north of the ecliptic about the Sun. Click the end of an axis to look from that side. The north of a rotating frame is the north of its orbital plane, not the Earth's north pole; hover over the end of an axis to read what it is. The Earth grid and coastlines rotate with the slider, and so do the ground stations when they are shown; a line then connects each visible station to the spacecraft.
- **Inertial, plane.** The same orbits projected on the x–y plane of the J2000 mean equator frame (+x points to the vernal equinox), with an arrow toward the Sun. Both axes have the same scale; the tick labels are distances formatted by the server.
- **Ground track.** A longitude and latitude map with a graticule, the track of each drawn phase, the eclipses on the track and the sub-satellite point. When the stations are shown (Earth only), the map also has the ground stations with their names and dashed station visibility intervals, and the legend identifies the stations by colour. The coastlines of the Earth are a coarse outline for orientation (Natural Earth, 1:110 million).
- **Stations and footprints.** For Earth orbits of a design with ground stations, the **3D** drawing of the inertial frame and the ground track can show the stations; the plane and the rotating frames do not show them, and their menu does not list these choices. **Stations and visibility** is on from the start and shows the stations and the contact geometry. Turn on **Visibility footprint** to draw the outline on the sphere or ground-track map for each distinct station minimum elevation. The footprint approximates the ground as a sphere. The pass search uses station positions, altitudes and elevation thresholds.
- **Rotating frames.** A frame that turns with two bodies is offered when the API says it makes sense for the central body. The direction from one body to the other stays fixed. In **Sun–Earth fixed** (the origin is the Earth) the Sun lies on the −x axis, +x points away from the Sun, z is along the orbital angular momentum of the pair and the x–y plane is the orbital plane. **Earth–Moon fixed** has the Earth at the origin and +x pointing to the Moon (for an orbit about the Moon the origin is the Moon and the Earth is on −x). A trajectory that swings by the Moon, loops out to a million kilometres and back, or sits near a libration point can be read in these frames, because the Moon, the Sun and the Earth stay on the axes. Choose **Plane** for the trajectory projected on the orbital plane (both axes have the same scale; the tick labels are distances formatted by the server) or **3D** for the same frame on the 3D scene. Either draws the origin body, the direction of the other body of the pair (on the plane a marker, or an arrow toward the edge when the body is outside the window; in 3D always an arrow, and the body itself is not drawn), the dashed orbit of a companion of the origin when you turn it on in the menu (the Moon in the Sun–Earth frame; it is one revolution of the companion, starting at the first epoch shown, so a long span does not pile many revolutions into a band), the trajectory of each drawn phase with its eclipses, that companion where it is at the chosen time, the marks of dated transfers and the satellite at the chosen time. The bodies and the marks carry their names. In **3D** of **Sun–Earth fixed** the Moon is far outside the first view of a low orbit; zoom out to see it, or show its orbit, which also widens the drawing to it. **Earth–Moon fixed** has no orbit of the Moon in the menu, because the Moon is a body of the pair. Drag the plane to pan it, zoom about the pointer with a pinch or Ctrl / ⌘ + wheel, scroll to pan, or use the zoom buttons; the home button returns to the fitted window. The other planes work the same way. A periodic orbit is drawn for one period only, and the page says so: its repeats do not overlap in a rotating frame, so the views are most useful for one-off trajectories (a state vector, a transfer, a libration orbit) and long spans. The frames are not offered for an orbit about the Sun. `fune orbit view` lists them.
- **Heliocentric.** A central body of the Sun (a dated transfer to another planet, with or without swing-bys) has this frame instead of the inertial frame and the ground track. The origin is the Sun and the axes are the J2000 mean ecliptic frame. Choose **Plane** for the trajectories projected on the ecliptic plane (both axes have the same scale; the tick labels are distances formatted by the server) or **3D** for the same coordinates on the 3D scene. Either draws the Sun at the origin, the dashed orbit of each planet within reach of the trajectory, each planet where it is at the chosen time, the trajectory of each drawn phase, the departure, flyby and arrival marks (named with the maneuver and the body), the spacecraft at the chosen time and the line of sight from the spacecraft to the Earth. The line turns to red dashes while the Sun hides the centre of the Earth, and the readout says whether the Earth is clear or hidden. The readout shows the range of the distance from the Sun over the phase. The Sun and the planets are not drawn to scale. The plane shares its drawing, and its panning and zooming, with the rotating-frame plane.
- **Time.** The slider covers the phase whose name you chose (one revolution for a periodic orbit, which repeats through the phase; the whole span for a one-off orbit). **Play** advances it. The speed is a multiple of real time (×1 is real time), with the time that passes in one second beside it. It starts at the choice closest to one revolution in 25 seconds (or the whole span, for an orbit of less than one revolution). For a one-off orbit of many revolutions, two buttons move the time back or forward by one revolution, to the same part of the neighbouring revolution. For such an orbit **Drawn span** chooses how much of the trajectory is drawn strongly around the chosen time: the whole span, 5 revolutions, 1 revolution or 30 days. An orbit of more than 20 revolutions starts with 5 revolutions. The rest of the trajectory stays thin and pale, without its eclipses, and the scale of the drawing does not change. The strip of the slider shows the span drawn and the eclipses. When a second body also casts a shadow on the orbit, such as the Earth on a Moon orbit, its shadow has another color in the drawing and in this strip, the legend names both bodies, and the readout names the body of each shadow the spacecraft is in. Playback never starts by itself, also when the system asks for reduced motion. The readout, in the same column as the phase list, shows the phase, the time elapsed since its start, the revolution (of an orbit with many) and the altitude (not about the Sun), the phase start, the nearest sample date (UTC), whether the time is in an eclipse, and which ground stations can see the spacecraft at the selected time. Far phases also show the nearest sample’s Sun and Earth distances and the one-way light time from Earth. Positions between the samples are interpolated linearly for drawing only. For an orbit of so many revolutions that its samples must be further apart than usual, a note for each such phase drawn gives the angle between them.

A link on the Overview tab leads to the visibility of the orbit from each ground station, which is on the Ground stations page.

**What you can edit.**

- "Create this case" turns the longest-eclipse date or the minimum-beta date into an analysis case (it asks for a case ID and an optional mode).
- Orbit values are edited in the settings table, in place.

### Ground stations

**What it shows.** The ground stations of `conditions/ground/` as one table each, and the **Visibility per ground station** table with the display name of the Ground station visibility analysis (the analysis card uses the same name).

**What you can edit.**

- **Add ground station** asks for an ID, a latitude and a longitude with units, and optionally the altitude and the minimum elevation. A latitude outside -90 to 90 deg, or a minimum elevation outside 0 to 90 deg, is refused. Each station can be renamed or removed; removal is refused while the communication analysis lists it. Per-band performance is written in the settings.

**Typical task.** Add the ground station that you will use for the link budget, then check its visibility.

### Analysis cases

**What it shows.** Analysis cases lists the cases of `cases/` with name, description, modes, phase, start time and file. In each row, two icon buttons rename and remove the case (their tooltips are "Rename case <ID>" and "Remove case <ID>"), and a menu button, "Open with this case", lists the subsystem pages: choose one to open it already set to that case.

**What you can edit.**

- **Add a case**: ID, display name, description, mode, phase, uncertainty side, thermal environment, beta angle (with a unit, for example `60 deg`), number of orbits, Sun distance and start time. Adding a case with an existing ID replaces it; the preview lists the fields that would be removed.
- **Choose phase** and **Enter start time** edit one field of a case.
- **Cases from the worst days** creates three cases from the mission geometry of a phase's orbit.
- Rename rewrites the default case and the cases named in requirements. Remove is refused while something refers to the case, and the message says what.

**Typical task.** Add a case for the worst eclipse, then use "Open with this case" to see the Power page for it.

### Phases

**What it shows.** Phases lists `phases/` in order, with name, order, "Starts when", "Ends when", duration, modes used, the overrides and the cases that name the phase. Hover over a phase ID for its file location.

**What you can edit.** **Add phase**, **Edit** and **Remove** work as elsewhere; removing is refused while a case names the phase. **Edit overrides** opens a dialog for the orbit override (copy the design orbit, then edit values one by one) and the attitude-law override of each mode. The overrides apply only to cases that name the phase.

**Typical task.** Give the disposal phase a lower orbit: Edit overrides, copy the design orbit, change the altitude, then name the phase in a case.

## Project

### Diagnostics

**What it shows.** Every diagnostic of the design with its severity, code, message and file, and a filter "Filter by severity". It is the same result as `fune check`.

**What you can edit.** Nothing here. Fix an error on the page of the thing it names, or in the file.

**Typical task.** Open it when the counters in the sidebar turn red, and work through the errors first.

### Settings

**What it shows.** Settings has three parts:

- **Project**: "Name", "Location", "Branch", "Revision" and "Schema version".
- **External data**: the optional data sets (the DE440 ephemeris, the space-weather table, the radiation data). Each row shows the ID of the data set, its state ("Installed", "Cached" or "Missing"), its size, when it was fetched, what uses it and its licence or attribution.
- **Settings tables**, grouped "Conditions", "Analysis" and "Budget", each with the columns Key, Value and File. The Analysis settings include the usable pass fraction and initial backlog for communication, even when those values are unset.

**What you can edit.** A value in a settings table is edited in place (a vector as the numbers and the unit, for example `6778 0 0 km`; a quaternion as the numbers `w x y z` without a unit); a key with "Not set" accepts a typed value. The launch configuration (`conditions.launch.configuration`) is a select of the existing configurations instead of free text (as for the orbit source): "Not set" clears it and means the base placement, and a saved ID that is not in the design is shown as "not in the design" until you choose another. The structure analyses that use the launch selection are refreshed after the change. The **Fetch** button of a data set downloads it, the same as `fune data fetch <ID>` (see [Install](install.md#optional-data-sets)). An error, such as a missing `gh` or `curl`, is shown under the row. If registration of a release dataset failed, fetching a verified replacement retries registration in the running process.

**Typical task.** Fetch the space-weather table before you run the orbit lifetime analysis with dated values.

<!-- screenshot: /project/settings — the Project panel, the External data panel with Fetch buttons, and the settings tables -->
*The Settings page.*

### Units & definitions

**What it shows.** Three tabs: **Units** (every unit with its dimension and formatted SI factor, and "Try a unit", which parses what you type and shows the dimension and the SI value), **Attributes** (the attribute definitions, built-in and your own) and **Kinds** (the kind definitions).

**What you can edit.** "Add attribute" and "Add kind" define your own, and you can rename them. Built-in definitions cannot be renamed or removed.

**Typical task.** Check that a unit you want to type, such as `mN*m*s`, is known, and what dimension it has.

### Sources

**What it shows.** The register `sources/`: ID, kind, name, reference, revision, retrieval date, SHA-256, distribution, date and author. Hover over the source ID for its file location. "Open" follows a reference.

**What you can edit.** **Add source** and **Edit** write a source. Sources of a shared catalog are read-only ("Shared"). To remove a source, use `fune source rm`, which is refused while a value cites it.

**Typical task.** Register the datasheet before you type the values from it, so each value can cite it.

## Typical tasks and where to do them

| Task | Where | CLI equivalent |
|---|---|---|
| See whether the design is healthy | Overview, Diagnostics | `fune status`, `fune check` |
| Add a part from the catalog | Components, Add | `fune part add <ID> --catalog <ITEM>` |
| Change a value | Components, a part, click the value | `fune set <PART>.<ATTR> "<value>"` |
| Put a part in a mode | Modes, click the cell | `fune mode set <MODE> <PART> <STATE>` |
| Place a part | Layout, or Components, Placement | `fune part place <ID> --on <PART> …` |
| Give a part a joint | Components, Joint | `fune part joint <ID> --axis … --law …` |
| Connect two ports | System diagram, drag | `fune net connect <PART>.<PORT> <NET>` |
| Read a budget | Overview | `fune budget mass\|power\|data` |
| Run an analysis for a case | A subsystem page, the case selector | `fune analyze <ID> --case <CASE>` |
| Fill a missing input | A subsystem page, the row action | `fune set …` (shown in the dialog) |
| Add a requirement | Requirements | `fune requirement add …` |
| Add or edit a comm link | Communication, Comm links | `fune link add …`, `fune set analysis.comm.link.<name>.<field> …` |
| Undo a mistake | `Ctrl+Z`, or Change history | `fune undo` |
| Fetch external data | Settings, External data | `fune data fetch <ID>` |
| Add a shared catalog | Catalog, Shared catalogs | `fune catalog source add …` and `fune catalog fetch` |

The GUI saves to the files at once; it never holds hidden state. To keep a change, commit it with git.
