// What an app calls to read the screen under a lens. The library is built from crates/lens-ffi.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct Lens Lens;

/// A place on the display, in pixels from its top left.
typedef struct {
    uint32_t x, y, width, height;
} LensRect;

/// A box to paint over the screen and the hangul to draw in it, in pixels from the top left of the display.
typedef struct {
    uint32_t x, y, width, height;
    /// UTF-8. Gone when `LensShow` returns.
    const char *_Nonnull hangul;
    uint8_t foreground_red, foreground_green, foreground_blue;
    uint8_t background_red, background_green, background_blue;
    /// Whether the characters stand one below the other.
    bool is_column;
} LensPatch;

/// Gets everything to draw over the newest frame, in place of what was drawn before. Calls come one at a time and in
/// order, on the thread that called the library. Copy the patches and return: the library waits, and calling it from
/// here hangs.
typedef void (*LensShow)(void *_Nullable context, const LensPatch *_Nullable patches, size_t count);

/// Loads the models and starts gukhanmun. The first time on a Mac that takes a few seconds, because the system prepares
/// the models for the Neural Engine, and later about 0.1 s. All paths are absolute: the program, `readings.gukfst`, and
/// the folder of the models. NULL when it fails. It stays for the life of the process. Writing to a gukhanmun that died
/// raises SIGPIPE, so the app must ignore that signal first.
Lens *_Nullable lens_new(const char *_Nonnull program, const char *_Nonnull readings, const char *_Nonnull models);

/// Takes a new frame and shows what is already known about it, in milliseconds. `bgra` points at the first pixel of
/// `place`, whose rows are `stride` bytes apart. `scale` is the number of pixels per point, 1 or 2, and `place` is in whole
/// points. Only what touches one of the `changed` places is compared with the last frame, except when `place` is another
/// one. A frame that is the same as the last one shows nothing unless `again` is set. Call it from one thread.
void lens_follow(Lens *_Nonnull lens, const uint8_t *_Nonnull bgra, size_t stride, LensRect place, uint32_t scale,
                 const LensRect *_Nonnull changed, size_t changed_count, bool again, LensShow _Nonnull show,
                 void *_Nullable context);

/// Reads the lines of the newest frame that are not known yet and shows them as they are read. Call it from a second
/// thread after every `lens_follow`; it returns at once when there is nothing to read. What keeps moving is read once it
/// has been still for a moment, and the call waits for that until there is a newer frame. False when reading failed, and
/// then the text that could not be read stays as it is on the screen.
bool lens_read(Lens *_Nonnull lens, LensShow _Nonnull show, void *_Nullable context);
