# Third-Party Notices

SparkClip is licensed under the MIT License (see `LICENSE`). Binary distributions of SparkClip bundle or statically link the following third-party components and Rust crates for the Windows release target (`x86_64-pc-windows-msvc`, generated from `Cargo.lock` via `scripts/update-notices.ps1`).

---

## 1. Slint UI Toolkit
- Crates: `i-slint-backend-selector 1.19.1`, `i-slint-common 1.19.1`, `i-slint-core 1.19.1`, `i-slint-renderer-software 1.19.1`, `slint 1.19.1`
- Website: https://slint.dev/
- License: **Slint Royalty-free License 2.0** (https://slint.dev/legal/royalty-free) / GPL-3.0-only
- SparkClip uses Slint under the Slint Royalty-free License 2.0 with the official **Made with Slint** attribution badge on the project repository and release pages.

---

## 2. flag-icons (Country Flag SVGs)
- Source: https://github.com/lipis/flag-icons
- License: **MIT License**

```text
The MIT License (MIT)

Copyright (c) 2013 Panayiotis Lipiridis

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies
of the Software, and to permit persons to whom the Software is furnished to do
so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

## 3. BSD-2-Clause Rust Crates
### `arrayref 0.3.9` (BSD-2-Clause)
- Repository: https://github.com/droundy/arrayref

```text
Copyright (c) 2015 David Roundy <roundyd@physics.oregonstate.edu>
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the
   distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

---

## 4. BSD-3-Clause Rust Crates
### `tiny-skia 0.12.0` (BSD-3-Clause)
- Repository: https://github.com/linebender/tiny-skia

```text
Copyright (c) 2011 Google Inc. All rights reserved.
Copyright (c) 2020 Yevhenii Reizner All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### `tiny-skia-path 0.12.0` (BSD-3-Clause)
- Repository: https://github.com/linebender/tiny-skia/tree/master/path

```text
Copyright (c) 2011 Google Inc. All rights reserved.
Copyright (c) 2020 Yevhenii Reizner All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

---

## 5. Unicode-3.0 Rust Crates
- Crates: `fixed_decimal 0.7.3`, `icu_collections 2.4.0`, `icu_decimal 2.4.0`, `icu_decimal_data 2.4.0`, `icu_locale_core 2.4.0`, `icu_locale_fallback 2.4.0`, `icu_locale_fallback_data 2.4.0`, `icu_normalizer 2.4.0`, `icu_normalizer_data 2.4.0`, `icu_properties 2.4.0`, `icu_properties_data 2.4.0`, `icu_provider 2.4.0`, `icu_segmenter 2.4.0`, `icu_segmenter_data 2.4.0`, `litemap 0.8.3`, `potential_utf 0.1.6`, `tinystr 0.8.5`, `writeable 0.6.4`, `yoke 0.8.4`, `zerofrom 0.1.8`, `zerotrie 0.2.5`, `zerovec 0.11.9`

```text
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 2020-2024 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.

SPDX-License-Identifier: Unicode-3.0

—

Portions of ICU4X may have been adapted from ICU4C and/or ICU4J.
ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.
```

---

## 6. Zlib Rust Crates
### `foldhash 0.2.0` (Zlib)
- Repository: https://github.com/orlp/foldhash

### `slotmap 1.1.1` (Zlib)
- Repository: https://github.com/orlp/slotmap

```text
Copyright (c) 2021 Orson Peters <orsonpeters@gmail.com>

This software is provided 'as-is', without any express or implied warranty. In
no event will the authors be held liable for any damages arising from the use of
this software.

Permission is granted to anyone to use this software for any purpose, including
commercial applications, and to alter it and redistribute it freely, subject to
the following restrictions:

 1. The origin of this software must not be misrepresented; you must not claim
    that you wrote the original software. If you use this software in a product,
    an acknowledgment in the product documentation would be appreciated but is
    not required.

 2. Altered source versions must be plainly marked as such, and must not be
    misrepresented as being the original software.

 3. This notice may not be removed or altered from any source distribution.
```

---

## 7. MIT-Licensed Rust Crates (Verbatim Notices)
### `rusqlite 0.44.0` & `libsqlite3-sys` (with bundled SQLite in the Public Domain)

```text
Copyright (c) 2014 The rusqlite developers

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

### Other MIT-Only Crates & Copyright Holders
- **`clru 0.6.3`** — Copyright (c) 2020 Élie ROUDNINSKI (marmeladema) <xademax@gmail.com>
- **`color_quant 1.1.0`** — nwin <nwin@users.noreply.github.com>
- **`derive_more 2.1.1`** — Copyright (c) 2016 Jelte Fennema
- **`float-cmp 0.9.0`** — Copyright (c) 2014-2020 Optimal Computing (NZ) Ltd
- **`fontdb 0.24.0`** — Copyright (c) 2020 Yevhenii Reizner
- **`generic-array 0.14.7`** — Bartłomiej Kamiński <fizyk20@gmail.com>, Aaron Trent <novacrazy@gmail.com>
- **`harfrust 0.12.0`** — The harfrust contributors
- **`imagesize 0.15.0`** — Copyright (c) 2017 Maiddog
- **`libm 0.2.16`** — Copyright (c) 2018 Jorge Aparicio; Copyright © 2005-2020 Rich Felker, et al.; Copyright © 1993,2004 Sun Microsystems or; Copyright © 2003-2011 David Schultz or; Copyright © 2003-2009 Steven G. Kargl or; Copyright © 2003-2009 Bruce D. Evans or; Copyright © 2008 Stephen L. Moshier or; Copyright © 2017-2018 Arm Limited
- **`libsqlite3-sys 0.41.0`** — Copyright (c) 2014 The rusqlite developers
- **`memoffset 0.9.1`** — Copyright (c) 2017 Gilad Naaman
- **`parley_emoji 0.12.0`** — Copyright 2020 the Parley Authors; Copyright (c) 2026 Christian Hansen <chansen@cpan.org>
- **`pico-args 0.5.0`** — Copyright (c) 2019 Yevhenii Reizner
- **`pin-weak 1.1.0`** — Copyright (c) 2020 Olivier Goffart <ogoffart@sixtyfps.io>
- **`pulldown-cmark 0.13.6`** — Copyright 2015 Google Inc. All rights reserved.
- **`rgb 0.8.53`** — Copyright (c) 2019 Kornel
- **`simd-adler32 0.3.10`** — Marvin Countryman <me@maar.vin>
- **`slab 0.4.12`** — Copyright (c) 2019 Carl Lerche
- **`strict-num 0.1.1`** — Copyright (c) 2022 Yevhenii Reizner
- **`strum 0.28.0`** — Copyright (c) 2019 Peter Glotfelty
- **`taffy 0.15.1`** — Alice Cecile <alice.i.cecile@gmail.com>, Johnathan Kelley <jkelleyrtp@gmail.com>, Nico Burns <nico@nicoburns.com>
- **`winnow 1.0.5`** — The winnow contributors
- **`xmlwriter 0.1.0`** — Copyright (c) 2019 Reizner Evgeniy
- **`zmij 1.0.23`** — David Tolnay <dtolnay@gmail.com>

---

## 8. Apache-2.0 Crates & Bundled NOTICE Files
- Apache-2.0-only crates: `unicode-linebreak 0.1.5`
- Dual-licensed `Apache-2.0 OR MIT` / `BSD-3-Clause OR Apache-2.0` crates (including `resvg`, `usvg`, `moxcms`, `pxfm`, `windows`, `image`, `sha2`, `serde`, `serde_json`, `toml`, `parley`, `swash`, `skrifa`) are used under their respective MIT or Apache-2.0 terms (full Apache-2.0 license text: https://www.apache.org/licenses/LICENSE-2.0).

---

## 9. Complete Windows Release Dependency Inventory (`x86_64-pc-windows-msvc`)

| Crate | Version | License |
|---|---|---|
| `adler2` | `2.0.1` | `0BSD OR MIT OR Apache-2.0` |
| `allocator-api2` | `0.2.22` | `MIT OR Apache-2.0` |
| `arrayref` | `0.3.9` | `BSD-2-Clause` |
| `arrayvec` | `0.7.9` | `MIT OR Apache-2.0` |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` |
| `bitflags` | `2.13.2` | `MIT OR Apache-2.0` |
| `block-buffer` | `0.10.4` | `MIT OR Apache-2.0` |
| `bytemuck` | `1.25.2` | `Zlib OR Apache-2.0 OR MIT` |
| `byteorder-lite` | `0.1.0` | `Unlicense OR MIT` |
| `cfg-if` | `1.0.5` | `MIT OR Apache-2.0` |
| `chrono` | `0.4.46` | `MIT OR Apache-2.0` |
| `clru` | `0.6.3` | `MIT` |
| `color_quant` | `1.1.0` | `MIT` |
| `const-field-offset` | `0.2.1` | `MIT OR Apache-2.0` |
| `cpufeatures` | `0.2.17` | `MIT OR Apache-2.0` |
| `crc32fast` | `1.5.6` | `MIT OR Apache-2.0` |
| `critical-section` | `1.2.0` | `MIT OR Apache-2.0` |
| `crypto-common` | `0.1.7` | `MIT OR Apache-2.0` |
| `data-url` | `0.3.2` | `MIT OR Apache-2.0` |
| `derive_more` | `2.1.1` | `MIT` |
| `digest` | `0.10.7` | `MIT OR Apache-2.0` |
| `equivalent` | `1.0.3` | `Apache-2.0 OR MIT` |
| `euclid` | `0.22.14` | `MIT OR Apache-2.0` |
| `fallible-iterator` | `0.3.0` | `MIT/Apache-2.0` |
| `fallible-streaming-iterator` | `0.1.9` | `MIT/Apache-2.0` |
| `fdeflate` | `0.3.7` | `MIT OR Apache-2.0` |
| `field-offset` | `0.3.7` | `MIT OR Apache-2.0` |
| `fixed_decimal` | `0.7.3` | `Unicode-3.0` |
| `flate2` | `1.1.11` | `MIT OR Apache-2.0` |
| `float-cmp` | `0.9.0` | `MIT` |
| `foldhash` | `0.2.0` | `Zlib` |
| `font-types` | `0.12.7` | `MIT OR Apache-2.0` |
| `fontdb` | `0.24.0` | `MIT` |
| `fontique` | `0.12.0` | `Apache-2.0 OR MIT` |
| `generic-array` | `0.14.7` | `MIT` |
| `gif` | `0.14.2` | `MIT OR Apache-2.0` |
| `harfrust` | `0.12.0` | `MIT` |
| `hashbrown` | `0.16.1` | `MIT OR Apache-2.0` |
| `hashbrown` | `0.17.2` | `MIT OR Apache-2.0` |
| `htmlparser` | `0.2.1` | `MIT OR Apache-2.0` |
| `i-slint-backend-selector` | `1.19.1` | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` |
| `i-slint-common` | `1.19.1` | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` |
| `i-slint-core` | `1.19.1` | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` |
| `i-slint-renderer-software` | `1.19.1` | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` |
| `icu_collections` | `2.4.0` | `Unicode-3.0` |
| `icu_decimal` | `2.4.0` | `Unicode-3.0` |
| `icu_decimal_data` | `2.4.0` | `Unicode-3.0` |
| `icu_locale_core` | `2.4.0` | `Unicode-3.0` |
| `icu_locale_fallback` | `2.4.0` | `Unicode-3.0` |
| `icu_locale_fallback_data` | `2.4.0` | `Unicode-3.0` |
| `icu_normalizer` | `2.4.0` | `Unicode-3.0` |
| `icu_normalizer_data` | `2.4.0` | `Unicode-3.0` |
| `icu_properties` | `2.4.0` | `Unicode-3.0` |
| `icu_properties_data` | `2.4.0` | `Unicode-3.0` |
| `icu_provider` | `2.4.0` | `Unicode-3.0` |
| `icu_segmenter` | `2.4.0` | `Unicode-3.0` |
| `icu_segmenter_data` | `2.4.0` | `Unicode-3.0` |
| `image` | `0.25.10` | `MIT OR Apache-2.0` |
| `image-webp` | `0.2.5` | `MIT OR Apache-2.0` |
| `imagesize` | `0.15.0` | `MIT` |
| `itoa` | `1.0.19` | `MIT OR Apache-2.0` |
| `kurbo` | `0.13.2` | `Apache-2.0 OR MIT` |
| `libm` | `0.2.16` | `MIT` |
| `libsqlite3-sys` | `0.41.0` | `MIT` |
| `linebender_resource_handle` | `0.1.1` | `Apache-2.0 OR MIT` |
| `litemap` | `0.8.3` | `Unicode-3.0` |
| `log` | `0.4.35` | `MIT OR Apache-2.0` |
| `lyon_algorithms` | `1.0.22` | `MIT OR Apache-2.0` |
| `lyon_extra` | `1.1.0` | `MIT OR Apache-2.0` |
| `lyon_geom` | `1.0.20` | `MIT OR Apache-2.0` |
| `lyon_path` | `1.0.19` | `MIT OR Apache-2.0` |
| `memchr` | `2.8.4` | `Unlicense OR MIT` |
| `memmap2` | `0.9.12` | `MIT OR Apache-2.0` |
| `memoffset` | `0.9.1` | `MIT` |
| `miniz_oxide` | `0.8.9` | `MIT OR Zlib OR Apache-2.0` |
| `miniz_oxide` | `0.9.1` | `MIT OR Zlib OR Apache-2.0` |
| `moxcms` | `0.8.2` | `BSD-3-Clause OR Apache-2.0` |
| `num-traits` | `0.2.19` | `MIT OR Apache-2.0` |
| `once_cell` | `1.21.4` | `MIT OR Apache-2.0` |
| `parlance` | `0.1.1` | `Apache-2.0 OR MIT` |
| `parley` | `0.12.0` | `Apache-2.0 OR MIT` |
| `parley_data` | `0.12.0` | `Apache-2.0 OR MIT` |
| `parley_emoji` | `0.12.0` | `MIT` |
| `parley_engine` | `0.12.0` | `Apache-2.0 OR MIT` |
| `pico-args` | `0.5.0` | `MIT` |
| `pin-project` | `1.2.0` | `Apache-2.0 OR MIT` |
| `pin-weak` | `1.1.0` | `MIT` |
| `png` | `0.18.1` | `MIT OR Apache-2.0` |
| `polycool` | `0.4.0` | `MIT OR Apache-2.0` |
| `portable-atomic` | `1.15.0` | `Apache-2.0 OR MIT` |
| `potential_utf` | `0.1.6` | `Unicode-3.0` |
| `pulldown-cmark` | `0.13.6` | `MIT` |
| `pxfm` | `0.2.2` | `BSD-3-Clause OR Apache-2.0` |
| `quick-error` | `2.0.1` | `MIT/Apache-2.0` |
| `read-fonts` | `0.41.0` | `MIT OR Apache-2.0` |
| `read-fonts` | `0.47.0` | `MIT OR Apache-2.0` |
| `resvg` | `0.49.0` | `Apache-2.0 OR MIT` |
| `rgb` | `0.8.53` | `MIT` |
| `roxmltree` | `0.21.3` | `MIT OR Apache-2.0` |
| `rusqlite` | `0.44.0` | `MIT` |
| `scopeguard` | `1.2.0` | `MIT OR Apache-2.0` |
| `serde` | `1.0.230` | `MIT OR Apache-2.0` |
| `serde_core` | `1.0.230` | `MIT OR Apache-2.0` |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` |
| `serde_spanned` | `1.1.3` | `MIT OR Apache-2.0` |
| `sha2` | `0.10.9` | `MIT OR Apache-2.0` |
| `simd-adler32` | `0.3.10` | `MIT` |
| `simplecss` | `0.2.2` | `Apache-2.0 OR MIT` |
| `siphasher` | `1.0.5` | `MIT OR Apache-2.0` |
| `skrifa` | `0.44.0` | `MIT OR Apache-2.0` |
| `skrifa` | `0.50.0` | `MIT OR Apache-2.0` |
| `slab` | `0.4.12` | `MIT` |
| `slint` | `1.19.1` | `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` |
| `slotmap` | `1.1.1` | `Zlib` |
| `smallvec` | `1.16.6` | `MIT OR Apache-2.0` |
| `stable_deref_trait` | `1.2.1` | `MIT OR Apache-2.0` |
| `strict-num` | `0.1.1` | `MIT` |
| `strum` | `0.28.0` | `MIT` |
| `svgtypes` | `0.16.2` | `Apache-2.0 OR MIT` |
| `swash` | `0.2.11` | `Apache-2.0 OR MIT` |
| `sys-locale` | `0.3.2` | `MIT OR Apache-2.0` |
| `taffy` | `0.15.1` | `MIT` |
| `thiserror` | `2.0.21` | `MIT OR Apache-2.0` |
| `tiny-skia` | `0.12.0` | `BSD-3-Clause` |
| `tiny-skia-path` | `0.12.0` | `BSD-3-Clause` |
| `tinystr` | `0.8.5` | `Unicode-3.0` |
| `tinyvec` | `1.13.3` | `Zlib OR Apache-2.0 OR MIT` |
| `toml` | `1.2.3+spec-1.1.0` | `MIT OR Apache-2.0` |
| `toml_datetime` | `1.1.3+spec-1.1.0` | `MIT OR Apache-2.0` |
| `toml_parser` | `1.1.7+spec-1.1.0` | `MIT OR Apache-2.0` |
| `toml_writer` | `1.2.0+spec-1.1.0` | `MIT OR Apache-2.0` |
| `typenum` | `1.20.1` | `MIT OR Apache-2.0` |
| `unicase` | `2.10.0` | `MIT OR Apache-2.0` |
| `unicode-bidi` | `0.3.18` | `MIT OR Apache-2.0` |
| `unicode-linebreak` | `0.1.5` | `Apache-2.0` |
| `unicode-script` | `0.5.9` | `MIT OR Apache-2.0` |
| `unicode-segmentation` | `1.14.0` | `MIT OR Apache-2.0` |
| `unicode-vo` | `0.1.0` | `MIT/Apache-2.0` |
| `usvg` | `0.49.0` | `Apache-2.0 OR MIT` |
| `utf_types` | `1.0.0` | `Apache-2.0 OR MIT` |
| `utf8_iter` | `1.1.0` | `Apache-2.0 OR MIT` |
| `vtable` | `0.5.1` | `MIT OR Apache-2.0` |
| `weezl` | `0.1.12` | `MIT OR Apache-2.0` |
| `windows` | `0.62.2` | `MIT OR Apache-2.0` |
| `windows-collections` | `0.3.2` | `MIT OR Apache-2.0` |
| `windows-core` | `0.62.2` | `MIT OR Apache-2.0` |
| `windows-future` | `0.3.2` | `MIT OR Apache-2.0` |
| `windows-link` | `0.2.1` | `MIT OR Apache-2.0` |
| `windows-numerics` | `0.3.1` | `MIT OR Apache-2.0` |
| `windows-result` | `0.4.1` | `MIT OR Apache-2.0` |
| `windows-strings` | `0.5.1` | `MIT OR Apache-2.0` |
| `windows-threading` | `0.2.1` | `MIT OR Apache-2.0` |
| `winnow` | `1.0.5` | `MIT` |
| `writeable` | `0.6.4` | `Unicode-3.0` |
| `xmlwriter` | `0.1.0` | `MIT` |
| `yazi` | `0.2.2` | `Apache-2.0 OR MIT` |
| `yoke` | `0.8.4` | `Unicode-3.0` |
| `zeno` | `0.3.3` | `Apache-2.0 OR MIT` |
| `zerofrom` | `0.1.8` | `Unicode-3.0` |
| `zerotrie` | `0.2.5` | `Unicode-3.0` |
| `zerovec` | `0.11.9` | `Unicode-3.0` |
| `zmij` | `1.0.23` | `MIT` |
| `zune-core` | `0.5.5` | `MIT OR Apache-2.0 OR Zlib` |
| `zune-jpeg` | `0.5.17` | `MIT OR Apache-2.0 OR Zlib` |
