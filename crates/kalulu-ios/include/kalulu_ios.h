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
