# Pinned upstream build

Shipping payload: `crates/basalto-core/assets/backends/vkbasalt/`. The executable embeds the library, provenance and complete offline notices; activation materializes only those files plus a private layer manifest. No source archive/build tool is shipped.

Upstream archive: `https://codeload.github.com/DadSchoorse/vkBasalt/tar.gz/refs/tags/v0.3.2.10`

Archive SHA-256: `22f0d44518361b12cf51f30fc9931423977af32a396e746ebf6d726c05788de6`

Patches, applied in this order:

- `no-fxaa.patch` excludes the FXAA translation unit, shader generator input, shader byte array, include/factory branch and now-unused format variable.
- `x11-display-guard.patch` (revision `0.3.2.10-basalto-2`) stops a crash in the toggle-key check: upstream passed a null X11 `Display` to Xlib whenever `XOpenDisplay` failed, killing the game on its first presented frame (observed as two vkQuake segfaults in `XQueryKeymap` on a KDE Wayland session). The display is now opened once, a failure disables the toggle key with a warning, and calls are serialized with a mutex.

- `live-reload.patch` (revision `0.3.2.10-basalto-4`, amended in `-5`) lets Basalto change a running game's effects: with `liveReload = True` in the generated config, the layer checks the file's modification time every 30 presents, re-reads it when it changed, waits for its queue to go idle and rebuilds the effect chains in place (new specialization constants, re-recorded command buffers). Only the images the game renders into are allocated at swapchain creation; the images between effects belong to the chain and are reallocated with it, so the number of effects can change too, and an empty effect list copies the image through. Revision 5 adds the parser change that keeps an empty `effects =` value: upstream drops it, so "every effect off" fell back to the default CAS effect in revision 4. Without the option, behaviour is upstream's.
- `overlay.patch` (revision `0.3.2.10-basalto-5`, extended in `-6`) adds the in-game overlay: with `overlay = True`, a Dear ImGui panel drawn after the effects lists the preset's effects and values (as Basalto describes them in the config) and changes them with the keyboard through the live-reload rebuild; the result goes to `<config>.overlay` for Basalto to import. Keys come from `XQueryKeymap` on X11 and from the layer's own `wl_seat`/`wl_keyboard` on a private queue on native Wayland. Revision 6 adds the preset row (another Basalto-generated config file is loaded in memory), the "Add effect" row and Delete, a compile and folder check before any effect is turned on or added, and, for every launch, leaving out an effect that does not compile instead of passing a failed result to Vulkan (plus two small upstream fixes: no empty include folder, static clear values). Design and evidence: `docs/OVERLAY.md`. The patch contains only Basalto's code; Dear ImGui is vendored unmodified (below).

Dear ImGui `v1.91.9b` (MIT): `https://github.com/ocornut/imgui/archive/refs/tags/v1.91.9b.tar.gz`, archive SHA-256 `8e1bbc76c71d74fef2fb85db7e7ca8eba13d6a86623c54992b60162db554ffdb`. Its core files, the Vulkan backend and `LICENSE.txt` are copied to `src/imgui/` byte for byte; build options live in the patch's `overlay_imgui_config.h` (`IMGUI_USER_CONFIG`), not in ImGui's files.

All other rendering logic is upstream. The variant is explicitly identified as modified in the UI, manifest and provenance.

| Revision | Patches | Binary SHA-256 |
|---|---|---|
| `0.3.2.10-basalto-no-fxaa-1` (superseded) | no-fxaa | `fc7041f236280a67d881f759535efdae2cc07aa4a7d212d0c5937410bb105e11` |
| `0.3.2.10-basalto-2` (superseded) | no-fxaa, x11-display-guard | `6e2e94a648208c8a1852748d784134dace59198564d97e368928e1d6f462a7ec` |
| `0.3.2.10-basalto-3` (superseded; fixed effect count) | no-fxaa, x11-display-guard, live-reload | `2b3e0f1ba6c4ff870e212f4b1bb7e67d8e9c4bf2201c235d24b73ae3a05b8782` |
| `0.3.2.10-basalto-4` (superseded; empty effect list read as CAS) | no-fxaa, x11-display-guard, live-reload | `e7a2ebcf403a1e5e6c9466918650d9b487cec06f2ace8998af488263202cb30f` |
| `0.3.2.10-basalto-5` (superseded) | no-fxaa, x11-display-guard, live-reload (amended), overlay + Dear ImGui 1.91.9b | `993345b92d843cacfe89b3bca5c7abe124579d2622a575f481289acbb3395bff` |
| `0.3.2.10-basalto-6` (shipping) | no-fxaa, x11-display-guard, live-reload (amended), overlay (extended) + Dear ImGui 1.91.9b | `67c8eeb74155fad43ce48f082d6c4f2bf83626e9383c7f70953e01944d630ba4` |

## Build procedure

Use an isolated source/build directory. Obtain the exact archives deliberately and verify their hashes before extracting them. Required build tools are GCC/G++, Meson, Ninja, glslangValidator, pkg-config, libX11, libwayland-client and libxkbcommon development files, Vulkan and SPIR-V headers. See the embedded provenance for the recorded versions. No system dependency installation is performed by Basalto.

```bash
tar -xzf v0.3.2.10.tar.gz
tar -xzf imgui-1.91.9b.tar.gz
patch --directory vkBasalt-0.3.2.10 -p1 < /path/to/basalto/third-party/vkbasalt/no-fxaa.patch
patch --directory vkBasalt-0.3.2.10 -p1 < /path/to/basalto/third-party/vkbasalt/x11-display-guard.patch
patch --directory vkBasalt-0.3.2.10 -p1 < /path/to/basalto/third-party/vkbasalt/live-reload.patch
patch --directory vkBasalt-0.3.2.10 -p1 < /path/to/basalto/third-party/vkbasalt/overlay.patch
mkdir -p vkBasalt-0.3.2.10/src/imgui/backends
(cd imgui-1.91.9b && cp LICENSE.txt imconfig.h imgui.cpp imgui.h imgui_draw.cpp imgui_internal.h \
    imgui_tables.cpp imgui_widgets.cpp imstb_rectpack.h imstb_textedit.h imstb_truetype.h \
    ../vkBasalt-0.3.2.10/src/imgui/ && cp backends/imgui_impl_vulkan.cpp backends/imgui_impl_vulkan.h \
    ../vkBasalt-0.3.2.10/src/imgui/backends/)
meson setup build vkBasalt-0.3.2.10 --buildtype=release -Dwith_json=false -Dstrip=true
meson compile -C build -j 2
strip --strip-unneeded build/src/libvkbasalt.so
sha256sum build/src/libvkbasalt.so
readelf --version-info build/src/libvkbasalt.so
```

This is a reproducible procedure, not a claim of bit-for-bit reproducibility across toolchains. A new binary requires a new managed revision, payload hash, provenance and runtime check before shipping; never replace bytes beneath an existing revision.

Revisions 5 and 6 were built this way from a fresh extraction; the binary's hash depends on the source directory path (ImGui's assertion messages embed `__FILE__`), so a build in another directory differs in bytes. The development build used workspace-local extracted Debian/Kali tool packages and Meson 1.9.1 from PyPI, without system installation. `CFLAGS`/`CXXFLAGS` pointed to the extracted headers. System libraries were dynamically linked, not copied into the payload. The compiler emitted upstream warnings in `sampler.cpp` and `stb_image.h`; these are recorded rather than representing this as an upstream code/security audit. Basalto's controlled starter cases need separate runtime checks.

## Terms and scope

The upstream project and remaining incorporated components have zlib, MIT and BSD-3-Clause terms; Dear ImGui, its stb headers and the embedded ProggyClean font are MIT. The notice inventory is derived from the Debian 0.3.2.10-1 copyright record and augmented with the actual build-header notices. FXAA is omitted because its supplied disclaimer does not establish a clear grant for this project's redistribution review; this is not a claim that the distribution package is unlawful. Refer to exact sources and notices, not just the repository's top-level license.

Only the first Linux x86-64 GNU payload is provided. Host dependency checks are bounded, read-only glibc-loader `--list` checks on the verified library, not proof of GPU compatibility. Runtime and UI evidence belong in `docs/BACKENDS.md` (Included managed build). Basalto's own public-distribution license remains undecided.
