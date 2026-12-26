# Vey Bridge

`vey_bridge` is the shared C ABI over the vendored C engine stack. Desktop Rust
and Android JNI can both call it instead of binding to each vendor library
separately.

| Area | Wraps | Functions |
| --- | --- | --- |
| Lifecycle | `yt_ffi` | `vey_bridge_init`, `vey_bridge_shutdown`, `vey_bridge_ytm_ready`, `vey_bridge_version` |
| YouTube Music | `fast-tube` `yt_ffi` | search/suggestion JSON parsing, WebM audio extraction, MP4 video extraction |
| Lyrics | `vey-lrc` `lrc_ffi` | provider catalog, normalization, candidate validation, context/lyrics resolution, YTM comparison |
| Audio | `fast-opus` | version/platform info, pull-mode engine create/destroy, open memory, read PCM |

The public header is `include/vey_bridge.h`; returned strings and buffers are
released with `vey_bridge_string_free` / `vey_bridge_bytes_free`.

## Build

From the `vey/` root:

```powershell
cmake -S . -B build -G "Visual Studio 17 2022" -A x64
cmake --build build --config Release --target vey_bridge test_vey_bridge
ctest --test-dir build -C Release -R test_vey_bridge --output-on-failure
```

Set `-DVEY_BRIDGE_SHARED=ON` to compile a position-independent shared library
(for JNI or dynamic loading) with the `vey_bridge_*` symbols exported.
