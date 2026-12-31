# Irism offline pose models · data1

**Modified by Irism** — `language.safetensors` contains fine-tuned MiniLM layers.
The original encoder, tokenizer and both OpenCV graphs are distributed unchanged.
The terms in the root LICENSE.md apply to Irism's own material. They do not
replace or restrict the upstream licenses below.

## Text to pose

- **Base encoder and tokenizer** — [sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2](https://huggingface.co/sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2/tree/86741b4e3f5cb7765a600d3a3d55a0f6a6cb443d),
  revision `86741b4e3f5cb7765a600d3a3d55a0f6a6cb443d`. Apache-2.0.
  The distribution includes the original model card (`pose/README.md`) and
  license (`pose/LICENSE-APACHE`).
- **Language adapter** — Irism V5 (`pose-v5-experiment`) followed by
  `pose-semantics-2`. Irism fine-tuned the final two encoder blocks and trained
  two token pools for body and arm controls and a spatial regression head.
  The MiniLM portions remain subject to Apache-2.0. The continuation used
  synthetic multilingual action descriptions and geometric targets
  (109,715 examples, including 67,310 new examples, seven epochs).
  The V5 input checkpoint SHA-256 was
  `6672255922b64bf4bb550951e493422c082a9b7c789f34a35e607ce14d779f1f`.
  Training records identify the V5 and semantic continuation stages.
- **Motion** — Irism trained the V3 geometry diffusion model for 100,000 steps
  on synthetic rig poses and motion capture samples. It outputs four candidate
  20-joint skeletons. The training archive `train_pose.npz` had SHA-256
  `19c54186a0695f9b7b961708e629ccb59f052aefad3bfce9dc495f99baaaac09`.

### Motion capture attribution

[The 100STYLE Dataset — Ian Mason](https://www.ianxmason.com/100style/),
Mason, Starke & Komura (2022), [DOI 10.1145/3522618](https://doi.org/10.1145/3522618).
[Source archive](https://zenodo.org/records/8127870) ·
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

Irism used standing, walking and running sequences from one performer.
The V2 preparation used 20 styles for training and retained five separate
styles for evaluation. Irism trimmed and filtered frames, sampled at 12 Hz,
removed translation and heading, retargeted to its skeleton, aligned feet to
the ground, deduplicated poses and applied training perturbations.
No raw motion clips are included. The data license applies to the source
material. Attribution does not imply endorsement.

## Photo to landmarks

The optional CPU service uses two unmodified MediaPipe ONNX graphs from
OpenCV Zoo. Each directory in the installation contains its own Apache-2.0 license.

- [Person detection](https://huggingface.co/opencv/person_detection_mediapipe) · [license](https://huggingface.co/opencv/person_detection_mediapipe/blob/main/LICENSE)
- [Pose estimation](https://huggingface.co/opencv/pose_estimation_mediapipe) · [license](https://huggingface.co/opencv/pose_estimation_mediapipe/blob/main/LICENSE)

When requested, `photo.py` verifies the graphs, processes a downscaled RGB
image in memory and returns estimated landmarks. The application does not
train these models on user artwork, photos or prompts.

## SHA-256 inventory

Paths are relative to the installation's `pose/` directory. The two language
entries identify the same trained tensors. Packages through v0.1.1 have the
original export. New data1 packages add attribution to the SafeTensors header
only. An executable-only update retains the files from the original installation.

| File or version | SHA-256 |
|---|---|
| `model.safetensors` | `eaa086f0ffee582aeb45b36e34cdd1fe2d6de2bef61f8a559a1bbc9bd955917b` |
| `tokenizer.json` | `2c3387be76557bd40970cec13153b3bbf80407865484b209e655e5e4729076b8` |
| `language.safetensors` (original data1 export) | `e0061be2b7f0dba5aa8fe5cbad0508bd3092bfdcf883a3365b562b1ce097b0ab` |
| `language.safetensors` (with attribution) | `ffd8353cf69d8917223060d6abac348d2f9c45c0a60ac88262c3552f53e232d3` |
| `motion.safetensors` | `fc8aed88bd134758a8c6a3561cbb6d51e003662792e57ae5e3a77248781b96f7` |
| `person_detection_mediapipe/person_detection_mediapipe_2023mar.onnx` | `47fd5599d6fa17608f03e0eb0ae230baa6e597d7e8a2c8199fe00abea55a701f` |
| `pose_estimation_mediapipe/pose_estimation_mediapipe_2023mar.onnx` | `9d89c599319a18fb7d2e28451a883476164543182bafca5f09eb2cf767ed2f3f` |

Other distribution records are in `pose/runtime/THIRD-PARTY.txt`,
`pose/runtime/LICENSE.txt`, `notices/dependencies.txt` and `notices/PROFILES.md`.
The [libffi 3.8.3 license](https://github.com/libffi/libffi/blob/v3.8.3/LICENSE)
for `pose/runtime/DLLs/libffi-8.dll` is included in new ZIPs at
`notices/libffi-3.8.3.txt`.
The optional lighting and pose lookup tables are separate from these model files.
