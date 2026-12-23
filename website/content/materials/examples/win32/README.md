# Win32 immediate-mode window (C FFI)

A proof of concept for driving a native Win32 window from DevLang through
C FFI, in the style needed for an immediate-mode GUI host (e.g. porting the
elit desktop renderer). The window, message pump, backbuffer and input state
live in `win32.c`; DevLang owns the frame loop and all drawing decisions via
plain scalar/str extern calls, so no managed pointers cross the FFI.

## Run

```sh
d examples/win32/main.dev              # interactive window (Esc quits)
d examples/win32/main.dev -- selftest  # draw 180 frames, then exit with PASS
```

A window opens showing a header, a hover/click immediate-mode button, a
mouse-follow rectangle and a live HUD (`mouse: x,y`, frame counter).

## Build notes

`win32.c` is compiled automatically on first use by the runtime's C
dependency preparation, but automatic preparation does not link the OS
libraries, so prebuild the DLL once with the OS libs and keep it adjacent
(adjacent prebuilt libraries take precedence):

```sh
clang -shared -O2 -o win32.dll win32.c -luser32 -lgdi32
```

Built and tested on Windows ARM64 (Clang 23, `aarch64-pc-windows-msvc`).

## Shim API

| Function | Description |
| --- | --- |
| `win_create(title, w, h): i32` | create + show a fixed-chrome window (1 = ok) |
| `win_destroy()` | destroy window, free the backbuffer |
| `win_pump()` | drain pending messages (PeekMessageW), then `Sleep(1)` |
| `win_should_close(): i32` | 1 once close was requested |
| `win_width()` / `win_height()` | client size |
| `win_mouse_x()` / `win_mouse_y()` / `win_mouse_down()` | mouse state (client coords) |
| `win_key_pressed(vk): i32` | async key state (e.g. 27 = Esc) |
| `win_begin_frame()` | clear the backbuffer |
| `win_end_frame()` | present backbuffer + `ValidateRect` |
| `win_fill_rect(x, y, w, h, rgb)` | filled rectangle, `0xRRGGBB` |
| `win_text(x, y, text, rgb)` | UTF-8 text via `TextOutW` (Segoe UI) |

## Limitations

- Single window, single font, GDI (no alpha blending/hardware acceleration).
- Keyboard polling is `GetAsyncKeyState`-based; no text input events yet.
- `std/cli` is runtime-only, so `d build` (native) rejects this example;
  the interactive/`selftest` paths run under the source runtime (`d run`).
- DPI is not handled (no per-monitor scaling).
