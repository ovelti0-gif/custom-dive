# Third-party licences

Custom Dive is a modified version of BUADive (MIT). Fixes made later in BUADive were also taken over and adapted, under the same licence: 792acbb (Aniruddh Dubey, key storage), 860b4c5 (Tree, private addresses), 5cd79e1, c458bc8, 506d5b9, 8e1c394 and c3e8a5b (Ali Sharjeel, tasks that stop moving). Some rules (timing of each action, finding out why nothing changed, waiting for the screen, checking before saying "done") are adapted from Freefall (MIT) and rewritten in Rust: crates/buadive-agent/src/recover.rs, settle.rs, done_check.rs, clock.rs.

| File | Origin | Licence |
| --- | --- | --- |
| assets/logo.png, assets/cursor.png | BUADive | MIT, below |
| assets/fonts/Inter-*.ttf | The Inter Project Authors | SIL Open Font License 1.1, assets/fonts/Inter-LICENSE.txt |
| crates/buadive-cursor/assets/WebView2Loader.dll | Microsoft WebView2 SDK 1.0.2903.40 | BSD style, below |

## BUADive

MIT License

Copyright (c) 2026 Ali Sharjeel

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Freefall (commit fa158a3)

MIT License

Copyright (c) 2026 Freefall contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Microsoft WebView2 SDK (WebView2Loader.dll)

Copyright (C) Microsoft Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.
* Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.
* The name of Microsoft Corporation, or the names of its contributors may not be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## Inter

Copyright (c) 2016 The Inter Project Authors (https://github.com/rsms/inter)

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL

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

PERMISSION AND CONDITIONS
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

## Rust packages

Built into the program. Their full texts are in each package on crates.io.

- adler2 2.0.1: 0BSD OR MIT OR Apache-2.0
- aho-corasick 1.1.5: Unlicense OR MIT
- allocator-api2 0.2.22: MIT OR Apache-2.0
- anstream 1.0.1: MIT OR Apache-2.0
- anstyle 1.0.15: MIT OR Apache-2.0
- anstyle-parse 1.0.1: MIT OR Apache-2.0
- anstyle-query 1.1.6: MIT OR Apache-2.0
- anstyle-wincon 3.0.12: MIT OR Apache-2.0
- anyhow 1.0.105: MIT OR Apache-2.0
- arboard 3.7.0: MIT OR Apache-2.0
- arrayref 0.3.9: BSD-2-Clause
- arrayvec 0.7.9: MIT OR Apache-2.0
- atomic-waker 1.1.2: Apache-2.0 OR MIT
- autocfg 1.5.2: Apache-2.0 OR MIT
- base64 0.22.1: MIT OR Apache-2.0
- base64 0.23.1: MIT OR Apache-2.0
- bitflags 1.3.2: MIT/Apache-2.0
- bitflags 2.13.2: MIT OR Apache-2.0
- block-buffer 0.10.4: MIT OR Apache-2.0
- bumpalo 3.20.4: MIT OR Apache-2.0
- bytemuck 1.25.2: Zlib OR Apache-2.0 OR MIT
- byteorder 1.5.1: Unlicense OR MIT
- byteorder-lite 0.1.0: Unlicense OR MIT
- bytes 1.12.2: MIT
- cc 1.16.0: MIT OR Apache-2.0
- cfg-if 1.0.5: MIT OR Apache-2.0
- cfg_aliases 0.2.2: MIT
- chacha20 0.10.2: MIT OR Apache-2.0
- chrono 0.4.46: MIT OR Apache-2.0
- clap 4.6.10: MIT OR Apache-2.0
- clap_builder 4.6.10: MIT OR Apache-2.0
- clap_derive 4.6.9: MIT OR Apache-2.0
- clap_lex 1.1.2: MIT OR Apache-2.0
- clipboard-win 5.5.1: BSL-1.0
- colorchoice 1.0.6: MIT OR Apache-2.0
- core_maths 0.1.1: MIT
- cozy-chess 0.3.4: MIT
- cozy-chess-types 0.2.2: MIT
- cpal 0.15.3: Apache-2.0
- cpufeatures 0.2.17: MIT OR Apache-2.0
- cpufeatures 0.3.2: MIT OR Apache-2.0
- crc32fast 1.5.6: MIT OR Apache-2.0
- crypto-common 0.1.7: MIT OR Apache-2.0
- dasp_sample 0.11.0: MIT OR Apache-2.0
- data-url 0.3.2: MIT OR Apache-2.0
- digest 0.10.7: MIT OR Apache-2.0
- displaydoc 0.2.7: MIT OR Apache-2.0
- equivalent 1.0.3: Apache-2.0 OR MIT
- error-code 3.4.0: BSL-1.0
- euclid 0.22.14: MIT OR Apache-2.0
- fastrand 2.5.0: Apache-2.0 OR MIT
- fax 0.2.7: MIT
- fdeflate 0.3.7: MIT OR Apache-2.0
- find-msvc-tools 0.1.18: MIT OR Apache-2.0
- flate2 1.1.11: MIT OR Apache-2.0
- float-cmp 0.9.0: MIT
- foldhash 0.1.5: Zlib
- fontdb 0.23.0: MIT
- fontdue 0.9.5: MIT OR Apache-2.0 OR Zlib
- form_urlencoded 1.2.3: MIT OR Apache-2.0
- futures-channel 0.3.34: MIT OR Apache-2.0
- futures-core 0.3.34: MIT OR Apache-2.0
- futures-io 0.3.34: MIT OR Apache-2.0
- futures-macro 0.3.34: MIT OR Apache-2.0
- futures-sink 0.3.34: MIT OR Apache-2.0
- futures-task 0.3.34: MIT OR Apache-2.0
- futures-util 0.3.34: MIT OR Apache-2.0
- generic-array 0.14.7: MIT
- getrandom 0.2.17: MIT OR Apache-2.0
- getrandom 0.4.4: MIT OR Apache-2.0
- half 2.7.1: MIT OR Apache-2.0
- hashbrown 0.15.5: MIT OR Apache-2.0
- hashbrown 0.17.2: MIT OR Apache-2.0
- heck 0.5.0: MIT OR Apache-2.0
- http 1.6.0: MIT OR Apache-2.0
- http-body 1.1.0: MIT
- http-body-util 0.1.5: MIT
- httparse 1.10.1: MIT OR Apache-2.0
- hyper 1.13.1: MIT
- hyper-rustls 0.27.11: Apache-2.0 OR ISC OR MIT
- hyper-util 0.1.22: MIT
- icu_collections 2.4.0: Unicode-3.0
- icu_locale_core 2.4.0: Unicode-3.0
- icu_normalizer 2.4.0: Unicode-3.0
- icu_normalizer_data 2.4.0: Unicode-3.0
- icu_properties 2.4.0: Unicode-3.0
- icu_properties_data 2.4.0: Unicode-3.0
- icu_provider 2.4.0: Unicode-3.0
- idna 1.1.0: MIT OR Apache-2.0
- idna_adapter 1.2.2: Apache-2.0 OR MIT
- image 0.25.10: MIT OR Apache-2.0
- imagesize 0.13.0: MIT
- indexmap 2.15.0: Apache-2.0 OR MIT
- ipnet 2.12.3: MIT OR Apache-2.0
- is_terminal_polyfill 1.70.2: MIT OR Apache-2.0
- itoa 1.0.19: MIT OR Apache-2.0
- jobserver 0.1.36: MIT OR Apache-2.0
- keyframe 1.1.1: MIT
- keyring 3.6.3: MIT OR Apache-2.0
- kurbo 0.11.3: Apache-2.0 OR MIT
- lazy_static 1.5.1: MIT OR Apache-2.0
- libc 0.2.192: MIT OR Apache-2.0
- libloading 0.8.9: ISC
- libloading 0.9.1: ISC
- libm 0.2.16: MIT
- litemap 0.8.3: Unicode-3.0
- lock_api 0.4.14: MIT OR Apache-2.0
- log 0.4.35: MIT OR Apache-2.0
- lru-slab 0.1.3: MIT OR Apache-2.0 OR Zlib
- matchers 0.2.0: MIT
- matrixmultiply 0.3.11: MIT/Apache-2.0
- memchr 2.8.4: Unlicense OR MIT
- memmap2 0.9.12: MIT OR Apache-2.0
- miniz_oxide 0.8.9: MIT OR Zlib OR Apache-2.0
- miniz_oxide 0.9.1: MIT OR Zlib OR Apache-2.0
- mint 0.5.9: MIT
- mio 1.2.6: MIT
- moxcms 0.8.2: BSD-3-Clause OR Apache-2.0
- ndarray 0.17.2: MIT OR Apache-2.0
- nu-ansi-term 0.50.3: MIT
- num-complex 0.4.6: MIT OR Apache-2.0
- num-integer 0.1.47: MIT OR Apache-2.0
- num-traits 0.2.19: MIT OR Apache-2.0
- once_cell 1.21.4: MIT OR Apache-2.0
- once_cell_polyfill 1.70.2: MIT OR Apache-2.0
- ort 2.0.0-rc.15: MIT OR Apache-2.0
- ort-sys 2.0.0-rc.15: MIT OR Apache-2.0
- parking_lot 0.12.5: MIT OR Apache-2.0
- parking_lot_core 0.9.12: MIT OR Apache-2.0
- percent-encoding 2.3.2: MIT OR Apache-2.0
- pico-args 0.5.0: MIT
- pin-project-lite 0.2.19: Apache-2.0 OR MIT
- png 0.17.16: MIT OR Apache-2.0
- png 0.18.1: MIT OR Apache-2.0
- potential_utf 0.1.6: Unicode-3.0
- proc-macro2 1.0.107: MIT OR Apache-2.0
- procwatch 0.1.0: MIT
- pxfm 0.2.4: BSD-3-Clause OR Apache-2.0
- quick-error 2.0.1: MIT/Apache-2.0
- quinn 0.11.12: MIT OR Apache-2.0
- quinn-proto 0.11.19: MIT OR Apache-2.0
- quinn-udp 0.5.16: MIT OR Apache-2.0
- quote 1.0.47: MIT OR Apache-2.0
- rand 0.10.5: MIT OR Apache-2.0
- rand_core 0.10.1: MIT OR Apache-2.0
- rand_pcg 0.10.3: MIT OR Apache-2.0
- raw-window-handle 0.6.2: MIT OR Apache-2.0 OR Zlib
- rawpointer 0.2.1: MIT/Apache-2.0
- regex-automata 0.4.19: MIT OR Apache-2.0
- regex-syntax 0.8.12: MIT OR Apache-2.0
- reqwest 0.12.28: MIT OR Apache-2.0
- resvg 0.45.1: Apache-2.0 OR MIT
- rgb 0.8.53: MIT
- ring 0.17.14: Apache-2.0 AND ISC
- roxmltree 0.20.0: MIT OR Apache-2.0
- rune 0.0.1: MIT
- rune-a11y 0.0.1: MIT
- rune-alloc 0.1.0: MIT
- rune-codecs 0.1.0: MIT
- rune-core 0.0.1: MIT
- rune-cpu-boot 0.0.1: MIT
- rune-deflate 0.1.0: MIT
- rune-devtools 0.0.1: MIT
- rune-edit 0.0.1: MIT
- rune-el 0.0.1: MIT
- rune-font 0.1.0: MIT
- rune-gpu 0.0.1: MIT
- rune-headless 0.0.1: MIT
- rune-host 0.0.1: MIT
- rune-image 0.0.1: MIT
- rune-jpeg 0.1.0: MIT
- rune-json 0.1.0: MIT
- rune-justify 0.1.0: MIT
- rune-kit 0.0.1: MIT
- rune-kit-core 0.0.1: MIT
- rune-layout 0.0.1: MIT
- rune-media-av 0.0.1: MIT
- rune-media-surface 0.0.1: MIT
- rune-motion 0.1.0: MIT
- rune-paint 0.0.1: MIT
- rune-present 0.0.1: MIT
- rune-preview 0.0.1: MIT
- rune-render-core 0.0.1: MIT
- rune-render-fx 0.0.1: MIT
- rune-runtime 0.0.1: MIT
- rune-runtime-a11y 0.0.1: MIT
- rune-runtime-paint 0.0.1: MIT
- rune-shape 0.0.1: MIT
- rune-shell 0.0.1: MIT
- rune-spell 0.0.1: MIT
- rune-staging 0.0.1: MIT
- rune-svg 0.0.1: MIT AND BSD-3-Clause
- rune-text 0.0.1: MIT
- rune-text-fonts 0.0.1: MIT AND OFL-1.1
- rune-text-raster 0.0.1: MIT
- rune-text-types 0.0.1: MIT
- rune-theme-opencode 0.0.1: MIT
- rune-transfer 0.0.1: MIT
- rune-unicode 0.1.0: MIT
- rune-vector 0.0.1: MIT
- rune-webp 0.1.0: MIT
- rune-wgsl 0.0.1: MIT
- rune-wgsl-gpu 0.0.1: MIT
- rune-win-com 0.0.1: MIT
- rune-win32 0.1.0: MIT
- rune-window 0.0.1: MIT
- rustc-hash 2.1.5: Apache-2.0 OR MIT
- rustls 0.23.49: Apache-2.0 OR ISC OR MIT
- rustls-pki-types 1.16.0: MIT OR Apache-2.0
- rustls-webpki 0.103.17: ISC
- rustybuzz 0.20.1: MIT
- ryu 1.0.23: Apache-2.0 OR BSL-1.0
- scopeguard 1.2.0: MIT OR Apache-2.0
- semver 1.0.28: MIT OR Apache-2.0
- serde 1.0.230: MIT OR Apache-2.0
- serde_core 1.0.230: MIT OR Apache-2.0
- serde_derive 1.0.230: MIT OR Apache-2.0
- serde_json 1.0.157: MIT OR Apache-2.0
- serde_spanned 1.1.3: MIT OR Apache-2.0
- serde_urlencoded 0.7.1: MIT/Apache-2.0
- sha2 0.10.9: MIT OR Apache-2.0
- sharded-slab 0.1.7: MIT
- shlex 2.0.1: MIT OR Apache-2.0
- simd-adler32 0.3.10: MIT
- simplecss 0.2.2: Apache-2.0 OR MIT
- siphasher 1.0.6: MIT OR Apache-2.0
- slab 0.4.12: MIT
- slotmap 1.1.1: Zlib
- smallvec 1.16.7: MIT OR Apache-2.0
- socket2 0.6.7: MIT OR Apache-2.0
- stable_deref_trait 1.2.1: MIT OR Apache-2.0
- strict-num 0.1.1: MIT
- strsim 0.11.1: MIT
- subtle 2.6.1: BSD-3-Clause
- svgtypes 0.15.3: Apache-2.0 OR MIT
- syn 2.0.119: MIT OR Apache-2.0
- syn 3.0.10: MIT OR Apache-2.0
- sync_wrapper 1.0.3: Apache-2.0
- synstructure 0.14.0: MIT
- tempfile 3.27.0: MIT OR Apache-2.0
- thiserror 1.0.69: MIT OR Apache-2.0
- thiserror 2.0.24: MIT OR Apache-2.0
- thiserror-impl 1.0.69: MIT OR Apache-2.0
- thiserror-impl 2.0.24: MIT OR Apache-2.0
- thread_local 1.1.10: MIT OR Apache-2.0
- tiff 0.11.3: MIT
- tiny-skia 0.11.4: BSD-3-Clause
- tiny-skia-path 0.11.4: BSD-3-Clause
- tinystr 0.8.5: Unicode-3.0
- tinyvec 1.13.3: Zlib OR Apache-2.0 OR MIT
- tokio 1.55.0: MIT
- tokio-macros 2.7.2: MIT
- tokio-rustls 0.26.6: MIT OR Apache-2.0
- tokio-util 0.7.20: MIT
- toml 1.2.3+spec-1.1.0: MIT OR Apache-2.0
- toml_datetime 1.1.3+spec-1.1.0: MIT OR Apache-2.0
- toml_parser 1.1.7+spec-1.1.0: MIT OR Apache-2.0
- toml_writer 1.2.0+spec-1.1.0: MIT OR Apache-2.0
- tower 0.5.3: MIT
- tower-http 0.6.11: MIT
- tower-layer 0.3.3: MIT
- tower-service 0.3.3: MIT
- tracing 0.1.45: MIT
- tracing-attributes 0.1.32: MIT
- tracing-core 0.1.37: MIT
- tracing-log 0.2.0: MIT
- tracing-subscriber 0.3.24: MIT
- try-lock 0.2.5: MIT
- ttf-parser 0.25.1: MIT OR Apache-2.0
- typenum 1.20.1: MIT OR Apache-2.0
- unicode-bidi 0.3.18: MIT OR Apache-2.0
- unicode-bidi-mirroring 0.4.0: MIT/Apache-2.0
- unicode-ccc 0.4.0: MIT/Apache-2.0
- unicode-ident 1.0.27: (MIT OR Apache-2.0) AND Unicode-3.0
- unicode-properties 0.1.5: (MIT OR Apache-2.0) AND Unicode-3.0
- unicode-script 0.5.9: MIT OR Apache-2.0
- unicode-vo 0.1.0: MIT/Apache-2.0
- untrusted 0.9.0: ISC
- url 2.5.9: MIT OR Apache-2.0
- usvg 0.45.1: Apache-2.0 OR MIT
- utf8_iter 1.1.0: Apache-2.0 OR MIT
- utf8parse 0.2.2: Apache-2.0 OR MIT
- utf_types 1.0.0: Apache-2.0 OR MIT
- uuid 1.30.0: Apache-2.0 OR MIT
- version_check 0.9.5: MIT/Apache-2.0
- want 0.3.2: MIT
- webpki-roots 1.0.12: CDLA-Permissive-2.0
- webview2-com 0.34.0: MIT
- webview2-com-macros 0.8.1: MIT
- webview2-com-sys 0.34.0: MIT
- weezl 0.1.12: MIT OR Apache-2.0
- windows 0.54.0: MIT OR Apache-2.0
- windows 0.58.0: MIT OR Apache-2.0
- windows-core 0.54.0: MIT OR Apache-2.0
- windows-core 0.58.0: MIT OR Apache-2.0
- windows-implement 0.58.0: MIT OR Apache-2.0
- windows-interface 0.58.0: MIT OR Apache-2.0
- windows-link 0.101.0: MIT OR Apache-2.0
- windows-link 0.2.1: MIT OR Apache-2.0
- windows-result 0.1.2: MIT OR Apache-2.0
- windows-result 0.2.0: MIT OR Apache-2.0
- windows-strings 0.1.0: MIT OR Apache-2.0
- windows-sys 0.101.0: MIT OR Apache-2.0
- windows-sys 0.60.2: MIT OR Apache-2.0
- windows-sys 0.61.2: MIT OR Apache-2.0
- windows-targets 0.52.6: MIT OR Apache-2.0
- windows-targets 0.53.5: MIT OR Apache-2.0
- windows_x86_64_gnu 0.52.6: MIT OR Apache-2.0
- windows_x86_64_gnu 0.53.1: MIT OR Apache-2.0
- winnow 1.0.5: MIT
- winresource 0.1.34: MIT
- writeable 0.6.4: Unicode-3.0
- xmlwriter 0.1.0: MIT
- yoke 0.8.4: Unicode-3.0
- yoke-derive 0.8.4: Unicode-3.0
- zerocopy 0.8.66: BSD-2-Clause OR Apache-2.0 OR MIT
- zerocopy-derive 0.8.66: BSD-2-Clause OR Apache-2.0 OR MIT
- zerofrom 0.1.8: Unicode-3.0
- zerofrom-derive 0.1.8: Unicode-3.0
- zeroize 1.9.2: Apache-2.0 OR MIT
- zerotrie 0.2.5: Unicode-3.0
- zerovec 0.11.9: Unicode-3.0
- zerovec-derive 0.11.7: Unicode-3.0
- zip 6.0.0: MIT
- zlib-rs 0.6.10: Zlib
- zmij 1.0.23: MIT
- zopfli 0.8.4: Apache-2.0
- zune-core 0.5.6: MIT OR Apache-2.0 OR Zlib
- zune-jpeg 0.5.19: MIT OR Apache-2.0 OR Zlib
