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

**Explore compositions from a description**

Describe a scene and Irism sets up 3D figures in different poses and camera angles. Compare three or four compositions side by side. Keep the camera and pose fixed to try different lighting, or keep just the value study and draw the first line yourself. This feature uses a compact language model and a diffusion model.

**Colour swatches based on colour theory**

Set the colours of the light source and the surroundings. Each time you pick a colour, the wheel shows it alongside its variations in direct light, reflected light and shadow. To bring subtle shifts of warmth or coolness into a dark passage, choose from five swatches or paint them in with the Value glaze brush.

**Line cleanup**

The cleanup effect sits above your original linework. You can hide it at any time. Use the Strengthen brush where a line needs a little more refinement, or the Restore original brush where you want to keep the energy of the first stroke.

**Flat colours**

If a fill spills from one area into another, draw a boundary that stays out of the finished artwork. You can then colour each side separately. When you edit the linework and refill the flats, you can keep the details you painted by hand.

**Keep your favourite tools close at each stage**

Save your sketching pencils, inking pens and watercolour brushes by stage. When you move on, the brushes you use most are within reach. You can also turn off the guide and start with a blank canvas.

**Irism’s position on AI**

We will always stand with human creators and respect their work. Irism opposes using AI to generate images directly. At a time when AI-generated images are everywhere, we want to build a place where artists can once again feel safe drawing.

**Where does Irism use AI?**

When you describe a movement, a multilingual MiniLM model fine-tuned for Irism interprets the text. A diffusion model then generates a skeletal pose for a 3D figure. If you choose a photo of a person, MediaPipe estimates the body pose and hand direction. It cannot yet reproduce individual finger positions from a photo.

Rules correct joint angles and ground contact. Composition rules and 3D rendering determine camera angles, lighting and value studies. The color wheel, color variation brush, line cleanup and flatting tools use no image generation models. Irism does not use generative AI to draw illustrations for you.

All the processing needed to create your artwork happens on your device, so you can work offline. Irism never sends your artwork or the text you enter off your device or uses either to train models.

## Workflows

**Illustration**

Compose → Sketch → Clean lines → Flats → Colour → Light → Polish

![Irism · Three composition studies](./readme-assets/en-illustration.png)

![Irism · 3D pose editor](./readme-assets/en-pose.png)

**Comics**

Pages → Panels → Sketch → Clean lines → Dialogue → Tone

![Irism · Comic panel layout](./readme-assets/en-comic.png)

**Blank canvas**

Draw in your own order with the guide hidden.

![Irism · Blank canvas](./readme-assets/en-blank.png)
