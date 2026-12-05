# vkBasalt 0.3.2.10 — Basalto variant, revision 6 (0.3.2.10-basalto-6)

This is a modified upstream build, not the original release binary.
Source: https://github.com/DadSchoorse/vkBasalt/tree/v0.3.2.10
Archive: https://codeload.github.com/DadSchoorse/vkBasalt/tar.gz/refs/tags/v0.3.2.10
Archive SHA-256: 22f0d44518361b12cf51f30fc9931423977af32a396e746ebf6d726c05788de6

Modifications:
1. Exclude effect_fxaa.cpp, fxaa.frag.glsl and the FXAA include/factory branch.
   The NVIDIA FXAA header's disclaimer does not clearly state redistribution permission;
   no FXAA header, compiled shader or effect is included in this binary.
2. Guard the toggle-key X11 connection (keyboard_input_x11.cpp): when XOpenDisplay
   fails, the toggle key is disabled with a warning instead of passing a null Display
   to Xlib, which crashed games on their first frame. The connection is opened once
   and used under a mutex.
3. Live reload (basalt.cpp, config.cpp/hpp): with "liveReload = True" in the config,
   the layer checks the config file's modification time every 30 presents; when it
   changed, it re-reads the file, waits for its queue to go idle and rebuilds the
   effect chains in place, so values, effect files, order and the number of
   effects (including none) apply without restarting the game. Images between
   effects belong to the chain and are reallocated with it; the images the game
   renders into are unchanged. An empty "effects" value is kept (upstream falls
   back to its default CAS effect), so every effect can be turned off. Without the
   option the behaviour is upstream's.
4. In-game overlay (new overlay.cpp/hpp, keyboard_input_wayland.cpp/hpp,
   overlay_imgui_config.h; basalt.cpp, config, keyboard_input, vkfuncs.hpp,
   vulkan_include.hpp, meson.build): with "overlay = True" in the config, a Dear
   ImGui v1.91.9b panel (MIT, vendored unmodified in src/imgui/) is drawn on the
   final swapchain image after the effects. The overlay key (End by default)
   shows it; arrow keys, Space and Shift change the effects and values Basalto
   listed in the config, applied through the live-reload rebuild, and the result
   is written to "<config>.overlay" for Basalto to import. The config file itself
   is never written. Keys are read with XQueryKeymap on X11 and through a private
   wl_seat/wl_keyboard queue on native Wayland (vkCreateWaylandSurfaceKHR hook,
   installed only when the option is set). The game also receives the keys.
   Revision 6 adds a preset row (switches to another Basalto-generated config file
   in memory; the watched path stays the main config), an "Add effect" row for
   effects Basalto lists as a library, and Delete to remove an effect. Before an
   effect is turned on or added, it is test-compiled and its include/texture folder
   checked; a failure is shown in the panel and nothing changes. Without the option
   the output is identical to revision 5.
5. Effect compilation (basalt.cpp, effect_reshade.cpp/hpp): every ReShade effect is
   compiled before the chain is built and one that fails (parse error, missing file
   or texture) is left out with an error in the log, with or without the overlay;
   upstream passed the failed result on (a black image on Mesa lavapipe). An empty
   include folder is no longer registered with the preprocessor, and a dangling
   pointer to the render-pass clear values (an upstream stack array) is now static.
Supersedes revisions 0.3.2.10-basalto-no-fxaa-1, -2, -3, -4 and -5.
ReShade FX, LUT and other upstream components retain their upstream implementation.
The patches and build instructions are retained in third-party/vkbasalt/.

Binary SHA-256: 67c8eeb74155fad43ce48f082d6c4f2bf83626e9383c7f70953e01944d630ba4

Platform: Linux x86-64 GNU, built on Kali 2026.3 with GCC 15.3.0 / binutils 2.47,
Meson 1.9.1, Ninja 1.13.2, glslang 16.2.0 and Vulkan headers 1.4.357.0.
Host libX11, libwayland-client, libxkbcommon, libstdc++, libgcc, libc/libm and
Vulkan drivers are not bundled.
Required symbol versions include GLIBC_2.38, GLIBCXX_3.4.32 and CXXABI_1.3.15.
The application checks host dependency resolution before enabling and preparing.
This build is not a promise of compatibility with older distributions, containers,
32-bit applications, Steam delegation or every GPU/driver.

Upstream license: zlib; incorporated components (including Dear ImGui and its
ProggyClean font): MIT and BSD-3-Clause.
See the complete component copyrights and terms in NOTICES.txt, included offline.
No Microsoft DLL, external shader pack, driver or system installer is included.
Basalto's own public-release license remains an owner decision.
