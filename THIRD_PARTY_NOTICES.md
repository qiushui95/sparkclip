# Third-Party Notices

SparkClip is licensed under the MIT License (see `LICENSE`). Binary distributions of SparkClip bundle or statically link the following third-party components and Rust crates (exact locked versions are listed in `Cargo.lock`):

---

## 1. Slint UI Toolkit
- Website: https://slint.dev/
- License: **Slint Royalty-free License 2.0** (https://slint.dev/legal/royalty-free) / GPL-3.0-only
- SparkClip uses Slint under the Slint Royalty-free License 2.0 with the official **Made with Slint** attribution badge on the project repository and release pages.

---

## 2. flag-icons (Country Flag SVGs)
- Source: https://github.com/lipis/flag-icons
- License: **MIT License**
- Copyright (c) 2013 Panayiotis Lipiridis

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

---

## 3. BSD-3-Clause Rust Crates (`tiny-skia`, `tiny-skia-path`)
- Copyright (c) 2020 Yevhenii Reizner (`tiny-skia`, `tiny-skia-path`, derived in part from Skia — Copyright (c) 2011 Google Inc.)
- License: **BSD-3-Clause**

Redistribution and use in source and binary forms, with or without modification,
are permitted provided that the following conditions are met:
1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.
3. Neither the name of the copyright holder nor the names of its contributors
   may be used to endorse or promote products derived from this software without
   specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR
ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

---

## 4. Unicode-3.0 Rust Crates (`icu_*`, `unicode-ident`)
- Crates: `icu_collections`, `icu_locale_core`, `icu_normalizer`, `icu_normalizer_data`, `icu_properties`, `icu_properties_data`, `icu_provider`, `litemap`, `potential_utf`, `tinystr`, `utf8_iter`, `utf16_iter`, `writeable`, `yoke`, `zerofrom`, `zerotrie`, `zerovec`, `unicode-ident`
- Copyright (c) 1991-2026 Unicode, Inc. All rights reserved.
- License: **Unicode-3.0** (https://www.unicode.org/license.txt)

Permission is hereby granted, free of charge, to any person obtaining a copy of
the Unicode data files and any associated documentation (the "Data Files") or
Unicode software and any associated documentation (the "Software") to deal in
the Data Files or Software without restriction, including without limitation the
rights to use, copy, modify, merge, publish, distribute, and/or sell copies of
the Data Files or Software, and to permit persons to whom the Data Files or
Software are furnished to do so, provided that either (a) this copyright and
permission notice appear with all copies of the Data Files or Software, or (b)
this copyright and permission notice appear in associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF THIRD
PARTY RIGHTS.

---

## 5. Additional Permissive Crates
Other statically linked Rust crates listed in `Cargo.lock` are licensed under permissive open-source licenses:
- **MIT** / **Apache-2.0** (e.g. `rusqlite`, `windows`, `image`, `sha2`, `serde`, `serde_json`, `toml`, `resvg`, `usvg`, `parley`, `swash`, `skrifa`, `harfrust`)
- **Zlib** (`foldhash`, `slotmap`, `zlib-rs`)
- **BSD-2-Clause** (`arrayref`, `zerocopy`)
- **ISC** (`libloading`) / **BSL-1.0** (`error-code`) / **Public Domain** (bundled SQLite)
