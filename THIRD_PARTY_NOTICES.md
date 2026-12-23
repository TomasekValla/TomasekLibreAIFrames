# Third-party notices

## Bundled with the app

- **ONNX Runtime** (Microsoft) - MIT License. Linked into the executable; prebuilt binaries from the `ort` crate (pyke.io).
  https://github.com/microsoft/onnxruntime
- **DirectML** (Microsoft, Windows builds) - `DirectML.dll` is redistributed under the Microsoft DirectML redistributable license.
  https://www.nuget.org/packages/Microsoft.AI.DirectML
- Rust crates (egui/eframe, ort, ureq, serde, sysinfo, sevenz-rust2, zip, tar, liblzma, flate2, rfd, tray-icon, windows, ...) - MIT and/or Apache-2.0, see each crate.
- **Phosphor Icons** (via egui-phosphor) - MIT. https://phosphoricons.com
- **Onest** typeface - SIL Open Font License 1.1, full text at the end of this file. https://github.com/googlefonts/onest

## Downloaded at run time (not shipped)

- **FFmpeg** - static builds from BtbN (Windows/Linux, GPL) or martin-riedl.de (macOS). Only downloaded by the one-click setup when FFmpeg is not installed. https://ffmpeg.org/legal.html
- **AI models** - fetched from the original authors' releases. Each model keeps its own license (shown in the app):
  - RIFE (hzwer/Practical-RIFE) - MIT; ONNX conversions from AmusementClub/vs-mlrt.
  - Real-CUGAN (bilibili/ailab) - MIT; ONNX conversions from vs-mlrt.
  - Real-ESRGAN AnimeVideo v3 (xinntao/Real-ESRGAN) - BSD-3-Clause; ONNX conversion from vs-mlrt.
  - AnimeJaNai V3 (the-database) - CC BY-NC-SA 4.0, non-commercial; ONNX from vs-mlrt contrib-models.
  - Ani4K v2 (Sirosky, Upscale-Hub) - CC BY-NC 4.0, non-commercial; ONNX from vs-mlrt contrib-models.
  - Phhofm (Philip Hofmann): 2xPublic RealPLKSR - Apache-2.0; 4xNomos2 ESRGAN and MoSR - CC BY 4.0. https://github.com/Phhofm/models

## Pictures in this repository

- `docs/screenshot.jpg` shows a frame of *Sintel*, (c) Blender Foundation, https://durian.blender.org - CC BY 3.0.

## SIL Open Font License (Onest)

```
Copyright 2021 The Onest Project Authors (https://github.com/googlefonts/onest)

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
https://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded, 
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
```
