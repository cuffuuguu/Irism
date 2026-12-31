# Irism offline pose service

The tokenizer and base encoder are from sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2, revision 86741b4e3f5cb7765a600d3a3d55a0f6a6cb443d. Original model card in README.md. Apache License 2.0 in LICENSE-APACHE. Source https://huggingface.co/sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2 . Irism loads separate fine-tuned final layers and a spatial regression head from language.safetensors.

V5 learns two sets of token weights to predict body and arm controls separately. The service also supports V3 language weights, which use a single pooled embedding. Both versions use the same V3 motion model in motion.safetensors to generate four editable poses on the CPU.

Training data includes The 100STYLE Dataset – Ian Mason, https://www.ianxmason.com/100style/ . Mason, Starke and Komura (2022), doi:10.1145/3522618. Licensed under CC BY 4.0 https://creativecommons.org/licenses/by/4.0/ . Sampled, converted to local coordinates, retargeted to Irism, deduplicated and perturbed for training. No raw motion clips are packaged.

See runtime/THIRD-PARTY.txt for CPU runtime dependencies and license locations. Other components are subject to the accompanying Irism terms. The text service accepts descriptions and outputs coordinates. It does not take artwork or project files as input. The V5 language update uses synthetic multilingual action phrases to fine-tune the two token pools, final encoder blocks and control head. The 20-joint motion denoiser operates on geometric controls. No painting or photo is used for training in the application.

## Optional pose from a photo

When invoked by the artist, a separate CPU process reads a downscaled RGB image in memory and returns estimated landmarks. The text model and original painting are not inputs to this process. The release includes the following two unmodified graphs from OpenCV Zoo under Apache License 2.0.

- [MediaPipe person detection](https://huggingface.co/opencv/person_detection_mediapipe) · person_detection_mediapipe/person_detection_mediapipe_2023mar.onnx · [license](person_detection_mediapipe/LICENSE)
- [MediaPipe pose estimation](https://huggingface.co/opencv/pose_estimation_mediapipe) · pose_estimation_mediapipe/pose_estimation_mediapipe_2023mar.onnx · [license](pose_estimation_mediapipe/LICENSE)

The inference adapter, photo.py, checks the pinned graph digests before inference. Landmarks and depth are estimates. The artist chooses which poses to keep.
