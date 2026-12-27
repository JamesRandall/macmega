// The emulator core (Rust) as C: see ffi/src/lib.rs.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/// A console with a cartridge in, its debugger and rewind. Use it from one thread at a time.
typedef struct MegaSession MegaSession;

#define MEGA_SOUND_RATE 48000
#define MEGA_THUMB_WIDTH 80
#define MEGA_THUMB_HEIGHT 60

/// From JSON: {"path": a ROM or a program's source, "region": "auto", "america", "europe" or "japan"}.
/// NULL if it can't, with why in `error` (free it with mega_string_free).
MegaSession *mega_new(const char *description, char **error);
void mega_free(MegaSession *s);
void mega_string_free(char *s);
void mega_bytes_free(uint8_t *p, size_t length);

/// Runs for at most `clocks`: 0 it did, 1 a frame ended, 2 the debugger stopped it.
int32_t mega_run(MegaSession *s, uint64_t clocks);
uint64_t mega_now(const MegaSession *s);
/// Its clocks, a second.
double mega_hz(const MegaSession *s);
double mega_refresh_rate(const MegaSession *s);
/// Whether the program's stopped the processor for good.
bool mega_crashed(const MegaSession *s);
/// The last whole frame, RGBA, until it next runs: 256 or 320 across, 224 to 480 down.
const uint32_t *mega_frame(const MegaSession *s, uint32_t *width, uint32_t *height, uint64_t *number);
/// Video memory as a picture, RGBA: "tiles", "map", "sprites", "sprite", "palette" or "screen". Free it with mega_bytes_free. NULL if there isn't one.
uint8_t *mega_picture(const MegaSession *s, const char *what, const char *arguments, uint32_t *width, uint32_t *height, size_t *length);
/// Takes the sound made since last time: 48 kHz, left and right. Says how many numbers.
size_t mega_audio(MegaSession *s, int16_t *out, size_t max);

/// Port 0 or 1; kind 0 none, 1 a pad with six buttons, 2 a mouse, which has also moved so far, 3 a pad with three.
void mega_input(MegaSession *s, uint32_t port, uint8_t kind, uint16_t buttons, int16_t dx, int16_t dy);

/// Everything else, as JSON: {"ok": …} or {"error": "…"}. With no session, the few that don't need one.
char *mega_command(MegaSession *s, const char *name, const char *arguments);
void mega_peek(const MegaSession *s, uint32_t address, uint8_t *out, size_t length);
bool mega_poke(MegaSession *s, uint32_t address, const uint8_t *data, size_t length);

/// Free it with mega_bytes_free.
uint8_t *mega_save_state(MegaSession *s, size_t *length);
/// NULL if it worked, or why it didn't.
char *mega_load_state(MegaSession *s, const uint8_t *data, size_t length);

/// The cartridge's own memory. Free it with mega_bytes_free.
uint8_t *mega_ram(const MegaSession *s, size_t *length);
bool mega_load_ram(MegaSession *s, const uint8_t *data, size_t length);

/// A small picture of a moment there is to go back to, and when it was.
uint64_t mega_thumbnail(const MegaSession *s, size_t index, uint32_t *out);
