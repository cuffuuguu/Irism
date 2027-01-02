# Windows x64 native components · data1

This folder records the runtime supplied with the Windows ZIP.
[inventory.tsv](inventory.tsv) lists 21 third-party DLLs, 47 Python extension modules and
10 helper executables, with their SHA-256 digests. Paths start in `pose/runtime/`
unless prefixed by `notices/`, which starts at the installation root.
`Irism.exe` and the Explorer provider `irism_thumbnail.dll` are built from Irism
sources. Their Rust dependency notices are in `notices/dependencies.txt`.
The runtime's Python package index is `pose/runtime/THIRD-PARTY.txt`.

## CPython and its libraries

CPython 3.15.3 is covered by the supplied PSF license and history in
`pose/runtime/LICENSE.txt`. The Windows distribution identifies build 20261215.
See the [build recipes and license files](https://github.com/astral-sh/python-build-standalone/tree/20261215)
and [dependency versions](https://github.com/astral-sh/python-build-standalone/blob/20261215/pythonbuild/downloads.json).

| Component | Attribution and license |
|---|---|
| python3.dll, python315.dll, python.exe and CPython extensions | Python Software Foundation and predecessors, PSF license and bundled terms |
| libcrypto-3-x64.dll, libssl-3-x64.dll | © 1998–2026 The OpenSSL Authors. [OpenSSL 3.5.10](https://github.com/openssl/openssl/tree/openssl-3.5.10), [Apache-2.0](openssl.txt) |
| libffi-8.dll | [libffi 3.8.3](https://github.com/libffi/libffi/tree/v3.8.3), MIT notice in `notices/libffi-3.8.3.txt` |
| libtommath.dll | [LibTomMath](libtommath.txt), public domain dedication and [Tcl terms](tcl.txt). See [Tcl 9.0.5](https://github.com/tcltk/tcl/tree/core-9-0-5/libtommath). The DLL has no independently confirmed version. |
| sqlite3.dll | SQLite 3.55.0, [public domain dedication](sqlite.txt) |
| zlib1.dll and Python compression | [zlib 1.3.2](zlib.txt) and [zlib-ng](zlib-ng.txt), zlib terms. The standalone Windows build uses zlib-ng as well as the separate DLL. |
| Other CPython extensions | [bzip2 1.0.8](bzip2.txt), [mpdecimal 4.0.0](mpdecimal.txt), [Expat 2.11.0](expat.txt), [liblzma](liblzma.txt) and [Zstandard 1.6.0](zstd.txt) |

## Microsoft Visual C++ runtime

© Microsoft Corporation. All rights reserved. The original distributions include
`vcruntime140.dll` and `vcruntime140_1.dll` (14.52.37029.0) and NumPy's
`msvcp140-a4c2229bdc2a2a630acdc095b4d86008.dll` (14.40.33810.0).
Keep all notices and the Microsoft Distributable Code conditions in
`pose/runtime/LICENSE.txt`. Use only as part of the Windows application.
Do not remove attributions, imply Microsoft endorsement, or include the code
in malicious, deceptive or unlawful programs. Distribution requires independent
rights under the applicable Microsoft terms. A digital signature proves origin
and integrity, not a distributor's eligibility.

See [Visual Studio 2022](https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution),
[Visual Studio 2026](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution)
and [Visual C++ redistribution](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files).
Downstream distributors without the necessary rights should omit these binaries
and direct users to [Microsoft's supported runtime](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist).
A modified package must be rebuilt and tested before distribution.

## PyTorch and Intel

PyTorch 2.16.0+cpu supplies c10, shm, torch, torch_cpu, torch_global_deps,
torch_python and the Python binding. Its own license and bundled component
notices (including oneDNN, ITT and protobuf) are under
`pose/runtime/packages/torch-2.16.0+cpu.dist-info/licenses/`.
The bundled uv.dll identifies [libuv 1.40.0](https://github.com/libuv/libuv/tree/v1.40.0)
and has a [separate notice](uv.txt).

Intel Corporation. All rights reserved. These proprietary runtime components
remain separate from Irism's source license. No Intel endorsement is implied.

- The CPU build reports Intel oneMKL 2026.2, build 20260915.
  See the [Intel Simplified Software License](intel-mkl.txt) from
  [mkl-static 2026.2.0](https://pypi.org/project/mkl-static/2026.2.0/).
  Do not modify, reverse engineer, decompile or disassemble the proprietary component.
- Both libiomp5md.dll and libiompstubs5md.dll match the Intel OpenMP
  2026.2.1 Windows binaries byte-for-byte. They are listed in the
  [compiler redistribution list](intel-credist.txt) and are subject to the
  [Intel Developer Tools EULA](intel-openmp.txt) and
  [third-party notices](intel-openmp-third-party.txt). The Windows files
  are distinct from the LLVM license for the macOS library.
  Redistribute only in executable form as part of a product and subject
  to all applicable terms, including sections 2.1.D and 3.1.
  Do not reverse engineer, decompile or disassemble the proprietary binaries.
  The source-sharing obligations on Irism do not apply to Intel components.

The [Intel Windows package index](https://software.repos.intel.com/python/conda/win-64/repodata.json)
links the compiler runtime to the matching OpenMP build. The redistribution file
is `share/doc/compiler/credist.txt` inside the compiler package.
The [PyPI wheel](https://pypi.org/project/intel-openmp/2026.2.1/) provides
the same two DLLs, EULA and third-party notices.

| Intel source package | SHA-256 |
|---|---|
| [dpcpp-cpp-rt 2026.2.1 intel_991](https://software.repos.intel.com/python/conda/win-64/dpcpp-cpp-rt-2026.2.1-intel_991.conda) | `3329cc5ef4a55de86607e75aa3335cff461d1672af003107c04fc3931a10455c` |
| [intel-openmp 2026.2.1 intel_991](https://software.repos.intel.com/python/conda/win-64/intel-openmp-2026.2.1-intel_991.conda) | `d1ff415ee6758b26bbec11668e47506aec51a2336517b5869d4e575560e38acc` |

## Other wheel components

NumPy 2.5.5 supplies the OpenBLAS DLL and extensions. Its included
`numpy-2.5.5.dist-info/licenses/LICENSE.txt` covers NumPy, OpenBLAS, LAPACK,
and the GCC runtime with GCC Runtime Library Exception 3.1. Keep all its
license files. PyYAML includes [LibYAML 0.2.6](libyaml.txt).
See the inventory and Python package notices for MarkupSafe, hf-xet,
safetensors, tokenizers and setuptools. These records cover the distributed
native modules and identified bundled libraries. They are not an audit of
every statically linked object or every upstream build dependency.
