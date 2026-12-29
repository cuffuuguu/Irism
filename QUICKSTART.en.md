# Irism(IriSpectrum) · M3 trial for Windows x64

> Now is the time to reclaim our place and restore the glory of illustrators — Irism, a drawing app born for humans in the age of AI.

## Start with a copy

Save your work and quit earlier versions. Extract the entire archive, then start **Irism.exe**. This trial build is unsigned. No login, additional downloads or Python installation are required. Press **Ctrl+K** to choose English, Traditional Chinese, Simplified Chinese, Japanese or Korean.

**M3 uses a new workspace.** Local preferences and recovery checkpoints live in `%LOCALAPPDATA%\Irism\Workspace-M3`. Leave the earlier `Workspace` folder intact. To continue an older project, open a copy of your saved master with **Ctrl+O**, then use **Ctrl+Shift+S** to give the M3 version a new name. Keep the original artwork and separate backups.

- **Ctrl+N** creates a canvas. Enter width and height in pixels, followed by dpi. Try `2480 3508 300` for an A4 page at 300 dpi.
- **Ctrl+Tab** switches documents. **Ctrl+S** saves the editable `.irsp` master.
- On restart, Irism reopens local checkpoints independently of your saved files. Changes since the last checkpoint may be lost. Undo history and active selections do not survive a restart.

## Set up your pen

Press **P**, choose a 48 px inking tip and draw a light–heavy–light stroke. Check the input source and pressure range at the lower left. If the line stays the same width, press **F6** to switch between WinTab and Windows Ink and try again. **Shift+F6** restores automatic selection.

**Brush → Brush studio** is available with a painting tool selected. Draw a few test strokes, then change the tip, ink flow or pressure curve. The same strokes replay as you adjust the settings, so you can judge tapers and ink buildup without marking the canvas. Click a value for precise input. Tilt support varies by tip.

Hover to see the tip at full pressure. While drawing, the outline follows pressure, zoom, rotation and mirroring. Use **[** and **]** to resize the brush. A small ring helps locate tips under 7 screen pixels. Under **File → Preferences → Brush cursor**, choose **Tip outline**, **Brush size circle** or **Crosshair**.

The **Tool property** stroke preview uses your current colour and settings, scaled to fit. In compact mode it sits beside the brush name. Neither the preview nor the cursor appears in exports.

**File → Import** accepts SUT, ABR, BRUSH, BRUSHSET and transparent PNG tips. Imported contours, pressure response, textures and blending can differ from the original. If a tip is unreadable, export it as a transparent PNG from the original app. Keep the source files. The local brush library is separate from your artwork.

## Work on the canvas

| Task | Controls |
| --- | --- |
| Paint and sample | Choose a brush on the left and a colour on the right. **Alt** samples colour. **C** switches to transparent ink. |
| Check the silhouette | **Space** pans, the wheel zooms, **R** rotates the view and **F** mirrors it. **Ctrl+0** fits the canvas. **Tab** hides panels. |
| Organise layers | **Ctrl+Shift+N** adds a layer. Use **Ctrl** or **Shift** to select multiple layers, then **Ctrl+G** to group them. |
| Adjust a drawing | **M** selects a marquee, **L** the lasso and **K** the Move tool. **Ctrl+T** transforms and **Ctrl+Shift+T** starts free transform. **Enter** confirms and **Esc** cancels. |

Drag panel headers to dock them, or drop in the centre to float. Recover floating panels under **Window → Workspaces**. Save layouts or complete setups from the workflow menu. Use the star or **F3** for Quick access. Auto actions record supported editing commands only. Review each action before manual playback. You can undo the result.

## Block in a pose and light it

Press **F7** to open **Drawing aids**. If composition is unavailable, turn on **Enable drawing aids**.

Press **F2** for **Compose from text**. Try “running and looking back”. For a group, start with the headcount and identify each person by position. Try either of these descriptions.

- “two figures, left figure realistic man with detailed face, right figure anime woman with simple face”
- “two figures, left figure wearing a T-shirt and pants, right figure wearing a shirt and short skirt”

**F2 runs entirely on local phrase rules.** It uses no LLM and uploads neither your description nor your artwork. If a phrase is missed, simplify it and adjust one condition at a time.

**Explore ideas automatically** is on by default. Select **Standard composition** for a fixed starting point. **Explore ideas** samples only unspecified decisions. **New views** keeps the selected cast, objects and lighting. Choose **Previous set** to return. Replay an idea with its text and idea seed, or replay a camera with the same starting scene and camera seed. Results depend on the program version and active rules.

After adding a scene, try **Edit scene by text** with “make the movement more dynamic” or “exaggerate the perspective”. Review the result before accepting. The first tilts the camera. The second moves it closer with a wider field of view. Neither changes the pose.

For studio-specific vocabulary, **F7 → Local rule pack** accepts UTF-8 TSV rules for scenes and brushes. Importing a pack replaces your custom rules and retains the built-in rules.

### Refine each figure

Open **F7 → Mannequin, camera and lighting**. A scene holds up to six figures. Use **Figure** in **Pose**, **Face** or **Clothes** to select the person you want to edit. Check the figure number before changing a setting or importing a preset. If the controls are locked, unlock the pose and outfit first.

**Pose.** Pair a **Male** or **Female** base with **Natural** or **Anime** proportions. Adjust the build and hand gesture, then drag the joints to refine the pose. Check where hands meet props and feet meet the ground.

**Face.** Turn on **Simple face** to judge head direction. Turn it off to access all 16 sliders across **Face shape**, **Eyes & brows** and **Nose & mouth**. Drag a value horizontally and hold **Shift** for fine adjustments. Compare **Front close-up** and **Side close-up** to check the jaw and nose in profile. Leaving **Face** restores the previous view. Use **Export face** and **Import face** to reuse a JSON preset across panels.

**Clothes.** Pair a **T-shirt** or **Shirt** with a **Long skirt**, **Short skirt**, **Trousers** or **Shorts**. The 11 fit adjustments cover neckline, shoulders, sleeve length and width, cuff, waist, shirt length, hem, lower garment length, flare and leg width. Choose the controls that suit the cut under **Top pattern**, **Sleeves** and **Waist & legs**.

Under **Fabric**, adjust looseness, length, wind, thickness and stiffness. Check the silhouette and any fabric overlaps in the final pose. Use **Export outfit** to save a JSON preset and **Import outfit** to apply it to the selected figure.

### Match the lighting to a value sketch

1. Set the camera and key light. Add a regular paint layer above the reference. Block in dark, mid and light areas over the figure. Leave the rest transparent.
2. Keep that layer selected and choose **Fit light → Value sketch on active paint layer**. Alternatively, enter the three area proportions.
3. Compare the three-value thumbnails and choose **Apply lighting** or cancel. The fit adjusts key light position, power and fill while keeping the pose, props and camera fixed. If you edit the sketch during the search, run the fit again.

## Take a drawing from rough to colour

Use **F7** to reach these tools.

- **Progressive cleanup.** Select a small area first. Preview the cleanup, adjust strength and toggle the result to check fine hatching. Trim overshoots at intersections, push or pull a stroke, or vary line weight. Copy a pass to a new raster layer to keep the previous version.
- **Smart flats.** Select the ink layer and choose **New flats below current ink**. Click or drag across regions. For leaks, close small gaps or draw an invisible divider. For white seams, extend the fill under the ink. To colour several areas together, mark colour and transparent hints, then choose **Fill from hints**. Check protected hand edits before releasing protection.
- **Glaze and lighting.** Select the layer with the values you want to keep and create a glaze from it. Paint warm light and cooler reflected colour across the form, then check the shadows in grayscale. If the value source goes missing, the glaze keeps its last appearance. Reconnect the source under **Layer**. Keep an editable master before rasterizing.
- **Brush suggestions and trial** lets you test a brush for a particular surface. Use **Light and colour study** to compare a colour against its surroundings and judge where the eye lands at thumbnail size.

**Adapt brush size to local detail** is off by default. With compatible native drawing tools, it samples the neighbourhood at pen down and can reduce the starting diameter by up to 25%. Pressure still varies throughout the stroke.

## Prepare a delivery copy

**Pages and print.** Use **Pages** to organise pages, export a PDF, batch images or assemble vertical strips. Press **Ctrl+Shift+P** to preview CMYK. The default proof profile is Japan Color 2011 Coated. Use the print shop’s ICC profile and check the proof before delivery. **Ctrl+P** opens the system printer dialog.

**Layered handoff.** Use **File → Save a copy** for PSD, PSB or CLIP. Procreate is import only. Special objects may be rasterized, approximated or omitted. Live tone adjustments can produce a merged top layer with the source layers hidden underneath. Inspect hidden content before sharing. **Parts PSD** omits hidden and helper layers and tone adjustments, applies masks and clipping to each part, and converts to sRGB. Reopen the copy in the receiving app and check edges, colours and layer visibility. Retain your `.irsp` master.

### Sign and check a public copy

Choose **File → Export → Showcase · Watermark and grain**. The app saves the current page as a separate PNG with transparency and leaves your artwork unchanged.

1. Choose **Signature** to type your name or **PNG logo** to load a drawn signature or graphic mark. Adjust placement, tilt, width and opacity. To keep the transparent background clear, select **Keep original alpha and mark painted areas only**.
2. Choose **Colour grain**, **Paper fibres** or **Colour halftone** under **Texture**. Set the output size and inspect a detailed area at **Actual pixels**. Toggle **Show original** to check whether the texture obscures fine lines.
3. For offline tracing, enter an optional **Invisible author ID** before saving. Use a public pseudonym and omit private details. **Extra tracing** changes brightness slightly and needs at least 512 × 512 pixels and enough opaque area. To check the exported copy locally, choose **File → Export → Read image author ID** and open the PNG.

Anyone can read or forge the ID. Cropping, compression or edits can break tracing. **Neither a watermark nor the optional no-AI-training notice can prove ownership or guarantee that your work will be excluded from AI training.**

---

This software is based in part on the work of the Independent JPEG Group. See notices for third-party licences.
