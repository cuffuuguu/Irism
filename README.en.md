[繁體中文](./README.md) · [日本語](./README.ja.md) · [简体中文](./README.zh-CN.md) · [한국어](./README.ko.md) · **English**

**Now is the time to reclaim our place and restore the glory of illustrators — Irism, a drawing app born for humans in the age of AI.**

Our goal is for Irism to stand alongside CLIP STUDIO PAINT as a professional tool for illustrators and comic artists, even with every assist turned off. Irism opens PSD, CLIP and Procreate files. Keep your originals, as some layers and effects may be converted or merged on import.

Irism is short for IriSpectrum. Every feature is free and will stay free. We’ll keep updating Irism based on feedback from artists.

Irism supports Windows x64.

[Tested tablets](./guides/PEN-RESULTS.en.md) · [Compare with CSP](./guides/CSP-COMPARISON.en.md)

One ZIP includes everything you need to draw offline and pose a figure from text. On first launch, you can let Irism download the optional lighting and pose library (8.43 GB) from GitHub while you set up pen pressure and shortcuts. Both drawing and text-based posing work offline even if you skip the download.

Choose **File → Start learning** to set up pen pressure, shortcuts, your touch ring and device buttons again. [All shortcuts](./guides/SHORTCUTS.en.md)

**Windows File Explorer**　Move the extracted folder to its permanent location. Run `Enable-IRSP.cmd` for `.irsp` opening, file icons and thumbnails. If Windows asks which app to use, select `Irism.exe`. Run `Disable-IRSP.cmd` before removing the folder.

By default, Irism checks GitHub for updates at startup and every 24 hours while running. In Help, you can turn off automatic checks. Stable builds can also download updates automatically and install them on normal exit. Release candidates only notify you when a new stable version is available.

**Colour swatches based on colour theory**

Set the colours of the light source and the surroundings. Each time you pick a colour, the wheel shows it alongside its variations in direct light, reflected light and shadow. To bring subtle shifts of warmth or coolness into a dark passage, choose from five swatches or paint them in with the Value glaze brush.

**Explore compositions from a description**

Start sketching right away or drag a figure’s joints on the canvas. Enter a description and choose “Adjust current” to change the pose or “Generate new” to explore fresh compositions. Describe a scene and Irism sets up 3D figures in different poses and camera angles. Compare three or four compositions side by side. Keep the camera and pose fixed to try different lighting, or keep just the value study and draw the first line yourself. This feature uses a compact language model and a diffusion model.

**Line cleanup**

Select the raster layer with your linework and brush over the lines you want to refine with Smart cleanup. Adjust the brush size and strength to taste. Each stroke edits the selected layer directly and can be undone individually.

**Flat colours**

If a fill spills from one area into another, draw a boundary that stays out of the finished artwork. You can then colour each side separately. When you edit the linework and refill the flats, you can keep the details you painted by hand.

**Irism’s position on AI**

We will always stand with human creators and respect their work. Irism opposes using AI to generate images directly. At a time when AI-generated images are everywhere, we want to build a place where artists can once again feel safe drawing.

**Where does Irism use AI?**

When you describe a movement, a multilingual MiniLM model fine-tuned for Irism interprets the text. A diffusion model then generates a skeletal pose for a 3D figure. If you choose a photo of a person, MediaPipe estimates the body pose and hand direction. It cannot yet reproduce individual finger positions from a photo.

Rules correct joint angles and ground contact. Composition rules and 3D rendering determine camera angles, lighting and value studies. The color wheel, color variation brush, line cleanup and flatting tools use no image generation models. Irism does not use generative AI to draw illustrations for you.

All the processing needed to create your artwork happens on your device, so you can work offline. Irism never sends your artwork or the text you enter off your device or uses either to train models.

## Workspace

**Illustration**

![Irism · Three composition studies](./readme-assets/en-illustration.png)

![Irism · 3D pose editor](./readme-assets/en-pose.png)

**Comics**

![Irism · Comic panel layout](./readme-assets/en-comic.png)

**Blank canvas**

![Irism · Blank canvas](./readme-assets/en-blank.png)
