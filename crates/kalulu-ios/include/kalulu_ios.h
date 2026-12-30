// Ciò che Swift può chiamare. Va tenuto pari a `src/lib.rs`.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// Quanti colori scrive `kalulu_palette`, nell'ordine di `struct Palette` in Theme.swift.
#define KALULU_ROLES 18

// I ruoli di Material 3 da un colore 0xRRGGBB, uguali a quelli di Android e computer.
void kalulu_palette(uint32_t seed, bool light, bool black, int32_t style, uint32_t *_Nonnull out);
// Il colore da cui nasce il tema, da una copertina piccola in RGBA.
uint32_t kalulu_main_color(const uint8_t *_Nonnull rgba, size_t pixels);

// I disegni sono comandi SVG: vanno resi con `kalulu_free`.
char *_Nonnull kalulu_outline(const char *_Nonnull id);
char *_Nonnull kalulu_melting(float ms, float much);
char *_Nonnull kalulu_bunny(bool solid, float time, float search, float loud, float dance, float joy);
char *_Nonnull kalulu_intro(bool solid, float time, float leave);
char *_Nonnull kalulu_stave(float width, float height, float time, float flow, float loud);
float kalulu_stave_at(float x, float time, float flow, float loud);
void kalulu_free(char *_Nonnull text);

// Il motore. Risponde alle domande di Kalulu: il testo deve nascere da `malloc`; NULL se non si può.
typedef char *_Nullable (*kalulu_answer)(const char *_Nonnull what, const char *_Nonnull text);
// Una proprietà è cambiata: `Player.playing`, `true`. Arriva dal thread del motore; `ready` quando ci sono tutte.
typedef void (*kalulu_told)(const char *_Nonnull name, const char *_Nonnull json);
typedef void (*kalulu_reply)(void *_Nullable context, const char *_Nonnull json);

// Accende il motore in un thread suo e torna subito. Una volta sola.
void kalulu_start(const char *_Nonnull home, const char *_Nonnull cache, bool dark, kalulu_answer _Nonnull answer, kalulu_told _Nonnull told);
void kalulu_set(const char *_Nonnull name, const char *_Nonnull json);
// Un comando coi suoi valori in un elenco JSON. `reply` può mancare.
void kalulu_call(const char *_Nonnull name, const char *_Nonnull json, void *_Nullable context, kalulu_reply _Nullable reply);
// Una notizia dal telefono: `media`, `link`, `permission`, `picked`...
void kalulu_tell(const char *_Nonnull what, const char *_Nonnull text);
void kalulu_seen(bool now);
void kalulu_dark(bool on);
void kalulu_save(void);

// Il suono del microfono, un canale solo.
void kalulu_heard(const float *_Nonnull sound, size_t count);
// Un'immagine della fotocamera, in due piani: la luce e i due colori insieme.
void kalulu_frame(const uint8_t *_Nonnull y, size_t y_bytes, size_t row, const uint8_t *_Nonnull uv, size_t uv_bytes, size_t uv_row, size_t width, size_t height, int32_t turn);

typedef struct {
    const uint8_t *_Nullable bytes;
    size_t length;
    uint32_t width, height, channels;
    // Da rendere con `kalulu_picture_free`.
    void *_Nullable owner;
} kalulu_picture;
// L'immagine che nel JSON ha questo numero.
kalulu_picture kalulu_picture_get(uint64_t number);
// Una copertina alla misura chiesta. Aspetta la rete: mai dal thread della grafica.
kalulu_picture kalulu_cover(const char *_Nonnull url, uint32_t side);
void kalulu_picture_free(void *_Nullable owner);
